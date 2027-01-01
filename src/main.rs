use audio_plugin_keyboard::{
    add_japanese_font,
    catalog::Catalog,
    chain::Chain,
    chain_settings::PluginState,
    command_palette, default_kit,
    drum_kit::Kit,
    engine::{Engine, Output, probe::ProbeFile},
    history, i18n,
    keyboard::{self, Autosave, SIZE, Sent, Session, TITLE},
    native_library, pads,
    recording::Pad,
    resident::Link,
    startup::{self, Stage},
    storage_paths, surge_data_home, workspace,
};
use eframe::egui;
use std::path::PathBuf;

#[path = "main/install.rs"]
mod install;
#[path = "main/patches.rs"]
mod patches;
#[path = "main/random.rs"]
mod random;

/// How often the UI thread drains the probe while it is enabled.
const PROBE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(20);
/// How often the UI thread looks whether the startup trace can be written.
const TRACE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(20);

fn main() -> eframe::Result<()> {
    if let Err(error) = i18n::initialize(&std::env::args().collect::<Vec<_>>()) {
        eprintln!("{error}");
        std::process::exit(2);
    }
    startup::init(std::time::Instant::now());
    let unavailable = || eframe::Error::AppCreation("LOCALAPPDATA is unavailable".into());
    let dir = storage_paths::directory().ok_or_else(unavailable)?;
    let cache = storage_paths::cache_directory().ok_or_else(unavailable)?;
    // SAFETY: no GUI, plugin library, or application worker has started yet.
    if let Err(error) = unsafe { surge_data_home::before_threads(&cache) } {
        eprintln!("surge data home: {error}");
    }
    // Kept until exit: every native host must be destroyed before the library.
    let _native_library = native_library::load_at(&cache).map_err(eframe::Error::AppCreation)?;
    // The selected container's patch is needed to sound; the others are in the same file.
    let mut session = Session::new(pads::key_down);
    session.keep_history_in(dir.clone());
    session.restore(
        workspace::read_containers(&workspace::containers_path(&dir)),
        workspace::read_json(&workspace::status_path(&dir)),
    );
    // The main window's place is needed to open it.
    let place = session.keep_layout_in(&dir);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size(place.map_or(SIZE, |p| p.size()));
    if let Some(place) = place {
        viewport = viewport.with_position(place.min);
    }
    let options = eframe::NativeOptions {
        viewport,
        // Ctrl+V and Ctrl+X are the keyboard's Velocity and Effects keys, not clipboard events.
        clipboard_shortcuts: false,
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(|cc| {
            command_palette::configure(&cc.egui_ctx, Some(&dir));
            Ok(Box::new(Keyboard::start(session, dir)))
        }),
    )
}

/// The engine lane of a container's chain.
#[derive(Clone, Copy, PartialEq)]
enum Lane {
    /// Opens after the first frame, so the selected container sounds without waiting for it.
    Waiting,
    Open(usize),
    /// A drum container's lane playing the catalog's drum rows.
    Drums(usize),
    /// Its chain could not open; its keys are dropped.
    Failed,
}

struct Keyboard {
    engine: Option<Engine>,
    probe: Option<ProbeFile>,
    session: Session,
    lanes: Vec<Lane>,
    /// The cat-plugin-player that shows the browsers, from the first one asked for.
    resident: Option<Link>,
    /// The app's data directory, which holds the history.
    dir: PathBuf,
    autosave: Autosave,
    /// The window has been drawn once.
    shown: bool,
    /// Read after the first frame, for random patches and the drum rows.
    catalog: Catalog,
    random: random::Random,
    /// The drum rows' chains opened so far for the next drum container.
    rows: Vec<Chain>,
    /// The drum rows could not play, and the error was shown.
    rows_failed: bool,
    /// The player's default kit being loaded for a new Drum Kit container.
    kit: Option<default_kit::Creation>,
    /// The loaded kit, until a take no longer holds the containers.
    loaded_kit: Option<(PluginState, Kit)>,
    install: install::Install,
}

impl Keyboard {
    /// Opens the selected container's instrument, then starts the stream that plays it.
    fn start(session: Session, dir: PathBuf) -> Self {
        let mut keyboard = Self::silent(session, dir);
        if let Err(error) = keyboard.start_audio() {
            keyboard.session.fail(error);
        }
        keyboard.offer_surge();
        keyboard
    }

    /// The keyboard before its stream has started.
    fn silent(session: Session, dir: PathBuf) -> Self {
        Self {
            engine: None,
            probe: None,
            lanes: vec![Lane::Waiting; session.containers()],
            session,
            resident: None,
            autosave: Autosave::new(dir.clone()),
            dir,
            shown: false,
            catalog: Catalog::default(),
            random: Default::default(),
            rows: vec![],
            rows_failed: false,
            kit: None,
            loaded_kit: None,
            install: Default::default(),
        }
    }

