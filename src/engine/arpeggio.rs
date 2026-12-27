//! The arpeggiator's clock: the audio thread counts frames and plays one note per step, so the
//! notes keep their spacing whatever the callback's length and the UI thread's pace.
//! The lane's lock guards it; the audio thread neither allocates nor frees here.
use super::{Engine, keys::word};
use std::{
    collections::VecDeque,
    ops::Range,
    time::{Duration, Instant},
};

/// The pitch and velocity (1-127) of each note of one lap.
pub type Steps = Vec<(u8, u8)>;

/// A change the UI thread makes to a lane's arpeggio.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Repeats `steps`, a note every `ms`: at once when nothing plays, otherwise from the next
    /// note on, at the place in the lap already reached. No steps stop it. `chord` comes back
    /// with each note of the lap.
    Play {
        steps: Steps,
        ms: u16,
        chord: Option<u32>,
    },
    /// Stops and releases what sounds.
    Stop,
}

/// A note the audio thread played: when, as its frame tells, and velocity 0 for Note Off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Played {
    pub at: Instant,
    pub pitch: u8,
    pub velocity: u8,
    /// Of the `Play` a Note On came from; the UI thread cannot tell from the time, because a
    /// change waits for the next note.
    pub chord: Option<u32>,
    /// The notes in a lap of that `Play`; 0 for Note Off.
    pub steps: usize,
}

/// The block being rendered.
#[derive(Clone, Copy)]
pub struct Block {
    /// Frames the stream rendered before it.
    pub frame: u64,
    pub frames: usize,
    pub rate: u32,
    /// When the callback began.
    pub now: Instant,
}

/// Notes kept for the UI thread; the oldest go first when it does not collect them.
const REPORTS: usize = 1024;
/// Words of one block; notes that do not fit wait for the next.
const WORDS: usize = 64;
/// How far the wall clock may run ahead of the frames before the reported times catch up:
/// above a callback's jitter, below what a stream that stood still loses.
const LAG: Duration = Duration::from_millis(100);

/// The words of one block, each with its frame, in order.
pub struct Ticks {
    at: [usize; WORDS],
    words: [u32; WORDS],
    count: usize,
}

impl Default for Ticks {
    fn default() -> Self {
        Self {
            at: [0; WORDS],
            words: [0; WORDS],
            count: 0,
        }
    }
}

impl Ticks {
    pub fn clear(&mut self) {
        self.count = 0;
    }

    fn push(&mut self, at: usize, word: u32) {
        (self.at[self.count], self.words[self.count]) = (at, word);
        self.count += 1;
    }

    fn at(&self) -> &[usize] {
        &self.at[..self.count]
    }

    /// The words at the block's first frame, which go with the lane's other words.
    pub fn first(&self) -> &[u32] {
        &self.words[..self.at().partition_point(|&at| at == 0)]
    }

    /// The words after the block's first frame, with their frames.
    pub fn later(&self) -> impl Iterator<Item = (usize, u32)> + '_ {
        let from = self.first().len();
        (self.at()[from..].iter().copied()).zip(self.words[from..self.count].iter().copied())
    }

    /// The block of `frames` cut where the later words fall, each part with the words at its
    /// first frame; `first` goes with the first part. One part when there are none.
    pub fn cut<'a>(
        &'a self,
        first: &'a [u32],
        frames: usize,
    ) -> impl Iterator<Item = (Range<usize>, &'a [u32])> {
        let mut next = Some((0, first));
        let mut read = self.first().len();
        std::iter::from_fn(move || {
            let (start, words) = next.take()?;
            let Some(&end) = self.at().get(read) else {
                return Some((start..frames, words));
            };
            let from = read;
            read += self.at()[from..].partition_point(|&at| at == end);
            next = Some((end, &self.words[from..read]));
            Some((start..end, words))
        })
    }
}

struct Lap {
    steps: Steps,
    ms: u16,
    chord: Option<u32>,
    /// The step that plays next.
    position: usize,
    /// The frame the notes are counted from, once one has played; summing rounded lengths
    /// instead would drift.
    start: Option<u64>,
    /// Notes played since `start`.
    count: u64,
}

pub struct Arpeggio {
    lap: Option<Lap>,
    /// Takes the place of the lap's steps, length and chord at its next note.
    next: Option<(Steps, u16, Option<u32>)>,
    /// Steps a replacement took the place of, freed by the UI thread on its next change.
    spent: Option<Steps>,
    sounding: Option<u8>,
    /// A stop left `sounding` to release.
    releasing: bool,
    /// A frame and its time, which the reported times count from: the callbacks' own times
    /// jitter by more than the notes may.
    anchor: Option<(u64, Instant)>,
    /// The time last reported.
    last: Option<Instant>,
    played: VecDeque<Played>,
}

impl Default for Arpeggio {
    fn default() -> Self {
        Self {
            lap: None,
            next: None,
            spent: None,
            sounding: None,
            releasing: false,
            anchor: None,
            last: None,
            played: VecDeque::with_capacity(REPORTS),
        }
    }
}

