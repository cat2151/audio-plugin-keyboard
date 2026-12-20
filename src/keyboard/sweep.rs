//! CC1 sweeps only while the keys are recorded, so an idle keyboard holds its modulation.
use super::Session;
use crate::recording::Modulation;
use std::time::{Duration, Instant};

impl Session {
    /// Where the CC1 written for the keys starts its sweep; until the sweep starts, after
    /// every key so far.
    pub(super) fn sweep_start(&self) -> Duration {
        self.sweep.unwrap_or_else(|| self.clock.elapsed())
    }

    /// The modulation the keys play: the Simple view sends no CC1, whatever the Full view chose.
    pub(super) fn played_modulation(&self) -> Modulation {
        if self.full() {
            self.settings().modulation
        } else {
            Modulation::Off
        }
    }

    /// The CC1 sent at `at`; the sweep waits at its start until the keys are recorded.
    pub(super) fn cc1(&self, at: Duration) -> Option<u8> {
        let since = self.sweep.map_or(Duration::ZERO, |z| at.saturating_sub(z));
        self.played_modulation().value(since)
    }

    /// The container that plays the CC1, when its sweep started, and the modulation it plays.
    pub fn modulation(&self) -> (usize, Option<Instant>, Modulation) {
        let sweep = self.sweep.map(|z| self.clock + z);
        (self.selected, sweep, self.played_modulation())
    }
}

/// The keys are recorded: a take is armed, a phrase loop captures, or a phrase goes on.
fn recording(s: &Session, at: Duration) -> bool {
    s.armed() || super::phrase::capturing(s) || super::capture::playing(s, at)
}

/// The CC1 sweep runs from `at` while the keys are recorded and waits at its start otherwise.
pub(super) fn follow(s: &mut Session, at: Duration) {
    s.sweep = recording(s, at).then(|| s.sweep.unwrap_or(at));
}
