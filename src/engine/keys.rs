//! The keyboard's MIDI for one lane: the repeating phrase, key words queued by the UI thread,
//! and CC1 and the Macro CCs on the keyboard's clock, all taken by the audio thread.
use super::arpeggio::{Arpeggio, Block, Ticks};
use super::phrase::{Command, Phrase};
use crate::{
    keyboard::macros::{self, MACROS, Target},
    recording::Modulation,
};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub type Queue = Arc<Mutex<Keys>>;

/// Per Macro 1-8, where its value goes and when its sweep started; `None` sends nothing.
pub type MacroSweeps = [Option<(Target, Instant)>; MACROS];

pub struct Keys {
    pub words: VecDeque<u32>,
    phrase: Phrase,
    /// A history entry played once, beside the Loop.
    audition: Phrase,
    pub arpeggio: Arpeggio,
    /// The notes are different drums.
    pub percussion: bool,
    /// When the CC1 sweep started; `None` holds it at its start.
    sweep: Option<Instant>,
    modulation: Modulation,
    /// The CC1 value last handed to the audio thread.
    cc1: Option<u8>,
    macros: MacroSweeps,
    /// Each Macro's value last handed to the audio thread.
    macro_levels: [Option<u8>; MACROS],
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            words: VecDeque::new(),
            phrase: Phrase::default(),
            audition: Phrase::default(),
            arpeggio: Arpeggio::default(),
            percussion: false,
            sweep: None,
            modulation: Modulation::Off,
            cc1: None,
            macros: [None; MACROS],
            macro_levels: [None; MACROS],
        }
    }
}

impl Keys {
    /// Plays `modulation` with its sweep started at `sweep`; another choice is sent at once.
    pub fn modulate(&mut self, sweep: Option<Instant>, modulation: Modulation) {
        if (self.sweep, self.modulation) != (sweep, modulation) {
            (self.sweep, self.modulation, self.cc1) = (sweep, modulation, None);
        }
    }

    /// Changes the repeating phrase; a stopped one releases what it left sounding.
    pub fn phrase(&mut self, command: Command) {
        change(&mut self.phrase, &mut self.words, command);
    }

    /// Changes the auditioned entry, which plays beside the repeating phrase.
    pub fn audition(&mut self, command: Command) {
        change(&mut self.audition, &mut self.words, command);
    }

    /// Sweeps the Macros of `sweeps`; a Macro that changed is sent at once, a stopped one is
    /// left at what the instrument has.
    pub fn macros(&mut self, sweeps: MacroSweeps) {
        for ((sweep, level), new) in self
            .macros
            .iter_mut()
            .zip(&mut self.macro_levels)
            .zip(sweeps)
        {
            if *sweep != new {
                (*sweep, *level) = (new, None);
            }
        }
    }

    /// Sends the CC1 and Macro values again, for an instrument that has not heard them.
    pub fn resend(&mut self) {
        self.cc1 = None;
        self.macro_levels = [None; MACROS];
    }

    /// The values at `now` of the Macros swept through the instrument's parameters, which go
    /// with every block; `changed` hears each Macro number whose value differs from the last.
    pub fn parameter_levels(
        &mut self,
        now: Instant,
        mut changed: impl FnMut(usize, u8),
    ) -> [Option<u8>; MACROS] {
        let mut levels = [None; MACROS];
        for (i, (sweep, sent)) in self.macros.iter().zip(&mut self.macro_levels).enumerate() {
            let Some((Target::Parameter(_), start)) = *sweep else {
                continue;
            };
            let level = macros::level(start, now, i + 1);
            if *sent != Some(level) {
                changed(i + 1, level);
                *sent = Some(level);
            }
            levels[i] = Some(level);
        }
        levels
    }

    /// Writes each swept Macro CC whose value changed by `now` into `out`; returns how many.
    fn changed_macros(&mut self, now: Instant, out: &mut [u32]) -> usize {
        let mut count = 0;
        for (i, (sweep, sent)) in self.macros.iter().zip(&mut self.macro_levels).enumerate() {
            let Some((Target::Cc(controller), start)) = *sweep else {
                continue;
            };
            let level = macros::level(start, now, i + 1);
            if *sent == Some(level) {
                continue;
            }
            let Some(slot) = out.get_mut(count) else {
                break;
            };
            *slot = cc(controller, level);
            *sent = Some(level);
            count += 1;
        }
        count
    }

    fn changed_cc1(&self, now: Instant) -> Option<u8> {
        let since = self
            .sweep
            .map_or(Duration::ZERO, |z| now.saturating_duration_since(z));
        let cc1 = self.modulation.value(since);
        cc1.filter(|_| self.cc1 != cc1)
    }

