//! The keyboard window: pads sounded by keys and mouse, with the controls above them, and the
//! settings, piano, history and analysis of the output beside them as tabs.
//! Words for the instruments collect in the session; the caller hands them to the engine.
use crate::{
    chain_settings::{PluginState, Settings as Patch},
    drum_kit::Kit,
    engine::{click::Click, phrase::Command},
    history::Entry,
    recording::{Key, Pad, Recorder, Settings, capture::Keys},
    resident_ipc::Open,
};
use eframe::egui;
use sounds::Sound;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

mod analysis_panes;
mod capture;
mod choices;
mod dock;
mod help;
mod history_window;
mod kit;
pub(crate) mod macros;
mod owner;
mod palette;
mod panel;
mod phrase;
mod piano;
mod play;
mod resume;
mod settings_window;
mod setup;
mod sounds;
mod sweep;
mod view;
pub mod window;

pub use dock::SIZE;
pub use resume::{Autosave, Status};
pub use window::TITLE;

/// Ticks per quarter note of what the keyboard records.
const DIVISION: u16 = 480;
/// 120 BPM, the editor's tempo of a song without one.
const TEMPO: u32 = 500_000;
/// How soon the window draws again while something moves with time.
const TICK: Duration = Duration::from_millis(8);

/// What the session hands to a container's instrument, in the order it happened.
#[derive(Clone, Debug, PartialEq)]
pub enum Sent {
    Word(u32),
    Phrase(Command),
    /// The history entry the container's instrument auditions.
    Audition(Command),
}

pub struct Session {
    clock: Instant,
    /// What the keyboard pane shows and what its keys reach.
    view: view::View,
    sounds: Vec<Sound>,
    selected: usize,
    /// The highlighted kind in the new container dialog, while it is open.
    new_sound: Option<usize>,
    recorder: Recorder,
    /// Counts a Loop take in and keeps its beat; the audio thread plays it.
    click: Arc<Click>,
    /// The keys played, grouped into phrases until each goes to the history.
    phrases: Keys,
    /// Phrases, takes and replaced Loops for the history, in the order they ended.
    entries: Vec<Entry>,
    /// Loops for the history that are also pinned.
    pinned: Vec<Entry>,
    /// The phrase loop switch was on for some container; new containers start with it on.
    phrase_loop: bool,
    /// When the CC1 sweep started on the session's clock; `None` holds it at its start.
    sweep: Option<Duration>,
    /// The Macros the selected container's patch routes, once the rows were drawn for it.
    macro_rows: Option<Vec<macros::Row>>,
    /// When each Macro 1-8 started its sweep; `None` leaves it at what the instrument has.
    macro_sweeps: [Option<Instant>; macros::MACROS],
    /// Where each stopped sweep left its Macro; the patch's own value until a sweep stops.
    macro_held: [Option<u8>; macros::MACROS],
    /// Loop length, also remembered while the range is free.
    measures: u16,
    /// Selected row of the settings.
    item: setup::Item,
    /// Where each pane is.
    dock: dock::Layout,
    /// Where the layout is kept; without it the layout is not saved.
    layout_file: Option<dock::LayoutFile>,
    help: help::Help,
    /// The history pane, while it is open.
    history: Option<history_window::Browser>,
    /// What the analysis panes draw.
    analysis: analysis_panes::Seen,
    /// Where the history files are; without it the history pane lists nothing.
    history_dir: Option<PathBuf>,
    /// The pad the mouse holds in each `window::Pointer` window.
    mouse: [Option<Pad>; 2],
    /// The window whose pads the keys play; the keys release them once it loses them.
    key_window: Option<dock::Host>,
    error: Option<String>,
    /// A key handler acted on a key since the palette last looked; the command it dispatched
    /// runs only then.
    handled: bool,
    /// The chosen palette candidate waiting for its pane to get the keys.
    route: Option<palette::Route>,
    /// What each container's instrument gets, by the container's index, in order.
    words: Vec<(usize, Sent)>,
    /// The browser asked for since the caller last took it.
    browse: Option<Browse>,
    /// A random patch was asked for since the caller last took it.
    random: bool,
    /// A Drum Kit container was asked for since the caller last took it.
    kit_asked: bool,
    /// Counts the kit browsers asked for, so a selection for an earlier one is refused.
    kit_request: u64,
    /// Where each pad was drawn last, in points from the window's client area.
    pads: Vec<(Pad, egui::Rect)>,
    /// Reads a Win32 virtual key; replaced by tests.
    down: fn(u8) -> bool,
}

