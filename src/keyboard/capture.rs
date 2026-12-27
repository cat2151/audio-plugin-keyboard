//! What the keyboard played, for the history: every key goes into a phrase, recording or
//! not, and a stopped recording commits one take per lap.
use super::{DIVISION, Session};
use crate::{
    history::{Entry, Kind},
    i18n,
    recording::capture::{self, Phrase},
};
use std::time::Duration;

/// Silence that separates two phrases.
const GAP: u64 = 2_000;

/// Notes that started at `velocity`, or stopped for 0, by the keys.
pub(super) fn record(s: &mut Session, pitches: &[u8], velocity: u8, at: Duration) {
    let at = at.as_millis() as u64;
    for &pitch in pitches {
        key(s, s.selected, pitch, velocity, at);
    }
}

/// A note of `container` that started at `velocity`, or stopped for 0, at `at` milliseconds.
pub(super) fn key(s: &mut Session, container: usize, pitch: u8, velocity: u8, at: u64) {
    let container = Some(container as u64);
    s.phrases.key(at, pitch, velocity, container, GAP);
}

/// A phrase goes on that silence has not ended yet.
pub(super) fn playing(s: &Session, at: Duration) -> bool {
    s.phrases.playing(at.as_millis() as u64, GAP)
}

/// Keys are played that the history does not hold yet.
pub(super) fn pending(s: &Session) -> bool {
    s.phrases.pending()
}

/// Hands the ended phrases, or with `all` every phrase, to the history.
pub(super) fn flush(s: &mut Session, all: bool) {
    let phrases = if all {
        s.phrases.finish()
    } else {
        let now = s.clock.elapsed().as_millis() as u64;
        s.phrases.take(now, GAP)
    };
    for phrase in phrases {
        hand(s, &phrase);
        super::repeat::ended(s, phrase);
    }
}

/// Hands `phrase` to the history.
pub(super) fn hand(s: &mut Session, phrase: &Phrase) {
    match entry(s, phrase) {
        Ok(entry) => s.entries.push(entry),
        Err(error) => s.error = Some(error),
    }
}

/// `phrase` with the CC1 the keyboard played over it, on the container it was played on.
fn entry(s: &Session, phrase: &Phrase) -> Result<Entry, String> {
    let tempo = s.settings().tempo;
    let from = Duration::from_millis(phrase.start);
    let controls: Vec<(u64, u8)> = s
        .played_modulation()
        .changes(
            s.sweep_start(),
            from,
            from + Duration::from_millis(phrase.end()),
        )
        .into_iter()
        .map(|(at, value)| ((at - from).as_millis() as u64, value))
        .collect();
    let (events, length) = capture::events(DIVISION, tempo, phrase, &controls)?;
    let index = phrase.container.map_or(s.selected, |c| c as usize);
    let sound = s
        .sounds
        .get(index)
        .ok_or_else(|| i18n::t("error_phrase_container"))?;
    Ok(Entry {
        kind: Kind::Phrase,
        container: sound.name.clone(),
        patch: sound.patch.clone(),
        tempo,
        length,
        events,
    })
}

/// Hands each recorded lap of the selected container to the history as a take.
pub(super) fn takes(s: &mut Session) -> Result<(), String> {
    let takes = s.recorder.commit(s.sweep_start())?;
    let tempo = s.settings().tempo;
    let measure = u64::from(DIVISION) * 4;
    let sound = s.sound();
    let entries: Vec<Entry> = takes
        .into_iter()
        .map(|take| Entry {
            kind: Kind::Take,
            container: sound.name.clone(),
            patch: sound.patch.clone(),
            tempo,
            length: take.measures * measure,
            events: take.events,
        })
        .collect();
    s.entries.extend(entries);
    Ok(())
}