    /// Opens one waiting chain per frame, the selected container's first, so the keys are
    /// read between them; the other containers play on.
    fn open_waiting(&mut self, ctx: &egui::Context) {
        self.lanes.resize(self.session.containers(), Lane::Waiting);
        let selected = self.session.selected();
        let next = (self.lanes[selected] == Lane::Waiting)
            .then_some(selected)
            .or_else(|| self.lanes.iter().position(|l| *l == Lane::Waiting));
        let Some(container) = next else {
            startup::mark(Stage::AllChainsReady);
            return;
        };
        // Without a stream no chain plays; its error is already shown.
        let Some(engine) = self.engine.as_mut() else {
            self.lanes.fill(Lane::Failed);
            return;
        };
        self.lanes[container] = match engine.open(self.session.patch(container)) {
            Ok(lane) => Lane::Open(lane),
            Err(error) => {
                self.session.fail(error);
                Lane::Failed
            }
        };
        ctx.request_repaint();
    }

    /// Opens one drum row's chain per frame for the next drum container still playing
    /// Init Saw, and plays the rows once all are open.
    fn open_rows(&mut self, ctx: &egui::Context) {
        let next = (0..self.lanes.len()).find_map(|container| match self.lanes[container] {
            Lane::Open(lane) if self.session.drums(container) => Some((container, lane)),
            _ => None,
        });
        let (Some((container, lane)), Some(engine)) = (next, self.engine.as_mut()) else {
            return;
        };
        let kit = match self.catalog.get() {
            None => return,
            Some(Ok(loaded)) => loaded.drums.as_ref(),
            Some(Err(error)) => Err(error),
        };
        let opened = kit.map_err(String::clone).and_then(|kit| {
            if self.rows.len() < kit.len() {
                self.rows.push(engine.open_chain(&kit[self.rows.len()])?);
            }
            if self.rows.len() == kit.len() {
                engine.drums(lane, std::mem::take(&mut self.rows))?;
                self.lanes[container] = Lane::Drums(lane);
            }
            Ok(())
        });
        match opened {
            Ok(()) => ctx.request_repaint(),
            Err(error) => {
                self.rows.clear();
                if !self.rows_failed {
                    self.session
                        .fail(i18n::with_error("error_drum_rows", error));
                }
                self.rows_failed = true;
            }
        }
    }

    fn lane(&self, container: usize) -> Option<usize> {
        match self.lanes.get(container) {
            Some(Lane::Open(lane) | Lane::Drums(lane)) => Some(*lane),
            _ => None,
        }
    }

    fn start_audio(&mut self) -> Result<(), String> {
        let output = Output::open_default()?;
        let rate = output.sample_rate();
        let selected = self.session.selected();
        let chain = Chain::open(rate, self.session.patch(selected));
        if chain.is_ok() {
            startup::mark(Stage::FirstChainReady);
        }
        self.probe = ProbeFile::from_env(rate).transpose()?;
        let engine = self.engine.insert(Engine::start(
            &output,
            self.probe.as_ref().map(ProbeFile::probe),
            self.session.click(),
        )?);
        startup::mark(Stage::StreamBuilt);
        // A chain that cannot open stays silent; the stream still runs for the others.
        let lane = chain.and_then(|chain| engine.add(chain));
        self.lanes[selected] = lane.as_ref().map_or(Lane::Failed, |&l| Lane::Open(l));
        lane.map(|_| ())
    }

    /// Adds what ended to today's history file, and pins the Loops kept with `to song`.
    fn keep(&mut self) {
        let entries = self.session.take_entries().into_iter().map(|e| (e, false));
        let pinned = self.session.take_pinned().into_iter().map(|e| (e, true));
        for (entry, pinned) in entries.chain(pinned).collect::<Vec<_>>() {
            let date = history::today();
            let path = history::day_path(&self.dir, &date);
            let kept = history::append(&path, &entry).and_then(|number| {
                if pinned {
                    let pin = history::Pin {
                        date: date.clone(),
                        number,
                    };
                    history::pin(&history::pins_path(&self.dir), pin)?;
                }
                Ok(number)
            });
            match kept {
                Ok(number) => self.session.kept(date, number, entry, pinned),
                Err(error) => self
                    .session
                    .fail(i18n::with_error("error_history_unsaved", error)),
            }
        }
    }

    /// Only the selected container sweeps its Macros; one left behind stops with its sweeps.
    fn sweep_macros(&mut self) {
        let (selected, sweeps) = self.session.macros();
        let lanes: Vec<_> = (0..self.session.containers())
            .filter_map(|container| Some((container, self.lane(container)?)))
            .collect();
        let Some(engine) = &mut self.engine else {
            return;
        };
        for (container, lane) in lanes {
            let played = container == selected;
            let sweeps = if played { sweeps } else { Default::default() };
            if let Err(error) = engine.macros(lane, sweeps) {
                self.session.fail(error);
            }
        }
        if let Some(error) = engine.macro_failure() {
            self.session.fail(error);
        }
    }