impl Session {
    pub fn new(down: fn(u8) -> bool) -> Self {
        let settings = Settings::new(Key::default(), TEMPO);
        Self {
            clock: Instant::now(),
            view: view::View::default(),
            sounds: vec![Sound::new("Init Saw".into(), false, false)],
            selected: 0,
            new_sound: None,
            recorder: Recorder::new(DIVISION, settings).expect("valid timing"),
            click: Arc::new(Click::new()),
            phrases: Keys::default(),
            entries: vec![],
            pinned: vec![],
            phrase_loop: false,
            sweep: None,
            macro_rows: None,
            macro_sweeps: [None; macros::MACROS],
            macro_held: [None; macros::MACROS],
            measures: 4,
            item: setup::Item::Range,
            dock: dock::Layout::default(),
            layout_file: None,
            help: help::Help::default(),
            history: None,
            analysis: analysis_panes::Seen::default(),
            history_dir: None,
            mouse: [None; 2],
            key_window: None,
            error: None,
            handled: false,
            route: None,
            words: vec![],
            browse: None,
            random: false,
            kit_asked: false,
            kit_request: 0,
            pads: vec![],
            down,
        }
    }

    /// Shown on the window's last line.
    pub fn fail(&mut self, error: String) {
        self.error = Some(error);
    }

    /// How many containers there are; the words of each address it by its index.
    pub fn containers(&self) -> usize {
        self.sounds.len()
    }

    /// The container the pads play.
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// The metronome the engine mixes in.
    pub fn click(&self) -> Arc<Click> {
        self.click.clone()
    }

    /// A pane that shows the analysis of the output is open; the caller keeps the analysis
    /// running meanwhile.
    pub fn analyzing(&self) -> bool {
        analysis_panes::wanted(self)
    }

    /// The analysis the panes draw from now on; none while it is stopped.
    pub fn see_analysis(&mut self, scope: Option<&crate::scope::Scope>) {
        analysis_panes::see(self, scope);
    }

    /// The phrases and takes that ended since the last call, for the history.
    pub fn take_entries(&mut self) -> Vec<Entry> {
        std::mem::take(&mut self.entries)
    }

    /// The Loops kept with `to song` since the last call, for the history and its pins.
    pub fn take_pinned(&mut self) -> Vec<Entry> {
        std::mem::take(&mut self.pinned)
    }

    /// The history pane lists the files under `dir`.
    pub fn keep_history_in(&mut self, dir: PathBuf) {
        self.history_dir = Some(dir);
    }

    /// Takes the layout kept in `dir` and keeps it there from now on; the main window's
    /// place it holds, outer position and inner size.
    pub fn keep_layout_in(&mut self, dir: &std::path::Path) -> Option<egui::Rect> {
        let (file, layout) = dock::LayoutFile::open(dir);
        self.dock = layout;
        self.layout_file = Some(file);
        self.dock.main
    }

    /// Writes the layout, at exit.
    pub fn save_layout(&mut self) {
        if let Some(file) = &mut self.layout_file {
            file.save(&self.dock);
        }
    }

    /// `entry` is now number `number` of `date`'s history file, pinned too with `pinned`; the
    /// open history pane lists it.
    pub fn kept(&mut self, date: String, number: u64, entry: Entry, pinned: bool) {
        history_window::kept(self, date, number, entry, pinned);
    }

    /// Ends what is being played, at exit: a phrase goes on, a take is committed.
    pub fn finish(&mut self) {
        play::close(self, self.clock.elapsed());
    }

    /// What was sent since the last call, each with its container's index.
    pub fn take_sent(&mut self) -> Vec<(usize, Sent)> {
        std::mem::take(&mut self.words)
    }

    /// The words among what was sent since the last call.
    #[cfg(test)]
    pub fn take_words(&mut self) -> Vec<(usize, u32)> {
        let sent = self.take_sent().into_iter();
        sent.filter_map(|(i, sent)| match sent {
            Sent::Word(word) => Some((i, word)),
            Sent::Phrase(_) | Sent::Audition(_) => None,
        })
        .collect()
    }

    /// The browser asked for since the last call, for the selected container; a kit
    /// container's patches are its kits.
    pub fn take_browse(&mut self) -> Option<Open> {
        let track = self.selected;
        match self.browse.take()? {
            Browse::Patch => kit::browser(self).or(Some(Open::Patch { track })),
            Browse::Effect => Some(Open::Effect { track, slot: None }),
        }
    }

    /// A Drum Kit container was asked for since the last call.
    pub fn take_kit_request(&mut self) -> bool {
        std::mem::take(&mut self.kit_asked)
    }

    /// Adds a Drum Kit container playing the instrument and kit taken from `loaded`, and plays
    /// it; while a take is armed, they stay in `loaded` to wait for it.
    pub fn add_kit(&mut self, loaded: &mut Option<(PluginState, Kit)>) {
        if self.armed() {
            return;
        }
        if let Some((instrument, kit)) = loaded.take() {
            sounds::create_kit(self, instrument, kit);
        }
    }

