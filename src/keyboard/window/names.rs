//! What a pad says: its note, its chord or its drum.
use crate::recording::{Mode, Pad, Settings, drums, pitches};

pub(in crate::keyboard) fn pitch_class(pitch: u8) -> &'static str {
    [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ][usize::from(pitch % 12)]
}

/// Pitch class and octave, `C4` for 60.
pub(in crate::keyboard) fn note_name(pitch: u8) -> String {
    format!("{}{}", pitch_class(pitch), i16::from(pitch) / 12 - 1)
}

/// Root position from the root, e.g. `Dm7`; `None` for an unnamed stack.
fn chord_name(notes: &[u8]) -> Option<String> {
    let root = *notes.first()?;
    let above: Vec<u8> = notes[1..].iter().map(|&p| p - root).collect();
    let quality = match above.as_slice() {
        [4, 7] => "",
        [3, 7] => "m",
        [3, 6] => "dim",
        [4, 8] => "aug",
        [4, 7, 11] => "M7",
        [4, 7, 10] => "7",
        [4, 7, 9] => "6",
        [3, 7, 10] => "m7",
        [3, 6, 10] => "m7b5",
        [3, 7, 11] => "mM7",
        [3, 6, 9] => "dim7",
        _ => return None,
    };
    Some(format!("{}{quality}", pitch_class(root)))
}

/// Pad caption and whether its note or chord root is the tonic.
pub(super) fn caption(t: &Settings, pad: Pad) -> (String, bool) {
    let notes = pitches(t, pad);
    if t.drums {
        let lane = notes
            .first()
            .and_then(|p| drums::NOTES.iter().position(|n| n == p));
        return (lane.map_or("", |i| drums::NAMES[i]).into(), false);
    }
    match (pad, t.mode.chord_notes()) {
        (Pad::Row { .. }, Some(tones)) => {
            // Same pad without inversions: root position, so the stack has a name.
            let mut root = *t;
            root.mode = if tones == 3 {
                Mode::Triad
            } else {
                Mode::Seventh
            };
            let stack = pitches(&root, pad);
            let tonic = stack.first().is_some_and(|p| p % 12 == t.key().tonic);
            (chord_name(&stack).unwrap_or_default(), tonic)
        }
        (Pad::Row { .. }, None) => notes.first().map_or((String::new(), false), |&p| {
            (note_name(p), p % 12 == t.key().tonic)
        }),
        (Pad::Letter(_) | Pad::Pitch(_), _) => (
            notes.first().map_or(String::new(), |&p| note_name(p)),
            false,
        ),
    }
}
