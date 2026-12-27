//! Phrase loop: the measure played from the first key becomes its container's Loop, which
//! repeats until the switch turns it off or the next key plays another over it. Every container
//! repeats its own Loop, so the Loops of the others go on under the keys. A drum container's
//! Loop goes on under its own keys too, and the next replaces only the pitches it starts.
use super::{DIVISION, Sent, Session};
use crate::{
    engine::phrase::{Command, Notes},
    history::{Entry, Kind},
    recording,
};
use std::time::Duration;

#[derive(Debug, Default)]
pub(super) enum Looper {
    #[default]
    Off,
    /// On; the next key starts the phrase.
    Waiting,
    Capturing {
        origin: Duration,
        notes: Notes,
        /// The drum Loop repeating under the capture.
        under: Option<Under>,
    },
    /// The Loop repeating, its notes as offsets from the measure start at `tempo`.
    Looping {
        notes: Notes,
        tempo: u32,
        /// Session time of the first repeat.
        start: Duration,
    },
}

#[derive(Debug)]
pub(super) struct Under {
    notes: Notes,
    tempo: u32,
    start: Duration,
}

/// The selected container's Loop repeats.
pub(super) fn looping(s: &Session) -> bool {
    matches!(s.sound().looper, Looper::Looping { .. })
}

pub(super) fn any_looping(s: &Session) -> bool {
    s.sounds
        .iter()
        .any(|x| matches!(x.looper, Looper::Looping { .. }))
}

/// A Loop captures or repeats on some container.
pub(super) fn moving(s: &Session) -> bool {
    s.sounds
        .iter()
        .any(|x| matches!(x.looper, Looper::Capturing { .. } | Looper::Looping { .. }))
}

/// A Loop captures on some container, so the CC1 sweep runs.
pub(super) fn capturing(s: &Session) -> bool {
    s.sounds
        .iter()
        .any(|x| matches!(x.looper, Looper::Capturing { .. }))
}

fn measure(s: &Session) -> Duration {
    Duration::from_micros(u64::from(s.settings().tempo) * 4)
}

fn command(s: &mut Session, i: usize, command: Command) {
    s.words.push((i, Sent::Phrase(command)));
}

/// Releases what the Loop of container `i` left sounding; the keys keep theirs until released.
fn silence(s: &mut Session, i: usize) {
    command(s, i, Command::Stop);
}

/// The waiting state of a new or restored container.
pub(super) fn initial(on: bool) -> Looper {
    if on { Looper::Waiting } else { Looper::Off }
}

/// The switch of the selected container: on waits for a key, off stops its Loop. The app
/// starts with the switches on when one was on at closing.
pub(super) fn toggle(s: &mut Session) {
    let i = s.selected;
    s.sounds[i].looper = match s.sounds[i].looper {
        Looper::Off => Looper::Waiting,
        _ => {
            silence(s, i);
            Looper::Off
        }
    };
    s.phrase_loop = s.sounds.iter().any(|x| !matches!(x.looper, Looper::Off));
}

/// Turns every container's switch off, stopping its Loop.
pub(super) fn stop_all(s: &mut Session) {
    for i in 0..s.sounds.len() {
        if !matches!(s.sounds[i].looper, Looper::Off) {
            silence(s, i);
            s.sounds[i].looper = Looper::Off;
        }
    }
    s.phrase_loop = false;
}

/// How far the capture of the selected container has come through its measure, from 0 to 1.
pub(super) fn progress(s: &Session) -> Option<f32> {
    let Looper::Capturing { origin, .. } = &s.sound().looper else {
        return None;
    };
    let done = s.clock.elapsed().saturating_sub(*origin);
    Some((done.as_secs_f32() / measure(s).as_secs_f32()).min(1.0))
}

/// Where a phrase begun at `at` starts: the bar line before it of another Loop repeating at
/// the same tempo, or the next bar line for a key a sixteenth or less early; `at` without one.
fn origin(s: &Session, at: Duration) -> Duration {
    let length = measure(s);
    let tempo = s.settings().tempo;
    let grid = s.sounds.iter().find_map(|x| match &x.looper {
        Looper::Looping {
            tempo: t, start, ..
        }
        | Looper::Capturing {
            under: Some(Under {
                tempo: t, start, ..
            }),
            ..
        } if *t == tempo => Some(*start),
        _ => None,
    });
    let Some(lap) = grid.and_then(|start| at.checked_sub(start)) else {
        return at;
    };
    let into = Duration::from_nanos((lap.as_nanos() % length.as_nanos().max(1)) as u64);
    let bar = at - into;
    if length - into <= length / 16 {
        bar + length
    } else {
        bar
    }
}

