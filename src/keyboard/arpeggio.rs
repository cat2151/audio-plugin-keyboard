//! The Simple view's arpeggiator: while its pane is open, the keys choose the notes of a lap and
//! the audio thread plays them one by one. Closing the pane by any way turns it off, so no switch
//! can disagree with what is on screen.
use super::{
    Sent, Session,
    dock::{self, Pane},
    panel, play, window,
};
use crate::{
    command_palette::shortcut_hint,
    engine::arpeggio::{Command, Steps},
    i18n::t,
};
use cmrt_arpeggiator::ArpPattern;
use eframe::egui;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

mod history;

pub(super) use history::finish;

/// One row of controls in the margin of its pane, as wide as the keyboard's.
pub(super) const SIZE: egui::Vec2 = egui::vec2(window::PANE.x, 42.0);
const OCTAVES: RangeInclusive<u8> = 1..=3;
/// The length of a note in milliseconds, and the steps it moves in.
const MS: RangeInclusive<u16> = 30..=500;
const MS_STEP: u16 = 5;
/// The notes `Random` draws, which then repeat.
const RANDOM: usize = 16;

/// The orders offered of those cmrt's grid sequencer has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pattern {
    Up,
    Down,
    UpDown,
    Random,
}

impl Pattern {
    const ALL: [Self; 4] = [Self::Up, Self::Down, Self::UpDown, Self::Random];

    fn order(self) -> ArpPattern {
        match self {
            Self::Up => ArpPattern::Up,
            Self::Down => ArpPattern::Down,
            Self::UpDown => ArpPattern::UpDown,
            Self::Random => ArpPattern::Random,
        }
    }
}

/// What the pane sets, as `status.json` holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// The notes go on without their keys, until the next chord.
    pub(super) hold: bool,
    pub(super) pattern: Pattern,
    pub(super) octaves: u8,
    pub(super) ms: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hold: false,
            pattern: Pattern::Up,
            octaves: 2,
            ms: 125,
        }
    }
}

impl Settings {
    /// Within what the pane can set.
    pub(super) fn fitted(self) -> Self {
        Self {
            octaves: self.octaves.clamp(*OCTAVES.start(), *OCTAVES.end()),
            ms: self.ms.clamp(*MS.start(), *MS.end()),
            ..self
        }
    }
}

#[derive(Default)]
pub(super) struct Arpeggio {
    pub(super) settings: Settings,
    /// The keys come here; `follow` keeps it to the pane, releasing the keys pressed before.
    on: bool,
    /// The notes of the keys held.
    held: Steps,
    /// The notes the lap is made of: those held, or with `hold` those of the last chord.
    chord: Steps,
    /// The lap sent last. Kept because another length must not draw `Random` anew.
    steps: Steps,
    /// Counts the chords `hold` keeps: each is one entry of the history.
    count: u32,
    /// The container that plays it.
    playing: Option<usize>,
    pub(super) reports: history::Reports,
    hold_rect: Option<egui::Rect>,
}

impl Session {
    /// Where the pane's `hold` checkbox was drawn last, in points from its window's client area.
    pub fn arpeggio_hold_rect(&self) -> Option<egui::Rect> {
        self.arpeggio.hold_rect
    }
}

/// The pane is there, in whatever window and folded or not.
fn shown(s: &Session) -> bool {
    !s.full() && s.dock.has(Pane::Arpeggio)
}

/// An octave up is another drum, so the drum rows and kits play as without it.
fn fits(s: &Session) -> bool {
    !s.sound().drums && s.sound().kit.is_none()
}

/// The keys go to the arpeggio and `hold` is on, so no phrase may repeat over it.
pub(super) fn holding(s: &Session) -> bool {
    on(s) && s.arpeggio.settings.hold
}

/// The keys go to the arpeggio.
pub(super) fn on(s: &Session) -> bool {
    s.arpeggio.on
}

/// Follows the pane: when it came or went, the keys are released the way they were pressed and
/// what sounds stops. The Full view has no button to close it with, so it goes there.
pub(super) fn follow(s: &mut Session) {
    // A layout the list only shows stays as it is.
    if s.full() && s.dock.has(Pane::Arpeggio) && !s.picker.active() {
        dock::close(s, Pane::Arpeggio);
    }
    let on = shown(s) && fits(s);
    if on != s.arpeggio.on {
        play::leave(s);
        s.arpeggio.on = on;
    }
}

/// The button and Ctrl+A: opens the pane, or closes it.
pub(super) fn toggle(s: &mut Session) {
    dock::toggle(s, Pane::Arpeggio, false);
    follow(s);
}

/// Without repeats, from low to high: `chord` and the octaves above it, up to the highest pitch.
fn voices(chord: &[(u8, u8)], octaves: u8) -> Steps {
    let mut voices: Steps = vec![];
    for octave in 0..octaves {
        for &(pitch, velocity) in chord {
            let pitch = pitch.saturating_add(12 * octave);
            // The key's own velocity comes before that of an octave above another key.
            if pitch < 128 && !voices.iter().any(|(p, _)| *p == pitch) {
                voices.push((pitch, velocity));
            }
        }
    }
    voices.sort_unstable();
    voices
}

