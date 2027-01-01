//! Session settings: one value per item, changed from the settings pane or by shortcut.
use super::{Session, dock::Pane, play::matches, sounds};
use crate::i18n::t;
use crate::recording::{self, Mode, Modulation, Range, Scale, Settings, Velocity};
use eframe::egui::{Key, Modifiers};

const BPM: std::ops::RangeInclusive<i32> = 20..=300;
pub(super) const MEASURES: std::ops::RangeInclusive<i32> = 1..=64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Sound,
    Range,
    Measures,
    Bpm,
    Mode,
    Tonic,
    Scale,
    NoteBase,
    ChordBase,
    AvoidTritones,
    Velocity,
    Modulation,
    Quantize,
    /// Opens or closes its pane.
    Oscilloscope,
    Lissajous,
    Spectrum,
    /// The settings' last row: back to the default layout.
    ResetPlaces,
}

/// In the order of the rows, each group together; the container, velocity and modulation are
/// chosen on the keyboard window.
pub(super) const ITEMS: [Item; 14] = [
    Item::Range,
    Item::Measures,
    Item::Bpm,
    Item::Quantize,
    Item::Mode,
    Item::Tonic,
    Item::Scale,
    Item::NoteBase,
    Item::ChordBase,
    Item::AvoidTritones,
    Item::Oscilloscope,
    Item::Lissajous,
    Item::Spectrum,
    Item::ResetPlaces,
];

/// What a row sets: the take, the pitches of the pads, or the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Take,
    Pitch,
    Window,
}

/// Ctrl+key steps forward and Ctrl+Shift+key back; plain keys are pads.
const SHORTCUTS: [(Item, Key); 12] = [
    (Item::Sound, Key::P),
    (Item::Range, Key::R),
    (Item::Measures, Key::D),
    (Item::Bpm, Key::B),
    (Item::Tonic, Key::K),
    (Item::Scale, Key::M),
    (Item::NoteBase, Key::N),
    (Item::ChordBase, Key::H),
    (Item::AvoidTritones, Key::G),
    (Item::Velocity, Key::V),
    (Item::Modulation, Key::W),
    (Item::Quantize, Key::Q),
];

impl Item {
    pub(super) fn label(self) -> &'static str {
        t(match self {
            Self::Sound => "keyboard_container",
            Self::Range => "settings_range",
            Self::Measures => "settings_measures",
            // A unit, the same in every language.
            Self::Bpm => return "BPM",
            Self::Mode => "settings_mode",
            Self::Tonic => "settings_tonic",
            Self::Scale => "settings_scale",
            Self::NoteBase => "settings_note_base",
            Self::ChordBase => "settings_chord_base",
            Self::AvoidTritones => "settings_avoid_tritones",
            Self::Velocity => "settings_velocity",
            Self::Modulation => "settings_modulation",
            Self::Quantize => "settings_quantize",
            Self::Oscilloscope => "settings_oscilloscope",
            Self::Lissajous => "settings_lissajous",
            Self::Spectrum => "settings_spectrum",
            Self::ResetPlaces => "settings_reset_places",
        })
    }
    /// The pane the row opens and closes.
    pub(super) fn pane(self) -> Option<Pane> {
        match self {
            Self::Oscilloscope => Some(Pane::Oscilloscope),
            Self::Lissajous => Some(Pane::Lissajous),
            Self::Spectrum => Some(Pane::Spectrum),
            _ => None,
        }
    }
    pub(super) fn group(self) -> Group {
        match self {
            Self::Sound | Self::Velocity | Self::Modulation => unreachable!("not a row"),
            Self::Range | Self::Measures | Self::Bpm | Self::Quantize => Group::Take,
            Self::Mode
            | Self::Tonic
            | Self::Scale
            | Self::NoteBase
            | Self::ChordBase
            | Self::AvoidTritones => Group::Pitch,
            Self::Oscilloscope | Self::Lissajous | Self::Spectrum | Self::ResetPlaces => {
                Group::Window
            }
        }
    }
    /// Two-valued items toggle; the others also step back with Shift.
    pub(super) fn keys(self) -> String {
        match self {
            Self::Mode => return "Tab / Shift+Tab".into(),
            Self::Oscilloscope | Self::Lissajous | Self::Spectrum | Self::ResetPlaces => {
                return "Enter".into();
            }
            _ => {}
        }
        let key = SHORTCUTS.iter().find(|(i, _)| *i == self).unwrap().1;
        let name = key.name();
        match self {
            // Ctrl+Shift+P opens the command palette.
            Self::Measures
            | Self::Bpm
            | Self::Tonic
            | Self::NoteBase
            | Self::ChordBase
            | Self::Velocity
            | Self::Modulation => {
                format!("Ctrl+{name} / Ctrl+Shift+{name}")
            }
            _ => format!("Ctrl+{name}"),
        }
    }
}

