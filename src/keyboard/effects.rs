//! The changes asked for on a container's effects. The caller plays each one first and keeps
//! it once it sounds, as with the patches the browsers choose.
use super::{
    Session,
    dock::{self, Pane},
};
use crate::chain_settings::Settings as Patch;

mod keys;
mod row;
pub(super) use keys::{Keys, focused, patched, press, take, unfocused};
pub(super) use row::{PANE, Row, show};

/// The palette candidates that open and close the pane; they have no keys and run by their id.
pub(super) const OPEN: &str = "open-chain";
pub(super) const CLOSE: &str = "close-chain";

/// Runs the palette candidate `id` when it is one of the pane's; `false` otherwise.
pub(super) fn run(s: &mut Session, id: &str) -> bool {
    match id {
        OPEN => dock::open(s, Pane::Chain, false),
        CLOSE => dock::close(s, Pane::Chain),
        _ => return false,
    }
    true
}

/// A change of one container's effects, each effect by its place in the chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectEdit {
    Remove(usize),
    /// Passes the sound by the effect, or through it again.
    Bypass(usize),
    /// Takes the effect out and puts it back as number `to`.
    Move {
        from: usize,
        to: usize,
    },
}

impl Session {
    /// Asks for `edit` on the selected container. It names the container now: one chosen
    /// before the caller takes the request must not lose its effect instead.
    pub fn edit_effects(&mut self, edit: EffectEdit) {
        self.effect_edit = Some((self.selected, edit));
    }

    /// The container and the change of its effects asked for since the last call.
    pub fn take_effect_edit(&mut self) -> Option<(usize, EffectEdit)> {
        self.effect_edit.take()
    }

    /// The chain of `container` after `edit`; `None` when that changes nothing, as for an
    /// effect that is not there. `set_patch` or `set_bypass` keeps it once the chain plays it.
    pub fn edited(&self, container: usize, edit: EffectEdit) -> Option<Patch> {
        let sound = self.sounds.get(container)?;
        let count = sound.patch.effects.len();
        let fits = match edit {
            EffectEdit::Remove(at) | EffectEdit::Bypass(at) => at < count,
            EffectEdit::Move { from, to } => from != to && from < count && to < count,
        };
        if sound.drums || !fits {
            return None;
        }
        let mut patch = sound.patch.clone();
        match edit {
            EffectEdit::Remove(at) => {
                patch.effects.remove(at);
            }
            EffectEdit::Bypass(at) => patch.effects[at].bypass ^= true,
            EffectEdit::Move { from, to } => {
                let effect = patch.effects.remove(from);
                patch.effects.insert(to, effect);
            }
        }
        Some(patch)
    }

    /// Keeps `patch`, which differs from the container's own in its bypasses alone: the
    /// instrument plays on, so its Macros sweep on too.
    pub fn set_bypass(&mut self, container: usize, patch: Patch) {
        self.sounds[container].patch = patch;
    }
}