    /// Keeps the analysis of the output running while a pane shows it.
    fn analyze(&mut self) {
        let Some(engine) = &mut self.engine else {
            return;
        };
        if let Err(error) = engine.analyze(self.session.analyzing()) {
            self.session.fail(error);
        }
    }

    /// No instrument is left to open: opening one blocks the keys.
    fn settled(&mut self) -> bool {
        let rows = (0..self.lanes.len())
            .any(|c| matches!(self.lanes[c], Lane::Open(_)) && self.session.drums(c));
        (!rows || self.rows_failed)
            && !self.lanes.contains(&Lane::Waiting)
            && self.kit.is_none()
            && self.loaded_kit.is_none()
            && !self.install.reread
            && self.spares_open()
    }

    /// Hands the notes the arpeggio played to the session, for the history.
    fn hear_arpeggio(&mut self) {
        let Some(container) = self.session.arpeggiating() else {
            return;
        };
        let lane = self.engine.as_ref().zip(self.lane(container));
        let played = lane.map_or(vec![], |(engine, lane)| engine.arpeggio_played(lane));
        self.session.arpeggio_played(played);
    }

    fn write_probe(&mut self, ctx: &egui::Context) {
        if self.probe.is_none() {
            return;
        }
        let settled = self.settled();
        let Some(probe) = &mut self.probe else {
            return;
        };
        let places = [
            ("pad", self.session.pad_rect(Pad::Row { row: 0, column: 0 })),
            ("hold", self.session.arpeggio_hold_rect()),
        ];
        let written = places
            .into_iter()
            .filter_map(|(name, rect)| Some((name, rect?.center() * ctx.pixels_per_point())))
            .try_for_each(|(name, at)| probe.place(name, at))
            .and_then(|()| probe.settled(settled))
            .and_then(|()| probe.write());
        if let Err(error) = written {
            self.session.fail(format!("probe file: {error}"));
            self.probe = None;
        }
        ctx.request_repaint_after(PROBE_INTERVAL);
    }
}

impl Keyboard {
    fn frame(&mut self, ui: &mut egui::Ui) {
        if let Some(engine) = &mut self.engine {
            engine.pump();
            self.session.see_analysis(engine.analysis());
        }
        self.hear_arpeggio();
        let ctx = ui.ctx().clone();
        if !self.install_dialog(&ctx) {
            keyboard::frame(ui, &mut self.session);
        }
        self.analyze();
        if self.shown {
            // After the first frame: reading the font is not on the way to the first sound.
            add_japanese_font(&ctx);
            self.open_waiting(&ctx);
            self.reread_catalog();
            let repaint = ctx.clone();
            self.catalog.start(move || repaint.request_repaint());
            if !self.rows_failed && !self.install.reread {
                self.open_rows(&ctx);
            }
        } else {
            self.lanes.resize(self.session.containers(), Lane::Waiting);
            ctx.request_repaint();
        }
        if !self.shown {
            startup::mark(Stage::FirstFrame);
        }
        self.shown = true;
        self.browse();
        self.edit_effects();
        self.poll_player(&ctx);
        self.random(&ctx);
        self.poll_random(&ctx);
        self.create_kit(&ctx);
        self.add_spares(&ctx);
        let sent = self.session.take_sent();
        if let Some(engine) = &self.engine {
            for (container, sent) in sent {
                let Some(lane) = self.lane(container) else {
                    continue;
                };
                match sent {
                    Sent::Word(word) => engine.send(lane, &[word]),
                    Sent::Phrase(command) => engine.phrase(lane, command),
                    Sent::Audition(command) => engine.audition(lane, command),
                    Sent::Arpeggio(command) => engine.arpeggio(lane, command),
                }
            }
            let (container, sweep, modulation) = self.session.modulation();
            if let Some(lane) = self.lane(container) {
                engine.modulate(lane, sweep, modulation);
            }
            for container in 0..self.session.containers() {
                if let Some(lane) = self.lane(container) {
                    engine.percussion(lane, self.session.percussion(container));
                }
            }
        }
        self.sweep_macros();
        self.keep();
        self.autosave.follow(&mut self.session, false);
        self.write_probe(&ctx);
        if startup::flush_if_ready() {
            ctx.request_repaint_after(TRACE_INTERVAL);
        }
    }
}

impl eframe::App for Keyboard {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.hear_arpeggio();
        self.session.finish();
        self.session.save_layout();
        self.keep();
        self.autosave.follow(&mut self.session, true);
        startup::flush();
    }
}

#[cfg(test)]
#[path = "main/effects_native_tests.rs"]
mod effects_native_tests;

#[cfg(test)]
#[path = "main/arpeggio_native_tests.rs"]
mod arpeggio_native_tests;
