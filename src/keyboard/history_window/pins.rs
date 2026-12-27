//! Pins: the pinned rows head the list in their own order, kept in the pins file.
use super::{Session, refresh};
use crate::history;

fn save_pins(s: &mut Session) {
    let (Some(dir), Some(b)) = (&s.history_dir, &s.history) else {
        return;
    };
    if let Err(error) = history::write_pins(&history::pins_path(dir), &b.pins) {
        s.error = Some(crate::i18n::with_error("error_pins_unsaved", error));
    }
}

/// Pins the selected row after the others, or unpins it; it stays selected.
pub(super) fn pin(s: &mut Session) {
    let Some(b) = s.history.as_mut() else {
        return;
    };
    let Some(&i) = b.shown.get(b.selected) else {
        return;
    };
    let pin = b.rows[i].pin();
    match b.pins.iter().position(|p| *p == pin) {
        Some(at) => {
            b.pins.remove(at);
        }
        None => b.pins.push(pin),
    }
    refresh(b);
    b.reveal = true;
    save_pins(s);
}

/// Moves the selected pinned row above or below the pinned row listed next to it.
pub(super) fn move_pin(s: &mut Session, up: bool) {
    let Some(b) = s.history.as_mut() else {
        return;
    };
    let other = if up {
        b.selected.checked_sub(1)
    } else {
        Some(b.selected + 1)
    };
    let Some(other) = other.filter(|&o| o < b.pinned && b.selected < b.pinned) else {
        return;
    };
    let at = |k: usize| {
        let pin = b.rows[b.shown[k]].pin();
        b.pins.iter().position(|p| *p == pin)
    };
    let (Some(x), Some(y)) = (at(b.selected), at(other)) else {
        return;
    };
    b.pins.swap(x, y);
    refresh(b);
    b.reveal = true;
    save_pins(s);
}
