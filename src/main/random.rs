//! Random patches, and the spare chains that let them play without opening an instrument.
use super::{Keyboard, Lane, patches::apply};
use audio_plugin_keyboard::{
    catalog::{self, Candidate, Choice, Preparing, Wait},
    chain_settings::Settings,
    engine::spares::{plays, ready},
    i18n,
    resident_ipc::Open,
};
use eframe::egui;
use std::time::{Duration, Instant};

/// A patch on a chain already open usually plays sooner than this, and then shows no overlay.
const UNNOTICED: Duration = Duration::from_millis(150);

#[derive(Default)]
pub(super) struct Random {
    /// The container that asked and what its pads play, until the catalog is read.
    asked: Option<(usize, Choice)>,
    next: Option<Next>,
    /// The instrument being prepared for a spare chain.
    spare: Option<(String, Preparing)>,
    /// Instruments whose spare chain could not open; a random patch of them tries again.
    failed: Vec<String>,
}

impl Random {
    /// A worker prepares a state.
    pub(super) fn preparing(&self) -> bool {
        self.next.is_some() || self.spare.is_some()
    }

    #[cfg(test)]
    pub(super) fn asked(&self) -> bool {
        self.asked.is_some()
    }

    /// Tries the instruments without a spare chain again.
    pub(super) fn retry_spares(&mut self) {
        self.failed.clear();
    }
}

/// The random patch being prepared.
struct Next {
    container: usize,
    plugin_id: String,
    plugin_name: String,
    asked: Instant,
    /// The frame that chose it.
    frame: u64,
    preparing: Preparing,
}

impl Keyboard {
    /// Prepares a random patch for the container that asked, once the catalog is read. Asking
    /// again while one is prepared does nothing.
    pub(super) fn random(&mut self, ctx: &egui::Context) {
        if let Some(container) = self.session.take_random()
            && self.random.next.is_none()
        {
            self.random.asked = Some((container, self.session.random_choice()));
        }
        let Some((container, choice)) = self.random.asked else {
            return;
        };
        // Two patches prepared at once crash the process. The spare's is dropped: opening its
        // chain would keep the hands waiting, and it is prepared again later.
        if let Some((_, preparing)) = &self.random.spare {
            if preparing.poll().is_none() {
                self.session.wait_for(Some(Wait::Spare.text()));
                ctx.request_repaint();
                return;
            }
            self.random.spare = None;
        }
        let candidate = match self.catalog.get() {
            None => {
                self.session.wait_for(Some(Wait::Catalog.text()));
                ctx.request_repaint();
                return;
            }
            Some(Err(error)) => Err(i18n::with_error("error_catalog_unreadable", error)),
            Some(Ok(loaded)) => {
                let patch = self.session.patch(container).instrument.as_ref();
                let playing = patch.and_then(|slot| slot.preset_name.as_deref());
                catalog::choose(&loaded.candidates, choice, playing, &mut rand::thread_rng())
                    .cloned()
                    .ok_or_else(|| match choice {
                        Choice::All => i18n::t("error_catalog_no_plugin").to_string(),
                        Choice::Chord => i18n::t("error_catalog_no_chord").to_string(),
                    })
            }
        };
        self.random.asked = None;
        self.session.wait_for(None);
        match candidate {
            Ok(candidate) => {
                self.random.next = Some(Next {
                    container,
                    plugin_id: candidate.plugin_id.clone(),
                    plugin_name: candidate.plugin_name.clone(),
                    asked: Instant::now(),
                    frame: ctx.cumulative_frame_nr(),
                    preparing: prepare(ctx, candidate),
                });
            }
            Err(error) => self.session.fail(error),
        }
    }

