//! What the containers play: the player's browsers, random patches and the default kit.
use super::{Keyboard, Lane};
use audio_plugin_keyboard::{
    catalog::{self, Preparing},
    chain_settings::PluginState,
    default_kit,
    drum_kit::Kit,
    engine::Engine,
    keyboard::Session,
    resident::{self, Link, Polled},
    resident_ipc::Open,
};
use eframe::egui;

/// Plays `slot` in the container the browser for `target` was opened on; a kit browser's
/// `kit` goes with it.
fn apply(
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
    let engine = engine.ok_or("音声出力がありません")?;
    match lanes[container] {
        Lane::Open(lane) | Lane::Drums(lane) => {
            engine.retune(lane, session.patch(container), &patch)?
        }
        // A chain not open yet opens with the chosen patch.
        Lane::Waiting | Lane::Failed => lanes[container] = Lane::Open(engine.open(&patch)?),
    }
    session.set_patch(container, patch);
    if let Some(kit) = kit {
        session.set_kit(container, kit);
    }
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
            self.session.fail(error);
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
            Polled::BrowserClosed => ctx.send_viewport_cmd(egui::ViewportCommand::Focus),
            Polled::Closed(error) => {
                self.resident = None;
                self.session.fail(error);
            }
        }
    }

    /// Prepares a random patch for the container that asked, once the catalog is read. Asking
    /// again while one is prepared does nothing.
    pub(super) fn random(&mut self, ctx: &egui::Context) {
        if let Some(container) = self.session.take_random()
            && self.preparing.is_none()
        {
            self.asked = Some(container);
        }
        let Some(container) = self.asked else {
            return;
        };
        let candidate = match self.catalog.get() {
            None => return,
            Some(Err(error)) => Err(format!("音色のcatalogを読めません: {error}")),
            Some(Ok(loaded)) => catalog::choose(&loaded.candidates, &mut rand::thread_rng())
                .cloned()
                .ok_or_else(|| "catalogの音色を鳴らせるpluginが入っていません".to_string()),
        };
        self.asked = None;
        match candidate {
            Ok(candidate) => {
                let ctx = ctx.clone();
                let done = move || ctx.request_repaint();
                self.preparing = Some(Preparing::start(container, candidate, done));
            }
            Err(error) => self.session.fail(error),
        }
    }

    /// Plays the random patch once it is prepared.
    pub(super) fn poll_random(&mut self) {
        let Some(preparing) = &self.preparing else {
            return;
        };
        let Some(prepared) = preparing.poll() else {
            return;
        };
        let target = Open::Patch {
            track: preparing.container,
        };
        self.preparing = None;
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

    /// Tells the probe file which plugin the random patch is of.
    fn probe_random(&mut self, plugin_id: &str) {
        let Some(probe) = &mut self.probe else {
            return;
        };
        let plugins = match self.catalog.get() {
            Some(Ok(loaded)) => catalog::plugins(&loaded.candidates).len(),
            _ => 0,
        };
        if let Err(error) = probe.random(plugins, plugin_id) {
            self.session.fail(format!("probe file: {error}"));
            self.probe = None;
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
                Err(error) => self.session.fail(format!("Drum kitを作れません: {error}")),
            }
        }
        if self.loaded_kit.is_some() {
            self.session.add_kit(&mut self.loaded_kit);
            // The next frame opens the new container's chain.
            ctx.request_repaint();
        }
    }
}