/// Microseconds per quarter note at `bpm`.
pub(super) fn tempo(bpm: i32) -> u32 {
    (60_000_000.0 / f64::from(bpm.clamp(*BPM.start(), *BPM.end()))).round() as u32
}
pub(super) fn bpm(tempo: u32) -> i32 {
    (60_000_000.0 / f64::from(tempo)).round() as i32
}

/// The name and keys of an item chosen on the keyboard window, for its tooltip.
pub(super) fn tip(item: Item) -> String {
    format!("{}  {}", item.label(), item.keys())
}

/// Only the base of the pads the mode plays has a row, and the loop length only in Loop.
pub(super) fn shown(s: &Session, item: Item) -> bool {
    let t = s.settings();
    let chords = t.mode.chord_notes().is_some();
    match item {
        Item::Measures => matches!(t.range, Range::Loop { .. }),
        Item::NoteBase => !chords,
        Item::ChordBase | Item::AvoidTritones => chords,
        _ => true,
    }
}

/// Rows that do not apply to the current choices or a drum container, or that a started take
/// fixes, are dimmed and skipped. The Simple view keeps the selected container.
pub(super) fn enabled(s: &Session, item: Item) -> bool {
    let t = s.settings();
    let pitched = t.mode != Mode::Letters && !t.drums;
    let fixed = s.armed();
    shown(s, item)
        && match item {
            Item::Sound => s.sounds.len() > 1 && !fixed && s.full(),
            // A take writes CC1 from one choice.
            Item::Range | Item::Measures | Item::Bpm => !fixed,
            // The Simple view sends no CC1, so it keeps the Full view's choice as it is.
            Item::Modulation => !fixed && s.full(),
            Item::Tonic | Item::Scale | Item::ChordBase | Item::AvoidTritones => pitched,
            Item::NoteBase => !t.drums,
            Item::Mode
            | Item::Velocity
            | Item::Quantize
            | Item::Oscilloscope
            | Item::Lissajous
            | Item::Spectrum
            | Item::ResetPlaces => true,
        }
}

pub(super) fn first(s: &Session) -> Item {
    ITEMS.into_iter().find(|&i| enabled(s, i)).unwrap()
}

pub(super) fn step_item(s: &Session, down: bool) -> Item {
    let index = ITEMS.iter().position(|&i| i == s.item).unwrap_or(0);
    let mut candidates: Vec<_> = if down {
        ITEMS[index + 1..].to_vec()
    } else {
        ITEMS[..index].iter().rev().copied().collect()
    };
    candidates.retain(|&i| enabled(s, i));
    candidates.first().copied().unwrap_or(s.item)
}

pub(super) fn value(s: &Session, item: Item) -> String {
    let t = s.settings();
    match item {
        Item::Sound | Item::Velocity | Item::Modulation => unreachable!("not a row"),
        Item::Range => range_name(t.range).into(),
        Item::Measures => s.measures.to_string(),
        Item::Bpm => bpm(t.tempo).to_string(),
        Item::Mode => mode_name(t.mode).into(),
        Item::Tonic => super::window::pitch_class(t.key().tonic).into(),
        Item::Scale => scale_name(t.key().scale).into(),
        Item::NoteBase => super::window::note_name(t.note_base),
        Item::ChordBase => super::window::note_name(t.chord_base),
        Item::Quantize => quantize_name(t.quantize).into(),
        Item::AvoidTritones => avoid_name(!t.tritones).into(),
        Item::Oscilloscope | Item::Lissajous | Item::Spectrum | Item::ResetPlaces => String::new(),
    }
}