    /// Plays the random patch once it is prepared. Opening its instrument blocks this thread,
    /// so without a chain already open the overlay is on the screen first.
    pub(super) fn poll_random(&mut self, ctx: &egui::Context) {
        let Some(next) = &self.random.next else {
            return;
        };
        let ready = self.engine.as_ref().is_some_and(|engine| {
            let current = self.session.patch(next.container);
            self.lane(next.container).is_some() && ready(engine, current, &next.plugin_id)
        });
        if !ready {
            self.session
                .wait_for(Some(Wait::Starting(&next.plugin_name).text()));
            // The next frame draws the overlay and is presented after this call in it.
            if ctx.cumulative_frame_nr() < next.frame + 2 {
                ctx.request_repaint();
                return;
            }
        } else if next.asked.elapsed() >= UNNOTICED {
            let name = &next.plugin_name;
            self.session.wait_for(Some(Wait::Loading(name).text()));
        }
        let Some(prepared) = next.preparing.poll() else {
            ctx.request_repaint_after(UNNOTICED);
            return;
        };
        let target = Open::Patch {
            track: next.container,
        };
        self.random.next = None;
        self.session.wait_for(None);
        ctx.request_repaint();
        let applied = prepared.and_then(|slot| {
            let plugin_id = slot.plugin.id.clone();
            apply(
                &mut self.session,
                self.engine.as_mut(),
                &mut self.lanes,
                target,
                slot,
                None,
            )
            .map(|()| plugin_id)
        });
        match applied {
            Ok(plugin_id) => self.probe_random(&plugin_id),
            Err(error) => self.session.fail(error),
        }
    }

    /// Opens a spare chain of each instrument random patches come from, one a frame and only
    /// while the hands rest, because each blocks this thread.
    pub(super) fn add_spares(&mut self, ctx: &egui::Context) {
        if self.random.asked.is_some()
            || self.random.next.is_some()
            || self.lanes.contains(&Lane::Waiting)
        {
            return;
        }
        let Some(engine) = &mut self.engine else {
            return;
        };
        if let Some((plugin, preparing)) = &self.random.spare {
            if !self.session.resting() {
                // The session draws on until the phrase has ended.
                return;
            }
            let Some(prepared) = preparing.poll() else {
                return;
            };
            let opened = prepared.and_then(|slot| {
                engine.add_spare(Settings {
                    instrument: Some(slot),
                    ..Settings::default()
                })
            });
            if let Err(error) = opened {
                eprintln!("no spare chain of {plugin}: {error}");
                self.random.failed.push(plugin.clone());
            }
            self.random.spare = None;
            ctx.request_repaint();
            return;
        }
        if let Some(candidate) = self.missing_spare() {
            let plugin = candidate.plugin_id.clone();
            self.random.spare = Some((plugin, prepare(ctx, candidate)));
        }
    }

    /// A patch of the next instrument without a spare chain, once the catalog is read.
    fn missing_spare(&mut self) -> Option<Candidate> {
        let engine = self.engine.as_ref()?;
        let Some(Ok(loaded)) = self.catalog.get() else {
            return None;
        };
        let current = self.session.patch(self.session.selected());
        let plugin = loaded.plugins.iter().find(|id| {
            !plays(current, id) && !engine.has_spare(id) && !self.random.failed.contains(id)
        })?;
        let mut candidates = loaded.candidates.iter();
        candidates.find(|c| c.plugin_id == *plugin).cloned()
    }

    /// The catalog is read, no random patch is on its way and no spare chain is left to open.
    pub(super) fn spares_open(&mut self) -> bool {
        self.catalog.get().is_some()
            && self.random.asked.is_none()
            && self.random.next.is_none()
            && self.random.spare.is_none()
            && self.missing_spare().is_none()
    }

    /// Tells the probe file which plugin the random patch is of.
    fn probe_random(&mut self, plugin_id: &str) {
        let Some(probe) = &mut self.probe else {
            return;
        };
        let plugins = match self.catalog.get() {
            Some(Ok(loaded)) => loaded.plugins.len(),
            _ => 0,
        };
        if let Err(error) = probe.random(plugins, plugin_id) {
            self.session.fail(format!("probe file: {error}"));
            self.probe = None;
        }
    }
}

/// Prepares `candidate` on a worker that wakes the window when it is done.
fn prepare(ctx: &egui::Context, candidate: Candidate) -> Preparing {
    let ctx = ctx.clone();
    Preparing::start(candidate, move || ctx.request_repaint())
}

#[cfg(test)]
#[path = "random_native_tests.rs"]
mod native_tests;
