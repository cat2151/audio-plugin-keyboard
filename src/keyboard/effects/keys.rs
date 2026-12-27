//! The keys of the row of effects: from Ctrl+X until Esc or Enter they change the effects, as in
//! cat-smf-editor's effect window, and no pad gets one.
use super::EffectEdit;
use crate::{
    i18n::t,
    keyboard::{
        Browse, DRUM_PATCHES, Session, browse,
        dock::{self, Pane},
        play::{self, matches},
    },
};
use eframe::egui::{Key, Modifiers};

/// Who has the keys, the row of effects or the pads.
#[derive(Default)]
pub(in crate::keyboard) struct Keys {
    /// While the row has them.
    held: Option<Held>,
    /// The player shows a browser, which takes the OS focus without ending the row's turn.
    browser: bool,
}

struct Held {
    /// The effect the keys change; meaningless while there is none, when `+` stands for it.
    effect: usize,
    /// The row's pane has had the focus since. Asked for from another window, it gets it
    /// some frames later.
    arrived: bool,
}

impl Keys {
    /// The row has the keys.
    pub(in crate::keyboard) fn held(&self) -> bool {
        self.held.is_some()
    }

    /// The effect of `count` the keys change, 0 without effects; `None` while the pads have the
    /// keys.
    pub(in crate::keyboard) fn chosen(&self, count: usize) -> Option<usize> {
        let held = self.held.as_ref()?;
        Some(held.effect.min(count.saturating_sub(1)))
    }

    /// Gives the keys back to the pads.
    pub(in crate::keyboard) fn leave(&mut self) {
        self.held = None;
    }
}

/// Chooses effect `at` and scrolls to it, while the row has the keys.
pub(super) fn choose(s: &mut Session, at: usize) {
    if let Some(held) = &mut s.effect_keys.held {
        held.effect = at;
        s.effect_row.reveal(at);
    }
}

fn count(s: &Session) -> usize {
    s.sound().patch.effects.len()
}

/// Ctrl+X: the keys go to the row, on the last effect, and the pads they held are released. The
/// row's pane opens and unfolds.
pub(in crate::keyboard) fn take(s: &mut Session) {
    if s.sound().drums {
        s.fail(t(DRUM_PATCHES).into());
        return;
    }
    let arrived = s.dock.focused_in(s.dock.keys()) == Some(Pane::Chain);
    dock::open(s, Pane::Chain, true);
    if s.effect_keys.held() {
        return;
    }
    play::release_keys(s, s.clock.elapsed());
    let effect = count(s).saturating_sub(1);
    s.effect_keys.held = Some(Held { effect, arrived });
    choose(s, effect);
}

/// Opens the player's browser for the effect in place `at`, one past the last to add.
fn open(s: &mut Session, at: usize) {
    if s.sound().patch.instrument.is_none() {
        s.fail(t("error_effect_needs_patch").into());
    } else {
        browse(s, Browse::Effect(at));
    }
}

/// A key pressed while the row has the keys; `false` when it is none of the row's.
pub(in crate::keyboard) fn press(
    s: &mut Session,
    key: Key,
    repeat: bool,
    modifiers: Modifiers,
) -> bool {
    let count = count(s);
    let Some(at) = s.effect_keys.chosen(count) else {
        return false;
    };
    let plain = matches(modifiers, Modifiers::NONE);
    let shift = matches(modifiers, Modifiers::SHIFT);
    let beside = match key {
        Key::J | Key::ArrowRight => Some(at + 1),
        Key::K | Key::ArrowLeft => at.checked_sub(1),
        _ => None,
    };
    match (key, beside) {
        (_, Some(to)) if plain && to < count => choose(s, to),
        (_, Some(to)) if shift && !repeat && to < count => {
            s.edit_effects(EffectEdit::Move { from: at, to });
        }
        _ if !plain || repeat => return false,
        (Key::A, _) => open(s, count),
        (Key::X, _) => open(s, at),
        (Key::B, _) if count > 0 => s.edit_effects(EffectEdit::Bypass(at)),
        (Key::Delete, _) if count > 0 => s.edit_effects(EffectEdit::Remove(at)),
        (Key::Enter | Key::Escape, _) => s.effect_keys.leave(),
        _ => return false,
    }
    s.handled = true;
    true
}

/// The keys of the focused window go to `pane`: another one than the row's ends its turn.
pub(in crate::keyboard) fn focused(s: &mut Session, pane: Option<Pane>) {
    let Some(held) = &mut s.effect_keys.held else {
        return;
    };
    if pane == Some(Pane::Chain) {
        held.arrived = true;
    } else if held.arrived {
        s.effect_keys.leave();
    }
}

/// The window with the keys lost the OS focus.
pub(in crate::keyboard) fn unfocused(s: &mut Session) {
    if !s.effect_keys.browser && s.effect_keys.held.as_ref().is_some_and(|h| h.arrived) {
        s.effect_keys.leave();
    }
}

/// `container` is about to get a chain of `count` effects: one added to the row is chosen.
pub(in crate::keyboard) fn patched(s: &mut Session, container: usize, count: usize) {
    if container == s.selected && count > self::count(s) {
        choose(s, count - 1);
    }
}

impl Session {
    /// The caller made `edit` in `container`: the keys stay on the effect they were on, or go to
    /// the one that took the place of a removed one.
    pub fn effects_edited(&mut self, container: usize, edit: EffectEdit) {
        if container != self.selected {
            return;
        }
        // The chain has its new length already, which the effect chosen may be past.
        let Some(at) = self.effect_keys.held.as_ref().map(|h| h.effect) else {
            return;
        };
        let at = match edit {
            EffectEdit::Bypass(_) => at,
            EffectEdit::Remove(gone) => at - usize::from(gone < at),
            EffectEdit::Move { from, to } if from == at => to,
            EffectEdit::Move { from, to } => {
                at - usize::from(from < at && at <= to) + usize::from(to <= at && at < from)
            }
        };
        choose(self, at.min(count(self).saturating_sub(1)));
    }

    /// The browser asked for is shown.
    pub(in crate::keyboard) fn browser_shown(&mut self) {
        self.effect_keys.browser = true;
    }

    /// The browser asked for went away, or could not be shown.
    pub fn browser_closed(&mut self) {
        self.effect_keys.browser = false;
    }
}
