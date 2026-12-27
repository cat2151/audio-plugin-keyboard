//! Auditions: an entry plays once on a container's instrument, then after a silent measure
//! the entry played after it, until the last.
use super::{Browser, DIVISION, Sent, Session, arpeggio};
use crate::{
    engine::phrase::{Command, Notes},
    history::Entry,
    i18n::{render, t},
    recording,
};
use std::time::Duration;

/// Longer than any entry, so an audition plays once.
const ONCE: Duration = Duration::from_secs(u32::MAX as u64);

/// An entry auditioned once on a container's instrument.
pub(super) struct Playing {
    /// Index into `rows`.
    pub(super) row: usize,
    container: usize,
    /// Session time of its start.
    start: Duration,
    length: Duration,
    /// When the next entry starts, one silent measure after this one; `length` without one.
    end: Duration,
}

pub(in crate::keyboard) fn auditioning(s: &Session) -> bool {
    s.history.as_ref().is_some_and(|b| b.playing.is_some())
}

/// `ticks` at `tempo` microseconds per quarter.
pub(super) fn duration(ticks: u64, tempo: u32) -> Duration {
    Duration::from_micros(ticks * u64::from(tempo) / u64::from(DIVISION))
}

/// The notes of `entry` as offsets from its start; a note still sounding at its end stops
/// there.
fn notes(entry: &Entry) -> Notes {
    let at = |tick| duration(tick, entry.tempo);
    let mut on = [false; 128];
    let mut notes = vec![];
    for e in &entry.events {
        let pitch = e.data[0] & 0x7f;
        if recording::note_on(e) {
            on[usize::from(pitch)] = true;
            notes.push((at(e.tick), pitch, e.data[1]));
        } else if recording::note_off(e) && on[usize::from(pitch)] {
            on[usize::from(pitch)] = false;
            notes.push((at(e.tick), pitch, 0));
        }
    }
    let end = at(entry.length);
    notes.extend(
        (0..128u8)
            .filter(|&p| on[usize::from(p)])
            .map(|p| (end, p, 0)),
    );
    notes
}

/// The entry after `row` in the order it was played, among those the filter lets through.
fn next(b: &Browser, row: usize) -> Option<usize> {
    (row + 1..b.rows.len()).find(|&i| b.shown.contains(&i))
}

/// The container that plays `entry`: the one of its name, or the selected one.
fn container(s: &Session, entry: &Entry) -> usize {
    s.sounds
        .iter()
        .position(|x| x.name == entry.container)
        .unwrap_or(s.selected)
}

/// Plays row `row` once from `start`, session time.
fn start(s: &mut Session, row: usize, start: Duration) {
    let Some(b) = s.history.as_ref() else {
        return;
    };
    let entry = &b.rows[row].entry;
    let container = container(s, entry);
    let notes = notes(entry);
    let length = duration(entry.length, entry.tempo);
    let gap = duration(u64::from(DIVISION) * 4, entry.tempo);
    let end = if next(b, row).is_some() {
        length + gap
    } else {
        length
    };
    let command = Command::Play {
        start: s.clock + start,
        length: ONCE,
        notes,
    };
    s.words.push((container, Sent::Audition(command)));
    s.history.as_mut().unwrap().playing = Some(Playing {
        row,
        container,
        start,
        length,
        end,
    });
}

/// Stops the audition, releasing what it left sounding.
pub(super) fn stop(s: &mut Session) {
    if let Some(p) = s.history.as_mut().and_then(|b| b.playing.take()) {
        s.words.push((p.container, Sent::Audition(Command::Stop)));
    }
}

/// Auditions the selected row from now. A held arpeggio would sound over it, and Esc here
/// closes the pane instead of stopping it.
pub(super) fn audition(s: &mut Session) {
    stop(s);
    if arpeggio::holds(s) {
        arpeggio::stop(s);
    }
    let Some(row) = s
        .history
        .as_ref()
        .and_then(|b| b.shown.get(b.selected))
        .copied()
    else {
        return;
    };
    let now = s.clock.elapsed();
    start(s, row, now);
}

/// Past an entry and its silent measure, the next one plays; after the last, it stops.
pub(in crate::keyboard) fn advance(s: &mut Session) {
    let Some(p) = s.history.as_ref().and_then(|b| b.playing.as_ref()) else {
        return;
    };
    let (row, at) = (p.row, p.start + p.end);
    if s.clock.elapsed() < at {
        return;
    }
    let next = s.history.as_ref().and_then(|b| next(b, row));
    stop(s);
    if let Some(next) = next {
        start(s, next, at);
    }
}

/// `#n` while an entry plays, `#n to #m wait k` across the measure before the next.
fn caption(s: &Session) -> Option<String> {
    let b = s.history.as_ref()?;
    let p = b.playing.as_ref()?;
    let elapsed = s.clock.elapsed().checked_sub(p.start)?;
    let number = b.rows[p.row].number;
    if elapsed < p.length {
        return Some(format!("#{number}"));
    }
    let next = b.rows[next(b, p.row)?].number;
    let wait = (p.end.saturating_sub(elapsed).as_secs_f64().ceil() as u64).max(1);
    Some(render(
        "history_waiting",
        &[
            ("number", number.to_string()),
            ("next", next.to_string()),
            ("seconds", wait.to_string()),
        ],
    ))
}

/// The tab title, with the audition's caption.
pub(in crate::keyboard) fn title(s: &Session) -> String {
    let name = t("pane_history");
    caption(s).map_or_else(|| name.into(), |c| format!("{name} · {c}"))
}

/// The row of `rows` playing and how far it has come, from 0 to 1.
pub(super) fn position(s: &Session) -> Option<(usize, f32)> {
    let p = s.history.as_ref()?.playing.as_ref()?;
    let elapsed = s.clock.elapsed().checked_sub(p.start)?;
    (elapsed < p.length).then(|| {
        (
            p.row,
            elapsed.as_secs_f32() / p.length.as_secs_f32().max(f32::EPSILON),
        )
    })
}