    /// Writes the words of `block`'s first frame into `out` and returns how many; `ticks` gets
    /// the arpeggio's, of which those after the first frame are not in `out`.
    pub fn block(&mut self, block: &Block, out: &mut [u32], ticks: &mut Ticks) -> usize {
        let released = self.arpeggio.block(block, ticks);
        let first = ticks.first();
        let room = out.len() - first.len();
        let mut count = 0;
        if let Some(word) = released {
            out[0] = word;
            count = 1;
        }
        count += self.take(block.now, &mut out[count..room]);
        out[count..count + first.len()].copy_from_slice(first);
        count + first.len()
    }

    /// Writes the phrase's words due by `now`, a changed CC1 value, the changed Macro values,
    /// then the queued words, into `out` in order; returns how many.
    pub fn take(&mut self, now: Instant, out: &mut [u32]) -> usize {
        // Half the block at most, so the keys always get through.
        let half = out.len() / 2;
        let mut count = self.phrase.due(now, &mut out[..half]);
        count += self.audition.due(now, &mut out[count..half]);
        if let Some(value) = self.changed_cc1(now).filter(|_| count < out.len()) {
            out[count] = cc1(value);
            self.cc1 = Some(value);
            count += 1;
        }
        count += self.changed_macros(now, &mut out[count..]);
        let queued = self.words.len().min(out.len() - count);
        for (word, queued) in out[count..].iter_mut().zip(self.words.drain(..queued)) {
            *word = queued;
        }
        count + queued
    }
}

fn change(phrase: &mut Phrase, words: &mut VecDeque<u32>, command: Command) {
    match command {
        Command::Play {
            start,
            length,
            notes,
        } => phrase.play(start, length, notes),
        Command::Replace { from, notes } => phrase.replace_from(from, notes),
        Command::Stop => {
            let left = phrase.stop();
            words.extend(left.into_iter().map(|p| word(p, 0)));
        }
    }
}

/// Note On of `velocity`, or Note Off for 0 (group 0, channel 0).
pub fn word(pitch: u8, velocity: u8) -> u32 {
    (if velocity > 0 {
        0x2090_0000
    } else {
        0x2080_0000
    }) | (u32::from(pitch) << 8)
        | u32::from(velocity & 0x7f)
}

/// Control Change `controller` of `value` (group 0, channel 0).
pub fn cc(controller: u8, value: u8) -> u32 {
    0x20B0_0000 | (u32::from(controller & 0x7f) << 8) | u32::from(value & 0x7f)
}

