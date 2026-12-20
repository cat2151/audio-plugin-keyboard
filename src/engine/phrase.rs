//! A captured phrase replayed lap after lap on the audio thread, ahead of the live keys.
//! The lane's lock guards it; the audio thread neither allocates nor frees here.
use super::keys::word;
use std::time::{Duration, Instant};

/// Offsets within a lap of each pitch and velocity (0 for Note Off).
pub type Notes = Vec<(Duration, u8, u8)>;

/// A change the UI thread makes to a lane's phrase.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Repeats the notes every `length` from `start`.
    Play {
        start: Instant,
        length: Duration,
        notes: Notes,
    },
    /// Repeats the notes instead, from the first lap beginning at or after `from`.
    Replace { from: Duration, notes: Notes },
    /// Stops repeating and releases what the phrase left sounding.
    Stop,
}

#[derive(Default)]
pub struct Phrase {
    laps: Option<Laps>,
    /// Notes a replacement took the place of, freed by the UI thread on its next change.
    spent: Option<Notes>,
}

struct Laps {
    /// Where lap 0 begins.
    start: Instant,
    length: Duration,
    /// Offsets within a lap, ordered; at one offset Note Off precedes Note On.
    notes: Notes,
    /// Takes the place of `notes` from the first lap beginning at or after its time past
    /// `start`.
    next: Option<(Duration, Notes)>,
    /// Lap time already emitted, measured from `start`.
    done: Duration,
    sounding: [bool; 128],
}

fn ordered(mut notes: Notes) -> Notes {
    notes.sort_by_key(|&(at, _, velocity)| (at, velocity > 0));
    notes
}

impl Phrase {
    /// Repeats `notes` every `length` from `start`; an Off at `length` ends its lap.
    pub fn play(&mut self, start: Instant, length: Duration, notes: Notes) {
        self.spent = None;
        self.laps = (!length.is_zero()).then_some(Laps {
            start,
            length,
            notes: ordered(notes),
            next: None,
            done: Duration::ZERO,
            sounding: [false; 128],
        });
    }

    /// From the first lap beginning at or after `from` past where lap 0 begins, repeats
    /// `notes` in place of the phrase; what it left sounding stops there.
    pub fn replace_from(&mut self, from: Duration, notes: Notes) {
        self.spent = None;
        if let Some(l) = self.laps.as_mut() {
            l.next = Some((from, ordered(notes)));
        }
    }

    pub fn playing(&self) -> bool {
        self.laps.is_some()
    }

    /// Stops repeating; returns the pitches the phrase left sounding.
    pub fn stop(&mut self) -> Vec<u8> {
        self.spent = None;
        self.laps.take().map_or(vec![], |l| {
            (0..128u8).filter(|&p| l.sounding[usize::from(p)]).collect()
        })
    }

    /// Writes the words due by `now` into `out`; returns how many.
    pub fn due(&mut self, now: Instant, out: &mut [u32]) -> usize {
        let Some(l) = self.laps.as_mut() else {
            return 0;
        };
        let until = now.saturating_duration_since(l.start);
        if until <= l.done {
            return 0;
        }
        let length = l.length.as_nanos();
        // An Off at `length` belongs to the previous lap, so that lap is read again.
        let mut lap = (l.done.as_nanos() / length).saturating_sub(1);
        let mut count = 0;
        while lap * length < until.as_nanos() {
            let begin = lap * length;
            if begin >= l.done.as_nanos()
                && l.next
                    .as_ref()
                    .is_some_and(|(from, _)| begin >= from.as_nanos())
            {
                let left = l.sounding.iter().filter(|&&s| s).count();
                if count + left > out.len() {
                    l.done = nanos(begin);
                    return count;
                }
                for pitch in 0..128u8 {
                    if l.sounding[usize::from(pitch)] {
                        out[count] = word(pitch, 0);
                        l.sounding[usize::from(pitch)] = false;
                        count += 1;
                    }
                }
                if let Some((_, next)) = l.next.take() {
                    // The UI thread clears `spent` whenever it sets `next`, so nothing is
                    // freed here.
                    self.spent = Some(std::mem::replace(&mut l.notes, next));
                }
            }
            for &(offset, pitch, velocity) in &l.notes {
                let at = lap * length + offset.as_nanos();
                if at < l.done.as_nanos() || at >= until.as_nanos() {
                    continue;
                }
                if count == out.len() {
                    l.done = nanos(at);
                    return count;
                }
                out[count] = word(pitch, velocity);
                l.sounding[usize::from(pitch)] = velocity > 0;
                count += 1;
            }
            lap += 1;
        }
        l.done = until;
        count
    }
}

fn nanos(n: u128) -> Duration {
    Duration::new((n / 1_000_000_000) as u64, (n % 1_000_000_000) as u32)
}

#[cfg(test)]
#[path = "phrase_tests.rs"]
mod tests;
