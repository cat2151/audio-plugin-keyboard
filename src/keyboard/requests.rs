//! What the selected container's instrument is asked to become: the browsers and random patches.
use super::{Session, kit};
use crate::{catalog::Choice, i18n, resident_ipc::Open};

/// The player's browsers the keyboard opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Browse {
    Patch,
    /// For the effect in this place, one past the last to add.
    Effect(usize),
}

/// The drum rows play the catalog's drum patches; nothing else is chosen for them.
pub(super) const DRUM_PATCHES: &str = "error_drum_patches";
/// A kit's instrument comes with the names of its notes.
pub(super) const KIT_PATCHES: &str = "error_kit_patches";

/// Asks for `browse` on the selected container.
pub(super) fn browse(s: &mut Session, browse: Browse) {
    if s.sound().drums {
        s.fail(i18n::t(DRUM_PATCHES).into());
    } else {
        s.browse = Some(browse);
    }
}

/// Asks for a random patch on the selected container.
pub(super) fn random(s: &mut Session) {
    if s.sound().drums {
        s.fail(i18n::t(DRUM_PATCHES).into());
    } else if s.sound().kit.is_some() {
        s.fail(i18n::t(KIT_PATCHES).into());
    } else {
        s.random = true;
    }
}

impl Session {
    /// The browser asked for since the last call, for the selected container; a kit
    /// container's patches are its kits.
    pub fn take_browse(&mut self) -> Option<Open> {
        let track = self.selected;
        let browse = self.browse.take()?;
        self.browser_shown();
        match browse {
            Browse::Patch => kit::browser(self).or(Some(Open::Patch { track })),
            Browse::Effect(at) => Some(Open::Effect {
                track,
                slot: Some(at),
            }),
        }
    }

    /// The container a random patch was asked for since the last call.
    pub fn take_random(&mut self) -> Option<usize> {
        std::mem::take(&mut self.random).then_some(self.selected)
    }

    /// The patches a random patch is chosen from: those that sound right for what the pads play.
    pub fn random_choice(&self) -> Choice {
        if self.settings().mode.chord_notes().is_some() {
            Choice::Chord
        } else {
            Choice::All
        }
    }
}
