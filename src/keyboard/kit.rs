//! Drum Kit containers: the pads play the kit's rows a page at a time, or its notes
//! chromatically. The rows and pages are the keyboard's; the kit's notes are the player's.
use super::{Session, play};
use crate::{
    chain_settings::{PluginState, Settings as Patch},
    drum_kit::Kit,
    i18n,
    recording::{Mode, Pad},
    resident_ipc::Open,
};

/// The lowest chromatic pad of a new kit container: the GM kick.
pub(super) const BASE: u8 = 36;
/// Rows from the top when the kit names none: crash, hi-hat, snare, kick.
const DEFAULT: [Option<u8>; 4] = [Some(49), Some(42), Some(38), Some(36)];
/// The pads of one page.
const PAGE: usize = 48;

/// The kit's rows from the bottom, the first pad first.
fn rows(kit: &Kit) -> Vec<Option<u8>> {
    let rows = kit.rows.clone().unwrap_or_else(|| DEFAULT.to_vec());
    rows.into_iter().rev().collect()
}

/// Gives the selected container's kit, its page and its chromatic base to the pads.
pub(super) fn sync(s: &mut Session) {
    let selected = s.selected;
    let Some(kit) = &s.sounds[selected].kit else {
        s.recorder.set_kit_rows(None);
        s.recorder.set_kit_chromatic(None);
        return;
    };
    let rows = rows(kit);
    let mut available = [false; 128];
    for note in kit.notes.iter().filter(|n| n.note < 128) {
        available[usize::from(note.note)] = true;
    }
    let sound = &mut s.sounds[selected];
    sound.kit_bank = sound.kit_bank.min(rows.len().saturating_sub(1) / PAGE);
    let (bank, base) = (sound.kit_bank, sound.kit_base);
    let r = &mut s.recorder;
    r.settings_mut().drums = true;
    if !Mode::KIT.contains(&r.settings().mode) {
        r.settings_mut().mode = Mode::Note;
    }
    r.set_kit_chromatic(Some((base, available)));
    r.set_kit_rows(Some(std::array::from_fn(|i| {
        rows.get(bank * PAGE + i).copied().flatten()
    })));
}

/// ↑ / ↓ on a kit: the next or previous page of rows, or an octave of chromatic pads.
pub(super) fn page(s: &mut Session, up: bool) {
    let selected = s.selected;
    let chromatic = s.settings().mode == Mode::Chromatic;
    let Some(kit) = &s.sounds[selected].kit else {
        return;
    };
    let last = rows(kit).len().saturating_sub(1) / PAGE;
    let sound = &mut s.sounds[selected];
    if chromatic {
        let base = &mut sound.kit_base;
        *base = if up {
            base.saturating_add(12).min(127)
        } else {
            base.saturating_sub(12)
        };
    } else {
        let bank = &mut sound.kit_bank;
        *bank = if up {
            (*bank + 1).min(last)
        } else {
            bank.saturating_sub(1)
        };
    }
    sync(s);
}

/// The kit's name of the note `pad` plays, or its number; `None` without a kit.
pub(super) fn caption(s: &Session, pad: Pad) -> Option<String> {
    let kit = s.sound().kit.as_ref()?;
    let Some(pitch) = s.recorder.pitches(pad).first().copied() else {
        return Some(String::new());
    };
    let name = (kit.notes.iter())
        .find(|n| n.note == pitch)
        .map_or("", |n| n.name.as_str());
    Some(if name.is_empty() {
        pitch.to_string()
    } else {
        name.to_owned()
    })
}

/// The kit browser for the selected kit container; each request is told apart from the last.
pub(super) fn browser(s: &mut Session) -> Option<Open> {
    let layer = s.sound().kit.as_ref()?.layer;
    s.kit_request += 1;
    Some(Open::Kit {
        track: s.selected,
        layer: Some(layer),
        song: 0,
        request: s.kit_request,
    })
}

/// The container a kit chosen in the kit browser for `target` goes to, its chain with
/// `instrument`, and the kit keeping the container's rows and the names its Loop plays.
pub(super) fn chosen(
    s: &Session,
    target: Open,
    instrument: PluginState,
    mut kit: Kit,
) -> Result<(usize, Patch, Kit), String> {
    let Open::Kit { track, layer, .. } = target else {
        return Err("Unexpected kit metadata".into());
    };
    kit.validate()?;
    if kit.layer != layer.unwrap_or(1) {
        return Err("Kit layer mismatch".into());
    }
    let sound = s
        .sounds
        .get(track)
        .ok_or_else(|| i18n::t("error_no_container"))?;
    let old = sound.kit.as_ref().ok_or("Kit was removed")?;
    kit.rows = old.rows.clone();
    kit.muted = old.muted.clone();
    kit.swing = old.swing.clone();
    for note in &mut kit.notes {
        note.velocity = old.velocity(note.note);
    }
    let played = |pitch: u8| {
        (sound.loop_events.iter()).any(|e| {
            e.status & 0xf0 == 0x90 && e.data.get(1).is_some_and(|&v| v > 0) && e.data[0] == pitch
        })
    };
    for note in &old.notes {
        if !kit.notes.iter().any(|n| n.note == note.note) && played(note.note) {
            kit.notes.push(note.clone());
        }
    }
    kit.notes.sort_by_key(|n| n.note);
    kit.validate()?;
    let mut patch = sound.patch.clone();
    patch.instrument = Some(instrument);
    patch.validate()?;
    Ok((track, patch, kit))
}

/// Keeps the kit `container` plays now; its pads follow it, released first.
pub(super) fn set(s: &mut Session, container: usize, kit: Kit) {
    if container == s.selected {
        play::leave(s);
    }
    s.sounds[container].kit = Some(kit);
    if container == s.selected {
        sync(s);
    }
}