/// Control Change 1 (modulation) of `value` (group 0, channel 0).
pub fn cc1(value: u8) -> u32 {
    cc(1, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_note_on_note_off_and_cc1_on_channel_0() {
        assert_eq!(word(60, 100), 0x2090_3c64);
        assert_eq!(word(60, 0), 0x2080_3c00);
        assert_eq!(cc1(127), 0x20B0_017F);
    }

    #[test]
    fn take_keeps_order_and_leaves_what_does_not_fit() {
        let mut keys = Keys::default();
        keys.words.extend([1, 2, 3]);
        let now = Instant::now();
        let mut out = [0; 2];
        assert_eq!(keys.take(now, &mut out), 2);
        assert_eq!(out, [1, 2]);
        assert_eq!(keys.take(now, &mut out), 1);
        assert_eq!(out[0], 3);
        assert_eq!(keys.take(now, &mut out), 0);
    }

    #[test]
    fn cc1_follows_the_choice_from_the_sweep_start() {
        let mut keys = Keys::default();
        let clock = Instant::now();
        let at = |ms| clock + Duration::from_millis(ms);
        let mut out = [0u32; 4];
        // Off sends nothing.
        assert_eq!(keys.take(at(0), &mut out), 0);
        // Until the sweep starts it holds its first value.
        keys.modulate(None, Modulation::Sweep);
        assert_eq!(keys.take(at(1000), &mut out), 1);
        assert_eq!(out[0], cc1(0));
        assert_eq!(keys.take(at(3000), &mut out), 0);
        keys.modulate(Some(clock), Modulation::Sweep);
        assert_eq!(keys.take(at(1000), &mut out), 1);
        assert_eq!(out[0], cc1(63));
        assert_eq!(keys.take(at(1005), &mut out), 0, "same value is not resent");
        keys.words.push_back(word(60, 80));
        assert_eq!(keys.take(at(2000), &mut out), 2);
        assert_eq!(out[..2], [cc1(127), word(60, 80)]);
        // Another choice is sent at once, even at the same value.
        keys.modulate(Some(clock), Modulation::Fixed(127));
        assert_eq!(keys.take(at(2000), &mut out), 1);
        assert_eq!(keys.take(at(3000), &mut out), 0);
    }

    #[test]
    fn macro_cc_is_sent_only_when_its_level_changes() {
        let mut keys = Keys::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut out = [0u32; 4];
        let mut sweeps = [None; MACROS];
        // Macro 1 sweeps 0-127 in 2.9 s, a step per ~22.8 ms; Macro 3 stays stopped.
        sweeps[0] = Some((Target::Cc(41), start));
        keys.macros(sweeps);
        assert_eq!(keys.take(at(0), &mut out), 1);
        assert_eq!(out[0], cc(41, 0));
        assert_eq!(keys.take(at(10), &mut out), 0, "same value is not resent");
        assert_eq!(keys.take(at(1450), &mut out), 1);
        assert_eq!(out[0], cc(41, 63));
        // Down again after the top.
        assert_eq!(keys.take(at(2900 + 1450), &mut out), 1);
        assert_eq!(out[0], cc(41, 64));
        // The same sweeps again change nothing; a resend sends the value again.
        keys.macros(sweeps);
        assert_eq!(keys.take(at(2900 + 1450), &mut out), 0);
        keys.resend();
        assert_eq!(keys.take(at(2900 + 1450), &mut out), 1);
        // A stopped Macro sends nothing more.
        keys.macros([None; MACROS]);
        assert_eq!(keys.take(at(5000), &mut out), 0);
    }

    #[test]
    fn parameter_macros_give_levels_every_time_and_no_words() {
        use crate::instrument_macros::Instrument;
        let mut keys = Keys::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut sweeps = [None; MACROS];
        sweeps[1] = Some((Target::Parameter(Instrument::Vaporizer2), start));
        sweeps[2] = Some((Target::Cc(43), start));
        keys.macros(sweeps);
        let mut changed = vec![];
        let levels = keys.parameter_levels(at(1850), |n, level| changed.push((n, level)));
        // Macro 2 sweeps 0-127 in 3.7 s.
        assert_eq!(levels, [None, Some(63), None, None, None, None, None, None]);
        assert_eq!(changed, [(2, 63)]);
        changed.clear();
        let again = keys.parameter_levels(at(1850), |n, level| changed.push((n, level)));
        assert_eq!(again, levels, "the same value goes with the next block too");
        assert!(changed.is_empty());
        let mut out = [0u32; 4];
        assert_eq!(keys.take(at(1850), &mut out), 1);
        assert_eq!(
            out[0] & 0xffff_ff00,
            cc(43, 0),
            "only the CC Macro is a word"
        );
    }

    #[test]
    fn the_phrase_goes_ahead_of_the_keys_and_a_stop_releases_it() {
        let mut keys = Keys::default();
        let start = Instant::now();
        let ms = Duration::from_millis;
        keys.phrase(Command::Play {
            start,
            length: ms(1000),
            notes: vec![(Duration::ZERO, 64, 90)],
        });
        keys.words.push_back(word(60, 80));
        let mut out = [0u32; 4];
        assert_eq!(keys.take(start + ms(10), &mut out), 2);
        assert_eq!(out[..2], [word(64, 90), word(60, 80)]);
        keys.phrase(Command::Stop);
        assert_eq!(keys.take(start + ms(1500), &mut out), 1);
        assert_eq!(out[0], word(64, 0), "nothing repeats after the stop");
    }

    #[test]
    fn an_audition_plays_beside_the_loop_and_its_stop_leaves_the_loop() {
        let mut keys = Keys::default();
        let start = Instant::now();
        let ms = Duration::from_millis;
        keys.phrase(Command::Play {
            start,
            length: ms(1000),
            notes: vec![(Duration::ZERO, 64, 90), (ms(500), 64, 0)],
        });
        keys.audition(Command::Play {
            start,
            length: ms(1000),
            notes: vec![(ms(5), 67, 70)],
        });
        let mut out = [0u32; 4];
        assert_eq!(keys.take(start + ms(10), &mut out), 2);
        assert_eq!(out[..2], [word(64, 90), word(67, 70)]);
        keys.audition(Command::Stop);
        assert_eq!(keys.take(start + ms(20), &mut out), 1);
        assert_eq!(out[0], word(67, 0));
        assert_eq!(keys.take(start + ms(1010), &mut out), 2);
        assert_eq!(out[..2], [word(64, 0), word(64, 90)], "the Loop goes on");
    }
}