/// `RANDOM` of `count` voices, none twice in a row, from the last to the first either.
fn drawn(count: usize) -> Vec<usize> {
    let mut order: Vec<usize> = vec![];
    for i in 0..RANDOM {
        let beside = [
            order.last().copied(),
            order.first().copied().filter(|_| i + 1 == RANDOM),
        ];
        let free: Vec<usize> = (0..count).filter(|v| !beside.contains(&Some(*v))).collect();
        order.push(match free.len() {
            0 => 0,
            n => free[rand::thread_rng().gen_range(0..n)],
        });
    }
    order
}

/// One lap over `chord`.
pub(super) fn lap(chord: &[(u8, u8)], settings: Settings) -> Steps {
    let voices = voices(chord, settings.octaves);
    if voices.is_empty() {
        return voices;
    }
    let order = settings.pattern.order().voice_sequence(voices.len());
    let order = order.unwrap_or_else(|| drawn(voices.len()));
    order.into_iter().map(|voice| voices[voice]).collect()
}

/// Plays the lap at the length set.
fn send(s: &mut Session) {
    let (container, a) = (s.selected, &mut s.arpeggio);
    a.playing = Some(container);
    a.reports.from = Some(container);
    let play = Command::Play {
        steps: a.steps.clone(),
        ms: a.settings.ms,
        chord: a.settings.hold.then_some(a.count),
    };
    s.words.push((container, Sent::Arpeggio(play)));
}

/// Plays a new lap over `chord`, or stops without notes.
fn play_chord(s: &mut Session, chord: Steps) {
    if chord.is_empty() {
        return stop(s);
    }
    s.arpeggio.steps = lap(&chord, s.arpeggio.settings);
    s.arpeggio.chord = chord;
    send(s);
}

/// Stops what plays; the keys held stay held.
pub(super) fn stop(s: &mut Session) {
    let a = &mut s.arpeggio;
    a.chord.clear();
    a.steps.clear();
    if let Some(container) = a.playing.take() {
        s.words.push((container, Sent::Arpeggio(Command::Stop)));
    }
}

/// `hold` keeps notes going, which Esc stops.
pub(super) fn holds(s: &Session) -> bool {
    s.arpeggio.settings.hold && s.arpeggio.playing.is_some()
}

/// Puts `pitches` at `velocity` among `notes`.
fn put(notes: &mut Steps, pitches: &[u8], velocity: u8) {
    notes.retain(|(p, _)| !pitches.contains(p));
    notes.extend(pitches.iter().map(|&p| (p, velocity)));
}

/// Pitches the keys started at `velocity`, or stopped for 0. With `hold`, a key pressed while
/// others are held joins their chord, and the first one after all were released begins another.
pub(super) fn heard(s: &mut Session, pitches: &[u8], velocity: u8) {
    if pitches.is_empty() {
        return;
    }
    let a = &mut s.arpeggio;
    let joins = !a.held.is_empty();
    let chord = if velocity > 0 {
        put(&mut a.held, pitches, velocity);
        if a.settings.hold {
            if !joins || a.playing.is_none() {
                a.count = a.count.wrapping_add(1);
            }
            let mut chord = if joins { a.chord.clone() } else { vec![] };
            put(&mut chord, pitches, velocity);
            chord
        } else {
            a.held.clone()
        }
    } else {
        a.held.retain(|(p, _)| !pitches.contains(p));
        if a.settings.hold {
            return;
        }
        a.held.clone()
    };
    play_chord(s, chord);
}

/// Takes what the pane set; what plays follows it from its next note.
fn change(s: &mut Session, to: Settings) {
    let from = std::mem::replace(&mut s.arpeggio.settings, to);
    let a = &s.arpeggio;
    if from.hold && !to.hold && a.chord != a.held {
        let held = a.held.clone();
        play_chord(s, held);
    } else if (from.pattern, from.octaves) != (to.pattern, to.octaves) {
        let chord = a.chord.clone();
        play_chord(s, chord);
    } else if (from.ms, from.hold) != (to.ms, to.hold) && a.playing.is_some() {
        send(s);
    }
}

/// The Simple view's button, lit while the pane is there.
pub(super) fn button(ui: &mut egui::Ui, s: &mut Session) {
    let button = egui::Button::new(t("pane_arpeggio")).selected(shown(s));
    if ui
        .add(button)
        .on_hover_ui(|ui| shortcut_hint(ui, t("pane_arpeggio"), "Ctrl+A"))
        .clicked()
    {
        toggle(s);
    }
}

/// The pane's contents.
pub(super) fn show(ui: &mut egui::Ui, s: &mut Session) {
    let mut to = s.arpeggio.settings;
    ui.add_enabled_ui(fits(s), |ui| {
        ui.horizontal_wrapped(|ui| {
            let hold = (ui.checkbox(&mut to.hold, t("arpeggio_hold")))
                .on_hover_ui(|ui| shortcut_hint(ui, t("help_arpeggio_stop"), "Esc"));
            s.arpeggio.hold_rect = Some(hold.rect);
            ui.separator();
            for pattern in Pattern::ALL {
                ui.selectable_value(&mut to.pattern, pattern, pattern.order().label());
            }
            ui.separator();
            ui.label(t("arpeggio_octaves"));
            for octaves in OCTAVES {
                ui.selectable_value(&mut to.octaves, octaves, octaves.to_string());
            }
            ui.separator();
            to.ms = panel::ms_bar(ui, to.ms, MS, MS_STEP, t("arpeggio_length")).0;
        });
    });
    change(s, to);
}