/// Notes that started at `velocity`, or stopped for 0, by the keys; a key over the repeating
/// Loop replaces it with a new phrase from that key, which a drum Loop plays under from the end
/// of the capture.
pub(super) fn heard(s: &mut Session, pitches: &[u8], velocity: u8, at: Duration) {
    if pitches.is_empty() {
        return;
    }
    let on = velocity > 0;
    let i = s.selected;
    let tempo = s.settings().tempo;
    if on && looping(s) {
        let drums = s.settings().drums;
        match std::mem::take(&mut s.sounds[i].looper) {
            Looper::Looping {
                notes,
                tempo: t,
                start,
            } if drums && t == tempo => {
                // On the bar lines of the Loop it goes on under.
                s.sounds[i].looper = Looper::Capturing {
                    origin: start,
                    notes: vec![],
                    under: Some(Under {
                        notes,
                        tempo,
                        start,
                    }),
                };
                let at = origin(s, at);
                if let Looper::Capturing { origin, .. } = &mut s.sounds[i].looper {
                    *origin = at;
                }
            }
            _ => {
                silence(s, i);
                s.sounds[i].looper = Looper::Waiting;
            }
        }
    }
    if on && matches!(s.sounds[i].looper, Looper::Waiting) {
        s.sounds[i].looper = Looper::Capturing {
            origin: origin(s, at),
            notes: vec![],
            under: None,
        };
    }
    let length = measure(s);
    let mut replace = None;
    if let Looper::Capturing {
        origin,
        notes,
        under,
    } = &mut s.sounds[i].looper
    {
        let offset = at.saturating_sub(*origin);
        if offset < length {
            notes.extend(pitches.iter().map(|&p| (offset, p, velocity)));
            if let Some(u) = under {
                let next = layered(&u.notes, &phrase(notes, length));
                replace = Some((*origin + length - u.start, next));
            }
        }
    }
    if let Some((from, notes)) = replace {
        command(s, i, Command::Replace { from, notes });
    }
}

/// The captured `notes` as a measure: a key held from before the phrase ends there without
/// having started in it, and one still held at its end stops there.
fn phrase(notes: &[(Duration, u8, u8)], length: Duration) -> Notes {
    let mut on = [false; 128];
    let mut phrase = vec![];
    for &(offset, pitch, velocity) in notes {
        let sounding = velocity > 0;
        if sounding || on[usize::from(pitch)] {
            on[usize::from(pitch)] = sounding;
            phrase.push((offset, pitch, velocity));
        }
    }
    phrase.extend(
        (0..128u8)
            .filter(|&p| on[usize::from(p)])
            .map(|p| (length, p, 0)),
    );
    phrase
}

/// `over` with the notes of `under` whose pitches it does not start.
fn layered(under: &[(Duration, u8, u8)], over: &[(Duration, u8, u8)]) -> Notes {
    let mut started = [false; 128];
    for &(_, pitch, _) in over.iter().filter(|n| n.2 > 0) {
        started[usize::from(pitch & 0x7f)] = true;
    }
    let kept = under.iter().filter(|n| !started[usize::from(n.1 & 0x7f)]);
    over.iter().chain(kept).copied().collect()
}

/// Once a measure has passed since the first key, it becomes the container's Loop and the
/// audio thread repeats it.
pub(super) fn follow(s: &mut Session) {
    for i in 0..s.sounds.len() {
        follow_capture(s, i);
    }
}

fn follow_capture(s: &mut Session, i: usize) {
    let length = measure(s);
    let Looper::Capturing { origin, notes, .. } = &s.sounds[i].looper else {
        return;
    };
    if s.clock.elapsed() < *origin + length {
        return;
    }
    let origin = *origin;
    let phrase = phrase(notes, length);
    let controls: Vec<_> = s
        .played_modulation()
        .changes(s.sweep_start(), origin, origin + length)
        .into_iter()
        .map(|(at, value)| (at - origin, value))
        .collect();
    let end = origin + length;
    let tempo = s.settings().tempo;
    let quantize = s.settings().quantize;
    let Looper::Capturing { under, .. } =
        std::mem::replace(&mut s.sounds[i].looper, Looper::Waiting)
    else {
        unreachable!()
    };
    let kept = under.as_ref().map(|_| s.sounds[i].loop_events.as_slice());
    let events = match recording::repeat(DIVISION, tempo, &phrase, &controls, kept, quantize) {
        Ok(events) => events,
        Err(error) => {
            s.error = Some(error);
            silence(s, i);
            return;
        }
    };
    let notes = recording::looped(DIVISION, tempo, &events);
    let previous = std::mem::replace(&mut s.sounds[i].loop_events, events);
    // The Loop it replaces stays in the history, unless it is there already.
    if !previous.is_empty() && !std::mem::take(&mut s.sounds[i].loop_kept) {
        let entry = loop_entry(s, i, previous, tempo);
        s.entries.push(entry);
    }
    let start = match under {
        // From the lap that began at the capture's end, unless that has already started.
        Some(u) => {
            let notes = notes.clone();
            command(
                s,
                i,
                Command::Replace {
                    from: end - u.start,
                    notes,
                },
            );
            u.start
        }
        None => {
            let start = s.clock + end;
            let notes = notes.clone();
            command(
                s,
                i,
                Command::Play {
                    start,
                    length,
                    notes,
                },
            );
            end
        }
    };
    s.sounds[i].looper = Looper::Looping {
        notes,
        tempo,
        start,
    };
}

