//! What the containers play: the player's browsers and the default kit.
use super::{Keyboard, Lane};
use audio_plugin_keyboard::{
    chain_settings::{PluginState, Settings},
    default_kit,
    drum_kit::Kit,
    engine::Engine,
    i18n,
    keyboard::{EffectEdit, Session},
    resident::{self, Link, Polled},
    resident_ipc::Open,
};
use eframe::egui;

/// Plays `slot` in the container the browser for `target` was opened on; a kit browser's
/// `kit` goes with it.
pub(super) fn apply(
    session: &mut Session,
    engine: Option<&mut Engine>,
    lanes: &mut [Lane],
    target: Open,
    slot: PluginState,
    kit: Option<Kit>,
) -> Result<(), String> {
    let (container, patch, kit) = match kit {
        Some(kit) => {
            let (container, patch, kit) = session.chosen_kit(target, slot, kit)?;
            (container, patch, Some(kit))
        }
        None => {
            let (container, patch) = session.chosen(target, slot)?;
            (container, patch, None)
        }
    };
    play(session, engine, lanes, container, patch)?;
    if let Some(kit) = kit {
        session.set_kit(container, kit);
    }
    Ok(())
}

/// Plays `patch` in `container`, which keeps it once it plays.
fn play(
    session: &mut Session,
    engine: Option<&mut Engine>,
    lanes: &mut [Lane],
    container: usize,
    patch: Settings,
) -> Result<(), String> {
    let engine = engine.ok_or_else(|| i18n::t("error_no_audio"))?;
    match lanes[container] {
        Lane::Open(lane) | Lane::Drums(lane) => {
            engine.retune(lane, session.patch(container), &patch)?
        }
        // A chain not open yet opens with the new patch.
        Lane::Waiting | Lane::Failed => lanes[container] = Lane::Open(engine.open(&patch)?),
    }
    session.set_patch(container, patch);
    Ok(())
}

impl Keyboard {
    /// Shows the browser the keyboard asked for, starting the player on the first request.
    pub(super) fn browse(&mut self) {
        let Some(target) = self.session.take_browse() else {
            return;
        };
        audio_plugin_keyboard::startup::mark(
            audio_plugin_keyboard::startup::Stage::ResidentRequested,
        );
        let shown = match &mut self.resident {
            Some(link) => link.show(target),
            None => resident::resolve(
                &std::env::current_exe().unwrap_or_default(),
                std::env::var_os("PATH"),
            )
            .and_then(|executable| Link::start(&executable, resident::spawn, target))
            .map(|link| self.resident = Some(link)),
        };
        if let Err(error) = shown {
            self.session.browser_closed();
            self.session.fail(error);
        }
    }

    /// Plays the change of the effects the keyboard asked for.
    pub(super) fn edit_effects(&mut self) {
        let Some((container, edit)) = self.session.take_effect_edit() else {
            return;
        };
        let Some(patch) = self.session.edited(container, edit) else {
            return;
        };
        let changed = match (edit, self.lanes[container]) {
            (EffectEdit::Bypass(_), lane) => {
                // A chain not open yet opens with the bypass.
                let switched = match (lane, &self.engine) {
                    (Lane::Open(lane), Some(engine)) => engine.set_bypass(lane, &patch),
                    _ => Ok(()),
                };
                switched.map(|()| self.session.set_bypass(container, patch))
            }
            (EffectEdit::Remove(_) | EffectEdit::Move { .. }, _) => {
                let (session, engine) = (&mut self.session, self.engine.as_mut());
                play(session, engine, &mut self.lanes, container, patch).map(|()| {
                    if let Some(link) = &mut self.resident {
                        link.effects_moved(container);
                    }
                })
            }
        };
        match changed {
            Ok(()) => self.session.effects_edited(container, edit),
            Err(error) => self.session.fail(error),
        }
    }

    /// Plays what the player chose, and gives the keys back when its browser goes away.
    pub(super) fn poll_player(&mut self, ctx: &egui::Context) {
        let Some(link) = &mut self.resident else {
            return;
        };
        let (session, engine, lanes) = (&mut self.session, &mut self.engine, &mut self.lanes);
        let polled = link.poll(ctx, |target, slot, kit| {
            let applied = apply(session, engine.as_mut(), lanes, target, slot, kit);
            if let Err(error) = &applied {
                session.fail(error.clone());
            }
            applied
        });
        match polled {
            Polled::Nothing => {}
            Polled::BrowserClosed => {
                self.session.browser_closed();
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Polled::Closed(error) => {
                self.resident = None;
                self.session.browser_closed();
                self.session.fail(error);
            }
        }
    }

    /// Loads the player's default kit for the Drum Kit container asked for, and adds the
    /// container once it is loaded and no take holds the containers.
    pub(super) fn create_kit(&mut self, ctx: &egui::Context) {
        if self.session.take_kit_request() && self.kit.is_none() && self.loaded_kit.is_none() {
            let ctx = ctx.clone();
            self.kit = Some(default_kit::Creation::from_player(move || {
                ctx.request_repaint()
            }));
        }
        if let Some(loaded) = self.kit.as_ref().and_then(default_kit::Creation::poll) {
            self.kit = None;
            match loaded {
                Ok(loaded) => self.loaded_kit = Some(loaded),
                Err(error) => self
                    .session
                    .fail(i18n::with_error("error_kit_create", error)),
            }
        }
        if self.loaded_kit.is_some() {
            self.session.add_kit(&mut self.loaded_kit);
            // The next frame opens the new container's chain.
            ctx.request_repaint();
        }
    }
}