fn range_name(range: Range) -> &'static str {
    t(match range {
        Range::Free => "settings_free",
        Range::Loop { .. } => "settings_loop",
    })
}

fn scale_name(scale: Scale) -> &'static str {
    t(match scale {
        Scale::MajorPentatonic => "settings_major_pentatonic",
        Scale::MinorPentatonic => "settings_minor_pentatonic",
    })
}

fn quantize_name(quantize: bool) -> &'static str {
    if quantize { "1/16" } else { t("settings_off") }
}

fn avoid_name(avoid: bool) -> &'static str {
    t(if avoid { "settings_on" } else { "settings_off" })
}

fn mode_name(mode: Mode) -> &'static str {
    t(match mode {
        Mode::Note => "settings_mode_note",
        Mode::Chromatic => "settings_mode_chromatic",
        Mode::Triad => "settings_mode_triad",
        Mode::Seventh => "settings_mode_seventh",
        Mode::TriadInversions => "settings_mode_triad_inversions",
        Mode::SeventhInversions => "settings_mode_seventh_inversions",
        // Note names.
        Mode::Letters => return "c d e f g a b",
    })
}

/// Both values of a two-valued item, and the index of the chosen one.
pub(super) fn choices(s: &Session, item: Item) -> Option<([&'static str; 2], usize)> {
    let t = s.settings();
    match item {
        Item::Range => Some((
            [
                Range::Free,
                Range::Loop {
                    measures: s.measures,
                },
            ]
            .map(range_name),
            usize::from(t.range != Range::Free),
        )),
        Item::Scale => Some((
            [Scale::MajorPentatonic, Scale::MinorPentatonic].map(scale_name),
            usize::from(t.key().scale == Scale::MinorPentatonic),
        )),
        Item::Quantize => Some(([false, true].map(quantize_name), usize::from(t.quantize))),
        Item::AvoidTritones => Some(([false, true].map(avoid_name), usize::from(!t.tritones))),
        Item::Mode if s.sound().kit.is_some() => Some((
            Mode::KIT.map(mode_name),
            usize::from(t.mode == Mode::KIT[1]),
        )),
        Item::Mode if t.drums => Some((
            Mode::DRUMS.map(mode_name),
            usize::from(t.mode == Mode::DRUMS[1]),
        )),
        _ => None,
    }
}

/// The choice `step` places from `current` in `all`, wrapping around.
fn cycle<T: Copy + PartialEq>(all: &[T], current: T, step: i32) -> T {
    let i = all.iter().position(|&v| v == current).unwrap_or(0) as i32;
    all[(i + step).rem_euclid(all.len() as i32) as usize]
}

/// The nearest pitch from `base` by `step` octaves (`big`) or scale notes.
fn neighbor(base: u8, tonic: u8, steps: &[u8], step: i32, big: bool) -> u8 {
    if big {
        return u8::try_from(i32::from(base) + 12 * step)
            .ok()
            .filter(|&p| p < 128)
            .unwrap_or(base);
    }
    let mut p = i32::from(base);
    loop {
        p += step;
        if !(0..128).contains(&p) {
            return base;
        }
        if steps.contains(&((p - i32::from(tonic)).rem_euclid(12) as u8)) {
            return p as u8;
        }
    }
}

/// Changes an enabled item; another container plays with its own pads.
pub(super) fn change(s: &mut Session, item: Item, step: i32, big: bool) {
    if !enabled(s, item) {
        return;
    }
    match item {
        Item::Sound => {
            let n = s.sounds.len() as i32;
            sounds::select(s, (s.selected as i32 + step).rem_euclid(n) as usize);
        }
        Item::Measures => {
            s.measures = (i32::from(s.measures) + step * if big { 4 } else { 1 })
                .clamp(*MEASURES.start(), *MEASURES.end()) as u16;
            let measures = s.measures;
            s.settings_mut().range = Range::Loop { measures };
        }
        Item::Range => {
            let measures = s.measures;
            let t = s.settings_mut();
            t.range = match t.range {
                Range::Free => Range::Loop { measures },
                Range::Loop { .. } => Range::Free,
            }
        }
        Item::Modulation => modulate(s, cycle(&Modulation::ALL, s.settings().modulation, step)),
        Item::Mode if s.sound().kit.is_some() => {
            s.settings_mut().mode = cycle(&Mode::KIT, s.settings().mode, step);
            super::kit::sync(s);
        }
        Item::Oscilloscope | Item::Lissajous | Item::Spectrum => {
            super::dock::toggle(s, item.pane().unwrap(), false)
        }
        Item::ResetPlaces => super::dock::reset(s),
        _ => edit(s.settings_mut(), item, step, big),
    }
    if !enabled(s, s.item) {
        s.item = first(s);
    }
}

fn edit(t: &mut Settings, item: Item, step: i32, big: bool) {
    let key = t.key();
    match item {
        Item::Quantize => t.quantize = !t.quantize,
        Item::AvoidTritones => {
            t.tritones = !t.tritones;
            // The base stays the root of the `z` chord.
            let roots = t.chord_roots();
            if !roots.contains(&((t.chord_base + 12 - key.tonic) % 12)) {
                t.chord_base = neighbor(t.chord_base, key.tonic, &roots, -1, false);
            }
        }
        Item::Velocity => t.velocity = cycle(&Velocity::ALL, t.velocity, step),
        Item::Bpm => t.tempo = tempo(bpm(t.tempo) + step * if big { 10 } else { 1 }),
        Item::Mode => {
            let all: &[Mode] = if t.drums { &Mode::DRUMS } else { &Mode::ALL };
            t.mode = cycle(all, t.mode, step);
        }
        Item::Tonic => t.set_key(recording::Key {
            tonic: (i32::from(key.tonic) + step).rem_euclid(12) as u8,
            ..key
        }),
        Item::Scale => t.set_key(recording::Key {
            scale: match key.scale {
                Scale::MajorPentatonic => Scale::MinorPentatonic,
                Scale::MinorPentatonic => Scale::MajorPentatonic,
            },
            ..key
        }),
        Item::NoteBase => {
            // Letters only use the octave of the base.
            let big = big || t.mode == Mode::Letters;
            t.note_base = neighbor(t.note_base, key.tonic, key.scale.steps(), step, big)
        }
        Item::ChordBase => {
            t.chord_base = neighbor(t.chord_base, key.tonic, &t.chord_roots(), step, big)
        }
        _ => unreachable!("changed by `change`"),
    }
}

/// Plays another modulation unless a started take fixes it.
pub(super) fn modulate(s: &mut Session, modulation: Modulation) {
    if enabled(s, Item::Modulation) {
        s.settings_mut().modulation = modulation;
    }
}

/// Applies the item shortcut of a pressed key; `false` when the key is not one.
pub(super) fn shortcut(s: &mut Session, key: Key, modifiers: Modifiers) -> bool {
    if key == Key::Tab {
        let step = if matches(modifiers, Modifiers::NONE) {
            1
        } else if matches(modifiers, Modifiers::SHIFT) {
            -1
        } else {
            return false;
        };
        change(s, Item::Mode, step, false);
        return true;
    }
    let step = if matches(modifiers, Modifiers::CTRL) {
        1
    } else if matches(modifiers, Modifiers::CTRL | Modifiers::SHIFT) {
        -1
    } else {
        return false;
    };
    let Some(&(item, _)) = SHORTCUTS.iter().find(|(_, k)| *k == key) else {
        return false;
    };
    change(s, item, step, false);
    true
}
