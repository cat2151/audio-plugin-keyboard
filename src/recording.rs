//! What the keyboard pads play, and what they recorded as SMF-style events at pattern-relative
//! ticks. Storing those events is the caller's.
use crate::i18n;
use crate::smf::model::Event;
use std::time::Duration;

pub mod capture;
pub mod drums;
mod expression;
mod pitches;
mod quantize;
mod recorder;
mod settings;
pub use expression::{Modulation, Velocity};
pub use pitches::{Pad, ROW_KEYS, pitches};
pub use recorder::{Recorder, Take};
pub use settings::{Key, Mode, Range, Scale, Settings, Voicing};

pub const REQUIRES_PPQN_TIMING: &str = "error_recording_ppqn";
pub const REQUIRES_A_POSITIVE_TEMPO: &str = "error_recording_tempo";
pub const IS_EMPTY: &str = "error_recording_empty";
pub const TIME_OVERFLOW: &str = "error_recording_overflow";

fn timing(division: u16, tempo: u32) -> Result<(), String> {
    if division == 0 || division & 0x8000 != 0 {
        return Err(i18n::t(REQUIRES_PPQN_TIMING).into());
    }
    if tempo == 0 {
        return Err(i18n::t(REQUIRES_A_POSITIVE_TEMPO).into());
    }
    Ok(())
}

/// One 4/4 bar of the phrase loop's `notes` (offsets from the bar start, pitch and velocity,
/// 0 for Note Off) and CC1 `controls` at `tempo` microseconds per quarter. `kept` is the
/// current loop bar: its notes of the pitches `notes` does not start stay. With `quantize`, the
/// new notes start and end on sixteenths.
pub fn repeat(
    division: u16,
    tempo: u32,
    notes: &[(Duration, u8, u8)],
    controls: &[(Duration, u8)],
    kept: Option<&[Event]>,
    quantize: bool,
) -> Result<Vec<Event>, String> {
    timing(division, tempo)?;
    if notes.is_empty() {
        return Err(i18n::t(IS_EMPTY).into());
    }
    let mut started = [0u64; 128];
    let mut events = vec![];
    for &(offset, pitch, velocity) in notes {
        let tick = ticks(division, tempo, Duration::ZERO, offset)?.unwrap_or(0);
        let p = usize::from(pitch);
        let on = velocity > 0;
        // Rounding may put a short note's Note Off on its Note On.
        let tick = if on { tick } else { tick.max(started[p] + 1) };
        if on {
            started[p] = tick;
        }
        events.push(note(tick, pitch, velocity));
    }
    let measure = u64::from(division) * 4;
    if quantize {
        let grid = quantize::sixteenth(division)?;
        events = self::quantize::events(events, grid, Some(measure));
    }
    for &(offset, value) in controls {
        let tick = ticks(division, tempo, Duration::ZERO, offset)?.unwrap_or(0);
        if tick < measure {
            control(&mut events, tick, value);
        }
    }
    if let Some(kept) = kept {
        let mut played = [false; 128];
        for &(_, pitch, velocity) in notes.iter().filter(|n| n.2 > 0) {
            played[usize::from(pitch & 0x7f)] = velocity > 0;
        }
        // As the loop plays it: notes started in the first bar, cut at its end.
        let mut held = [0u32; 2048];
        for e in kept {
            let mut e = e.clone();
            let pitch = e.data[0] & 0x7f;
            let key = usize::from(e.status & 15) * 128 + usize::from(pitch);
            e.tick = e.tick.min(measure);
            if played[usize::from(pitch)] {
                continue;
            }
            if note_on(&e) && e.tick < measure {
                held[key] += 1;
                events.push(e);
            } else if note_off(&e) && held[key] > 0 {
                held[key] -= 1;
                events.push(e);
            }
        }
    }
    // CC1 leads its tick; a Note Off and the next Note On of its pitch on one tick keep that order.
    events.sort_by_key(|e| (e.tick, e.status != 0xb0, e.status == 0x90));
    Ok(events)
}

/// The notes of the first bar of a loop's `events` (ticks from its start) as offsets from its
/// start at `tempo` microseconds per quarter, pitch and velocity (0 for Note Off); a note
/// still sounding at the bar's end stops there.
pub fn looped(division: u16, tempo: u32, events: &[Event]) -> Vec<(Duration, u8, u8)> {
    let measure = u64::from(division) * 4;
    let at = |tick: u64| {
        let nanos = u128::from(tick) * u128::from(tempo) * 1000 / u128::from(division);
        Duration::from_nanos(nanos as u64)
    };
    let mut on = [false; 128];
    let mut notes = vec![];
    for e in events {
        let pitch = e.data[0];
        let sounding = &mut on[usize::from(pitch & 0x7f)];
        if note_on(e) && e.tick < measure {
            *sounding = true;
            notes.push((at(e.tick), pitch, e.data[1]));
        } else if note_off(e) && *sounding && e.tick <= measure {
            *sounding = false;
            notes.push((at(e.tick), pitch, 0));
        }
    }
    notes.extend(
        (0..128u8)
            .filter(|&p| on[usize::from(p)])
            .map(|p| (at(measure), p, 0)),
    );
    notes
}

/// Ticks from `origin` to `at`, rounded; `None` before the origin.
fn ticks(division: u16, tempo: u32, origin: Duration, at: Duration) -> Result<Option<u64>, String> {
    let Some(nanos) = at.checked_sub(origin).map(|d| d.as_nanos()) else {
        return Ok(None);
    };
    let per_quarter = u128::from(tempo) * 1000;
    u64::try_from((nanos * u128::from(division) + per_quarter / 2) / per_quarter)
        .map(Some)
        .map_err(|_| i18n::t(TIME_OVERFLOW).into())
}

/// Note On of `velocity`, or Note Off for 0.
fn note(tick: u64, pitch: u8, velocity: u8) -> Event {
    Event {
        tick,
        delta: 0,
        status: if velocity > 0 { 0x90 } else { 0x80 },
        meta_type: 0,
        data: vec![pitch, velocity],
    }
}

pub fn note_on(event: &Event) -> bool {
    event.status & 0xf0 == 0x90 && event.data.get(1).is_some_and(|v| *v > 0)
}

pub fn note_off(event: &Event) -> bool {
    event.status & 0xf0 == 0x80 || (event.status & 0xf0 == 0x90 && event.data.get(1) == Some(&0))
}

/// Appends CC1, the modulation wheel; a CC1 just appended on the same tick gives way.
fn control(events: &mut Vec<Event>, tick: u64, value: u8) {
    if let Some(last) = events
        .last_mut()
        .filter(|e| e.status == 0xb0 && e.tick == tick)
    {
        last.data[1] = value;
        return;
    }
    events.push(Event {
        tick,
        delta: 0,
        status: 0xb0,
        meta_type: 0,
        data: vec![1, value],
    });
}

#[cfg(test)]
mod tests;