/// Makes `events`, one measure at ticks from its start, the selected container's Loop. It
/// starts on the next bar line of another Loop at the same tempo, or at once; the Loop it
/// replaces goes to the history as a key over it would send it.
pub(super) fn adopt(s: &mut Session, events: Vec<crate::smf::model::Event>) {
    let i = s.selected;
    let tempo = s.settings().tempo;
    let length = measure(s);
    let notes = recording::looped(DIVISION, tempo, &events);
    if !notes.iter().any(|n| n.2 > 0) {
        s.error = Some(crate::i18n::t(recording::IS_EMPTY).into());
        return;
    }
    silence(s, i);
    s.sounds[i].looper = Looper::Off;
    let now = s.clock.elapsed();
    let at = origin(s, now);
    let start = if at < now { at + length } else { at };
    let previous = std::mem::replace(&mut s.sounds[i].loop_events, events);
    if !previous.is_empty() && !std::mem::take(&mut s.sounds[i].loop_kept) {
        let entry = loop_entry(s, i, previous, tempo);
        s.entries.push(entry);
    }
    // It came from the history, so neither replacing nor `to song` adds it again.
    s.sounds[i].loop_kept = true;
    let instant = s.clock + start;
    command(
        s,
        i,
        Command::Play {
            start: instant,
            length,
            notes: notes.clone(),
        },
    );
    s.sounds[i].looper = Looper::Looping {
        notes,
        tempo,
        start,
    };
    s.phrase_loop = true;
}

/// The Loop `events` of container `i` as a history entry of one measure.
fn loop_entry(s: &Session, i: usize, events: Vec<crate::smf::model::Event>, tempo: u32) -> Entry {
    let sound = &s.sounds[i];
    Entry {
        kind: Kind::Loop,
        container: sound.name.clone(),
        patch: sound.patch.clone(),
        tempo,
        length: u64::from(DIVISION) * 4,
        events,
    }
}

/// Keeps every repeating Loop in the history, pinned; they go on repeating. Stands where the
/// editor's keyboard takes its Loops to the Song.
pub(super) fn keep(s: &mut Session) {
    for i in 0..s.sounds.len() {
        let Looper::Looping { tempo, .. } = s.sounds[i].looper else {
            continue;
        };
        if !keepable(s, i) {
            continue;
        }
        let entry = loop_entry(s, i, s.sounds[i].loop_events.clone(), tempo);
        s.pinned.push(entry);
        s.sounds[i].loop_kept = true;
    }
}

/// Container `i` repeats a Loop not yet kept.
fn keepable(s: &Session, i: usize) -> bool {
    matches!(s.sounds[i].looper, Looper::Looping { .. }) && !s.sounds[i].loop_kept
}

/// `keep` would keep some Loop.
pub(super) fn any_keepable(s: &Session) -> bool {
    (0..s.sounds.len()).any(|i| keepable(s, i))
}

/// The velocity of the selected container's repeat's latest Note On at `at`, session time.
pub(super) fn replayed(s: &Session, at: Duration) -> Option<u8> {
    let Looper::Looping {
        notes,
        tempo,
        start,
    } = &s.sound().looper
    else {
        return None;
    };
    let lap = at.checked_sub(*start)?;
    let length = Duration::from_micros(u64::from(*tempo) * 4);
    let position = Duration::from_nanos((lap.as_nanos() % length.as_nanos().max(1)) as u64);
    let on = notes.iter().filter(|n| n.2 > 0);
    on.clone()
        .rfind(|n| n.0 <= position)
        .or_else(|| on.clone().next_back())
        .map(|n| n.2)
}
