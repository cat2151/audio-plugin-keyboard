//! Every key the virtual keyboard sounds, grouped into phrases.
use super::{IS_EMPTY, TIME_OVERFLOW, control, note, timing};
use crate::i18n;
use crate::smf::model::Event;

/// Milliseconds from the phrase start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub start: u64,
    pub length: u64,
    pub pitch: u8,
    pub velocity: u8,
}

/// Keys played on one container without a silence of the gap between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phrase {
    /// Milliseconds from the keyboard session start.
    pub start: u64,
    /// `None` for a key outside every container.
    pub container: Option<u64>,
    /// Ordered by start.
    pub notes: Vec<Note>,
}

impl Phrase {
    /// Milliseconds from the phrase start to the end of its last note.
    pub fn end(&self) -> u64 {
        self.notes
            .iter()
            .map(|n| n.start + n.length)
            .max()
            .unwrap_or(0)
    }
}

#[derive(Clone)]
struct Open {
    phrase: Phrase,
    /// Start and velocity of each sounding pitch.
    sounding: [Option<(u64, u8)>; 128],
    last: u64,
}

impl Open {
    fn stop(&mut self, pitch: u8, at: u64) {
        if let Some((start, velocity)) = self.sounding[usize::from(pitch)].take() {
            self.phrase.notes.push(Note {
                start: start - self.phrase.start,
                length: at - start,
                pitch,
                velocity,
            });
        }
    }
    fn silent(&self) -> bool {
        self.sounding.iter().all(Option::is_none)
    }
    /// Notes left sounding end at the phrase's last key.
    fn close(mut self) -> Phrase {
        for pitch in 0..128u8 {
            self.stop(pitch, self.last);
        }
        self.phrase.notes.sort_by_key(|n| (n.start, n.pitch));
        self.phrase
    }
}

/// The keys of one keyboard session. A phrase ends at a silence of the gap or another
/// container's key.
#[derive(Clone, Default)]
pub struct Keys {
    open: Option<Open>,
    closed: Vec<Phrase>,
}

impl Keys {
    /// `at` is session-relative milliseconds; a `velocity` of 0 releases the key. The arpeggio's
    /// notes come with the audio thread's times, which may be ahead of a key pressed after them:
    /// a key earlier than the previous one counts as played with it.
    pub fn key(&mut self, at: u64, pitch: u8, velocity: u8, container: Option<u64>, gap: u64) {
        let on = velocity > 0;
        let at = self.open.as_ref().map_or(at, |o| at.max(o.last));
        if let Some(o) = &self.open
            && (o.phrase.container != container || (o.silent() && on && at - o.last >= gap))
        {
            self.end();
        }
        if on && self.open.is_none() {
            self.open = Some(Open {
                phrase: Phrase {
                    start: at,
                    container,
                    notes: vec![],
                },
                sounding: [None; 128],
                last: at,
            });
        }
        // A Note Off before any Note On belongs to a phrase already left.
        let Some(o) = self.open.as_mut() else {
            return;
        };
        o.stop(pitch, at);
        if on {
            o.sounding[usize::from(pitch)] = Some((at, velocity));
        }
        o.last = at;
    }
    fn end(&mut self) {
        let phrase = self.open.take().unwrap().close();
        if !phrase.notes.is_empty() {
            self.closed.push(phrase);
        }
    }
    /// A phrase is open that `gap` milliseconds of silence up to `now` have not ended.
    pub fn playing(&self, now: u64, gap: u64) -> bool {
        self.open
            .as_ref()
            .is_some_and(|o| !o.silent() || now.saturating_sub(o.last) < gap)
    }
    /// Some phrase is not taken yet, open or ended.
    pub fn pending(&self) -> bool {
        self.open.is_some() || !self.closed.is_empty()
    }
    /// Phrases ended by another container's key, or by `gap` milliseconds of silence up to `now`.
    pub fn take(&mut self, now: u64, gap: u64) -> Vec<Phrase> {
        if self.open.is_some() && !self.playing(now, gap) {
            self.end();
        }
        std::mem::take(&mut self.closed)
    }
    /// Every phrase not taken yet, the open one included.
    pub fn finish(&mut self) -> Vec<Phrase> {
        if self.open.is_some() {
            self.end();
        }
        std::mem::take(&mut self.closed)
    }
}

/// CC1 `controls` and note events of `phrase` at ticks from its start at `tempo` microseconds
/// per quarter, and the tick after its last note.
pub fn events(
    division: u16,
    tempo: u32,
    phrase: &Phrase,
    controls: &[(u64, u8)],
) -> Result<(Vec<Event>, u64), String> {
    timing(division, tempo)?;
    if phrase.notes.is_empty() {
        return Err(i18n::t(IS_EMPTY).into());
    }
    let per_quarter = u128::from(tempo);
    let division = u128::from(division);
    let tick = |ms: u64| {
        u64::try_from((u128::from(ms) * 1000 * division + per_quarter / 2) / per_quarter)
            .map_err(|_| i18n::t(TIME_OVERFLOW).to_owned())
    };
    let mut released = [0u64; 128];
    let mut events = vec![];
    let mut end = 0;
    for n in &phrase.notes {
        let p = usize::from(n.pitch);
        // Rounding may pull a repeated key into the note before it.
        let on = tick(n.start)?.max(released[p]);
        let off = tick(n.start + n.length)?.max(on + 1);
        released[p] = off;
        end = end.max(off);
        events.push(note(on, n.pitch, n.velocity.max(1)));
        events.push(note(off, n.pitch, 0));
    }
    for &(at, value) in controls {
        let at = tick(at)?;
        if at < end {
            control(&mut events, at, value);
        }
    }
    // CC1 leads its tick; a Note Off and the next Note On of its pitch on one tick keep that order.
    events.sort_by_key(|e| (e.tick, e.status != 0xb0, e.status == 0x90));
    Ok((events, end))
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