/// How long `frames` last.
pub fn length(frames: u64, rate: u32) -> Duration {
    let nanos = u128::from(frames) * 1_000_000_000 / u128::from(rate.max(1));
    Duration::from_nanos(nanos as u64)
}

impl Arpeggio {
    /// UI thread: hands over `command`, freeing what the audio thread is done with.
    pub fn change(&mut self, command: Command) {
        self.spent = None;
        match command {
            Command::Play { steps, ms, chord } if !steps.is_empty() => {
                let ms = ms.max(1);
                if self.lap.is_some() {
                    self.next = Some((steps, ms, chord));
                } else {
                    self.lap = Some(Lap {
                        steps,
                        ms,
                        chord,
                        position: 0,
                        start: None,
                        count: 0,
                    });
                }
            }
            Command::Play { .. } | Command::Stop => {
                (self.lap, self.next) = (None, None);
                self.releasing = self.sounding.is_some();
            }
        }
    }

    /// Fills `ticks` with the notes due in `block`; returns the Note Off of a stopped arpeggio,
    /// which goes ahead of the block's other words so that it cannot cut a key they press.
    pub fn block(&mut self, block: &Block, ticks: &mut Ticks) -> Option<u32> {
        ticks.clear();
        if block.now > self.time(block, 0) + LAG {
            self.anchor = Some((block.frame, block.now));
        }
        let released = std::mem::take(&mut self.releasing)
            .then(|| self.sounding.take())
            .flatten();
        if let Some(pitch) = released {
            self.report(block, 0, pitch, 0);
        }
        // A note takes two words: the Note Off of the one before it, then its Note On.
        while ticks.count + 2 <= WORDS {
            let Some((at, (pitch, velocity))) = self.step(block) else {
                break;
            };
            if let Some(before) = self.sounding.replace(pitch) {
                ticks.push(at, word(before, 0));
                self.report(block, at, before, 0);
            }
            ticks.push(at, word(pitch, velocity));
            self.report(block, at, pitch, velocity);
        }
        released.map(|pitch| word(pitch, 0))
    }

    /// The next note due in `block` and its frame there: the first one for a note whose own
    /// block went by while the UI thread held the lock.
    fn step(&mut self, block: &Block) -> Option<(usize, (u8, u8))> {
        let lap = self.lap.as_mut()?;
        let start = match lap.start {
            Some(start) => start,
            None => {
                // Never before what was last reported: the frames may have run ahead.
                let time = self.last.map_or(block.now, |last| last.max(block.now));
                self.anchor = Some((block.frame, time));
                *lap.start.insert(block.frame)
            }
        };
        let due = start + (lap.count * u64::from(lap.ms) * u64::from(block.rate) + 500) / 1000;
        if due >= block.frame + block.frames as u64 {
            return None;
        }
        if let Some((steps, ms, chord)) = self.next.take() {
            // `change` clears `spent` whenever it sets `next`, so nothing is freed here.
            self.spent = Some(std::mem::replace(&mut lap.steps, steps));
            lap.chord = chord;
            if lap.ms != ms {
                (lap.ms, lap.start, lap.count) = (ms, Some(due), 0);
            }
        }
        if lap.position >= lap.steps.len() {
            lap.position = 0;
        }
        let note = lap.steps[lap.position];
        lap.position += 1;
        lap.count += 1;
        Some((due.saturating_sub(block.frame) as usize, note))
    }

    /// The time of frame `at` of `block`.
    fn time(&self, block: &Block, at: usize) -> Instant {
        let (frame, time) = self.anchor.unwrap_or((block.frame, block.now));
        time + length(block.frame + at as u64 - frame, block.rate)
    }

    fn report(&mut self, block: &Block, at: usize, pitch: u8, velocity: u8) {
        let at = self.time(block, at);
        self.last = Some(at);
        if self.played.len() == REPORTS {
            self.played.pop_front();
        }
        let lap = self.lap.as_ref().filter(|_| velocity > 0);
        self.played.push_back(Played {
            at,
            pitch,
            velocity,
            chord: lap.and_then(|lap| lap.chord),
            steps: lap.map_or(0, |lap| lap.steps.len()),
        });
    }

    /// UI thread: the notes played since the last call.
    pub fn played(&mut self) -> Vec<Played> {
        self.played.drain(..).collect()
    }
}

impl Engine {
    /// Changes the arpeggio `lane` plays; unknown lanes ignore it.
    pub fn arpeggio(&self, lane: usize, command: Command) {
        if let Some(slot) = self.slots.get(lane) {
            slot.queue.lock().unwrap().arpeggio.change(command);
        }
    }

    /// The arpeggio notes `lane` played since the last call, oldest first.
    pub fn arpeggio_played(&self, lane: usize) -> Vec<Played> {
        self.slots
            .get(lane)
            .map_or(vec![], |slot| slot.queue.lock().unwrap().arpeggio.played())
    }
}

#[cfg(test)]
#[path = "arpeggio_tests.rs"]
mod tests;
