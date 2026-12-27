//! The Simple view's repeat: the last phrase played, as it was played, repeats until a key starts
//! the next, which repeats in its place once silence ends it. No tempo, measure or recording.
use super::{Sent, Session, arpeggio, capture};
use crate::{
    engine::phrase::{Command, Notes},
    recording::capture::Phrase,
};
use std::time::{Duration, Instant};

/// The rest in milliseconds after the last key is released, before the phrase starts again.
pub(super) const REST: u16 = 500;
/// The longest rest the bar reaches.
pub(super) const REST_MAX: u16 = 2000;

/// The phrase's notes as offsets from its first key, and the length of one repeat.
fn lap(phrase: &Phrase, rest: u16) -> (Notes, Duration) {
    let ms = Duration::from_millis;
    let notes = (phrase.notes.iter())
        .flat_map(|n| {
            [
                (ms(n.start), n.pitch, n.velocity),
                (ms(n.start + n.length), n.pitch, 0),
            ]
        })
        .collect();
    (notes, ms(phrase.end() + u64::from(rest)))
}

/// Starts repeating the last phrase on its container, in place of what repeats.
fn start(s: &mut Session) {
    stop(s);
    let Some(phrase) = &s.last_phrase else {
        return;
    };
    let Some(container) = phrase.container.map(|c| c as usize) else {
        return;
    };
    let (notes, length) = lap(phrase, s.rest);
    let start = Instant::now();
    s.words.push((
        container,
        Sent::Phrase(Command::Play {
            start,
            length,
            notes,
        }),
    ));
    s.repeating = Some(container);
}

/// Stops what repeats and releases what it left sounding; the switch stays as it is.
pub(super) fn stop(s: &mut Session) {
    if let Some(container) = s.repeating.take() {
        s.words.push((container, Sent::Phrase(Command::Stop)));
    }
}

/// A phrase ended; with the switch on it repeats from now, unless an arpeggio may go on over it.
pub(super) fn ended(s: &mut Session, phrase: Phrase) {
    s.last_phrase = Some(phrase);
    if s.repeat && !arpeggio::holding(s) {
        start(s);
    }
}

/// A key started: what repeats stops, so the next phrase is heard alone.
pub(super) fn heard(s: &mut Session, velocity: u8) {
    if velocity > 0 {
        stop(s);
    }
}

/// The checkbox: on repeats the last phrase, or the one being played once it ends; off stops.
/// While the arpeggio holds, nothing starts.
pub(super) fn toggle(s: &mut Session) {
    s.repeat = !s.repeat;
    if !s.repeat {
        stop(s);
    } else if !capture::pending(s) && !arpeggio::holding(s) {
        start(s);
    }
}

/// Sets the rest; what repeats starts again with it.
pub(super) fn set_rest(s: &mut Session, ms: u16) {
    s.rest = ms.min(REST_MAX);
    if s.repeating.is_some() {
        start(s);
    }
}

/// Turns the switch off and stops, for the Full view, which has no checkbox.
pub(super) fn off(s: &mut Session) {
    s.repeat = false;
    stop(s);
}
