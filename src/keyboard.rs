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
use requests::{Browse, DRUM_PATCHES, KIT_PATCHES, browse, random};
use sounds::Sound;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

mod analysis_panes;
mod arpeggio;
mod capture;
mod choices;
mod dock;
mod effects;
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
mod repeat;
mod requests;
mod resume;
mod settings_window;
mod setup;
mod sounds;
mod sweep;
mod view;
pub mod window;

pub use dock::SIZE;
pub use effects::EffectEdit;
pub use help::contents as help_contents;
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
    Arpeggio(crate::engine::arpeggio::Command),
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
    /// Every row sweeps once it is read; on at startup.
    macro_auto: bool,
    /// The Simple view's repeat checkbox.
    repeat: bool,
    /// The last phrase that ended, which repeat plays.
    last_phrase: Option<crate::recording::capture::Phrase>,
    /// The container whose lane repeats the last phrase.
    repeating: Option<usize>,
    /// Milliseconds of rest after the repeated phrase's last release.
    rest: u16,
    arpeggio: arpeggio::Arpeggio,
    /// Loop length, also remembered while the range is free.
    measures: u16,
    /// Selected row of the settings.
    item: setup::Item,
    /// Where each pane is.
    dock: dock::Layout,
    /// Where the layout is kept; without it the layout is not saved.
    layout_file: Option<dock::LayoutFile>,
    /// The list of layouts to choose from, while it is open.
    picker: dock::Picker,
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
    /// The container and the change of its effects asked for since the caller last took it.
    effect_edit: Option<(usize, EffectEdit)>,
    effect_row: effects::Row,
    effect_keys: effects::Keys,
    /// A random patch was asked for since the caller last took it.
    random: bool,
    /// What a random patch waits for, shown over the pads meanwhile.
    waiting: Option<String>,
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
            macro_auto: true,
            repeat: false,
            last_phrase: None,
            repeating: None,
            rest: repeat::REST,
            arpeggio: arpeggio::Arpeggio::default(),
            measures: 4,
            item: setup::Item::Range,
            dock: dock::Layout::default(),
            layout_file: None,
            picker: dock::Picker::default(),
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
            effect_edit: None,
            effect_row: effects::Row::default(),
            effect_keys: effects::Keys::default(),
            random: false,
            waiting: None,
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

    pub fn clear_error(&mut self) {
        self.error = None;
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

    /// Keeps the layout in the layout history and writes it, at exit; an open layout list is
    /// cancelled first.
    pub fn save_layout(&mut self) {
        dock::picker::cancel(self, None);
        if let Some(file) = &mut self.layout_file
            && let Err(error) = file.finish(&self.dock)
        {
            eprintln!("{error}");
        }
    }

    /// `entry` is now number `number` of `date`'s history file, pinned too with `pinned`; the
    /// open history pane lists it.
    pub fn kept(&mut self, date: String, number: u64, entry: Entry, pinned: bool) {
        history_window::kept(self, date, number, entry, pinned);
    }

    /// Ends what is being played, at exit: a phrase goes on, a take is committed.
    pub fn finish(&mut self) {
        let at = self.clock.elapsed();
        arpeggio::finish(self, at);
        play::close(self, at);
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
            _ => None,
        })
        .collect()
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

    /// Shows `waiting` over the pads from the next frame on, or nothing.
    pub fn wait_for(&mut self, waiting: Option<String>) {
        self.waiting = waiting;
    }

    /// Nothing the hands do would be late if the next frame took long: no take, no Loop being
    /// captured, and the last phrase has ended.
    pub fn resting(&self) -> bool {
        !self.armed()
            && !phrase::capturing(self)
            && self.recorder.held_pads().next().is_none()
            && !capture::pending(self)
            && self.mouse.iter().all(Option::is_none)
    }

    /// The pads of `container` play the four drum rows.
    pub fn drums(&self, container: usize) -> bool {
        self.sounds[container].drums
    }

    /// The notes of `container` are different drums: rows or a kit.
    pub fn percussion(&self, container: usize) -> bool {
        self.drums(container) || self.sounds[container].kit.is_some()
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
        effects::patched(self, container, patch.effects.len());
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
    /// recording, a Loop capturing or repeating, keys held, keys not yet in the history, an
    /// arpeggio reporting its notes, or a CC1 or Macro sweep running.
    fn ticking(&self) -> bool {
        self.armed()
            || phrase::moving(self)
            || self.recorder.held_pads().next().is_some()
            || capture::pending(self)
            || self.arpeggiating().is_some()
            || self.mouse.iter().any(Option::is_some)
            || self.sweep.is_some()
            || self.sweeping_macros()
            || history_window::auditioning(self)
    }
}

/// Reads this frame's input, then draws the window.
pub fn frame(ui: &mut egui::Ui, s: &mut Session) {
    let ctx = ui.ctx().clone();
    arpeggio::follow(s);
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
    dock::picker::show(&ctx, s);
    dock::show(ui, s);
    arpeggio::follow(s);
    sounds::creation(&ctx, s);
    help::show(&ctx, s);
    palette::end(&ctx, s, suspended);
    if s.ticking() {
        ctx.request_repaint_after(TICK);
    }
}

#[cfg(test)]
mod tests;