    /// The container a random patch was asked for since the last call.
    pub fn take_random(&mut self) -> Option<usize> {
        std::mem::take(&mut self.random).then_some(self.selected)
    }

    /// The pads of `container` play the four drum rows.
    pub fn drums(&self, container: usize) -> bool {
        self.sounds[container].drums
    }

    /// The container a browser selection for `target` goes to, and its chain with `slot` in
    /// place; `set_patch` keeps it once the chain plays it.
    pub fn chosen(&self, target: Open, slot: PluginState) -> Result<(usize, Patch), String> {
        sounds::chosen(self, target, slot)
    }

    /// The container a kit browser selection for `target` goes to, its chain with
    /// `instrument`, and the kit; `set_patch` and `set_kit` keep them once the chain plays.
    pub fn chosen_kit(
        &self,
        target: Open,
        instrument: PluginState,
        chosen: Kit,
    ) -> Result<(usize, Patch, Kit), String> {
        kit::chosen(self, target, instrument, chosen)
    }

    pub fn set_kit(&mut self, container: usize, chosen: Kit) {
        kit::set(self, container, chosen);
    }

    /// The instrument and effects of `container`.
    pub fn patch(&self, container: usize) -> &Patch {
        &self.sounds[container].patch
    }

    /// Plays `patch` in `container`; the Macros stop and follow the new patch.
    pub fn set_patch(&mut self, container: usize, patch: Patch) {
        self.sounds[container].patch = patch;
        macros::forget(self);
    }

    /// Where `pad` was drawn last, in points from the window's client area.
    pub fn pad_rect(&self, pad: Pad) -> Option<egui::Rect> {
        self.pads.iter().find(|(p, _)| *p == pad).map(|&(_, r)| r)
    }

    pub fn settings(&self) -> &Settings {
        self.recorder.settings()
    }

    fn settings_mut(&mut self) -> &mut Settings {
        self.recorder.settings_mut()
    }

    fn sound(&self) -> &Sound {
        &self.sounds[self.selected]
    }

    /// A Loop repeats on the selected container.
    #[cfg(test)]
    fn looping(&self) -> bool {
        phrase::looping(self)
    }

    /// The Full view: recording, the phrase loop and the containers are in reach.
    fn full(&self) -> bool {
        self.view == view::View::Full
    }

    /// A take counts in or records.
    fn armed(&self) -> bool {
        self.recorder.started() || self.click.requested()
    }

    /// Something here changes with the clock rather than with input: a take counting in or
    /// recording, a Loop capturing or repeating, keys held, keys not yet in the history, or a
    /// CC1 or Macro sweep running.
    fn ticking(&self) -> bool {
        self.armed()
            || phrase::moving(self)
            || self.recorder.held_pads().next().is_some()
            || capture::pending(self)
            || self.mouse.iter().any(Option::is_some)
            || self.sweep.is_some()
            || self.sweeping_macros()
            || history_window::auditioning(self)
    }
}

/// The player's browsers the keyboard opens.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Browse {
    Patch,
    Effect,
}

/// The drum rows play the catalog's drum patches; nothing else is chosen for them.
const DRUM_PATCHES: &str = "Drumのcontainerの音色は行ごとに決まっていて、変えられません";
/// A kit's instrument comes with the names of its notes.
const KIT_PATCHES: &str = "Drum kitのcontainerの音色はkitのbrowserで選びます";

/// Asks for `browse` on the selected container.
fn browse(s: &mut Session, browse: Browse) {
    if s.sound().drums {
        s.fail(DRUM_PATCHES.into());
    } else {
        s.browse = Some(browse);
    }
}

/// Asks for a random patch on the selected container.
fn random(s: &mut Session) {
    if s.sound().drums {
        s.fail(DRUM_PATCHES.into());
    } else if s.sound().kit.is_some() {
        s.fail(KIT_PATCHES.into());
    } else {
        s.random = true;
    }
}

/// Reads this frame's input, then draws the window.
pub fn frame(ui: &mut egui::Ui, s: &mut Session) {
    let ctx = ui.ctx().clone();
    play::advance(s);
    history_window::advance(s);
    palette::advance(s);
    // Without native windows every window shares the main one's input.
    let host = if ctx.embed_viewports() {
        s.dock.keys()
    } else {
        dock::Host::Main
    };
    let suspended = palette::begin(&ctx, s, host);
    play::process(&ctx, s, host);
    sweep::follow(s, s.clock.elapsed());
    dock::show(ui, s);
    sounds::creation(&ctx, s);
    help::show(&ctx, s);
    palette::end(&ctx, s, suspended);
    if s.ticking() {
        ctx.request_repaint_after(TICK);
    }
}

#[cfg(test)]
mod tests;
