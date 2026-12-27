//! The arpeggio's notes for the history, as the audio thread reports them: a change takes effect
//! at its next note, so the laps sent do not tell what sounded. Without `hold` they join the
//! phrase as keys do; with it no silence would end one, so each chord leaves its last lap.
use crate::{
    engine::arpeggio::Played,
    keyboard::{Session, capture},
    recording::capture::{Note, Phrase},
};
use std::{collections::VecDeque, time::Duration};

#[derive(Default)]
pub(in crate::keyboard) struct Reports {
    /// The container whose lane may report more notes.
    pub(in crate::keyboard) from: Option<usize>,
    /// The note whose end is not reported yet.
    sounding: Option<u8>,
    lap: Option<Lap>,
}

/// The latest notes of a chord `hold` keeps, a lap at most.
struct Lap {
    chord: u32,
    container: usize,
    /// Starts are milliseconds on the session's clock.
    notes: VecDeque<Note>,
}

impl Session {
    /// The container whose arpeggio plays, or was stopped without its last Note Off reported:
    /// the caller hands its reports to `arpeggio_played` every frame.
    pub fn arpeggiating(&self) -> Option<usize> {
        self.arpeggio.reports.from
    }

    /// Takes what the arpeggio of `arpeggiating` played since the last call.
    pub fn arpeggio_played(&mut self, played: Vec<Played>) {
        let Some(container) = self.arpeggiating() else {
            return;
        };
        for note in played {
            let at = millis(note.at.saturating_duration_since(self.clock));
            // One note sounds at a time, so a Note On whose Note Off was lost ends it too.
            release(self, container, at);
            if note.velocity > 0 {
                start(self, container, at, note);
            }
        }
        // Between two notes there is no silence, so this one is a stop.
        if self.arpeggio.reports.sounding.is_none() {
            end(self);
            if self.arpeggio.playing.is_none() {
                self.arpeggio.reports.from = None;
            }
        }
    }
}

fn millis(at: Duration) -> u64 {
    at.as_millis() as u64
}

fn release(s: &mut Session, container: usize, at: u64) {
    let reports = &mut s.arpeggio.reports;
    let Some(pitch) = reports.sounding.take() else {
        return;
    };
    match reports.lap.as_mut().and_then(|lap| lap.notes.back_mut()) {
        Some(note) => note.length = at.saturating_sub(note.start),
        None => capture::key(s, container, pitch, 0, at),
    }
}

fn start(s: &mut Session, container: usize, at: u64, played: Played) {
    let Played {
        pitch, velocity, ..
    } = played;
    let lap = s.arpeggio.reports.lap.as_ref();
    if lap.map(|lap| lap.chord) != played.chord {
        end(s);
    }
    s.arpeggio.reports.sounding = Some(pitch);
    let Some(chord) = played.chord else {
        return capture::key(s, container, pitch, velocity, at);
    };
    if s.arpeggio.reports.lap.is_none() {
        // What was played before goes to the history first.
        capture::flush(s, true);
    }
    let lap = s.arpeggio.reports.lap.get_or_insert_with(|| Lap {
        chord,
        container,
        notes: VecDeque::new(),
    });
    lap.notes.push_back(Note {
        start: at,
        length: 0,
        pitch,
        velocity,
    });
    while lap.notes.len() > played.steps {
        lap.notes.pop_front();
    }
}

/// Hands the lap to the history. It never starts the repeat by itself: the hands just stopped it.
fn end(s: &mut Session) {
    let Some(lap) = s.arpeggio.reports.lap.take() else {
        return;
    };
    let Some(start) = lap.notes.front().map(|note| note.start) else {
        return;
    };
    let notes = lap.notes.into_iter().map(|note| Note {
        start: note.start - start,
        ..note
    });
    let phrase = Phrase {
        start,
        container: Some(lap.container as u64),
        notes: notes.collect(),
    };
    capture::hand(s, &phrase);
    s.last_phrase = Some(phrase);
}

/// Ends at `at` what the arpeggio plays, at exit: its Note Off is never reported.
pub(in crate::keyboard) fn finish(s: &mut Session, at: Duration) {
    if let Some(container) = s.arpeggiating() {
        release(s, container, millis(at));
        end(s);
    }
}
