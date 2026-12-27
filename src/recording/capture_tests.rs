use super::*;

const GAP: u64 = 2000;

/// Keys as `(at, pitch, on)` on container 7, then everything left.
fn phrases(keys: &[(u64, u8, bool)], other: &[(u64, u8, bool)]) -> Vec<Phrase> {
    let mut k = Keys::default();
    let mut taken = vec![];
    for &(at, pitch, on) in keys {
        k.key(at, pitch, if on { 80 } else { 0 }, Some(7), GAP);
        taken.extend(k.take(at, GAP));
    }
    for &(at, pitch, on) in other {
        k.key(at, pitch, if on { 80 } else { 0 }, None, GAP);
    }
    taken.extend(k.finish());
    taken
}
fn n(start: u64, length: u64, pitch: u8) -> Note {
    Note {
        start,
        length,
        pitch,
        velocity: 80,
    }
}

#[test]
fn silence_of_the_gap_or_another_container_starts_a_phrase() {
    let p = phrases(
        &[
            (1000, 60, true),
            (1200, 64, true),
            (1500, 60, false),
            (2900, 64, false),
            // Sounding notes hold the phrase open however long the key is held.
            (4800, 62, true),
            (9000, 62, false),
            // Two seconds of silence.
            (11_000, 65, true),
            (11_100, 65, false),
        ],
        &[(11_200, 67, true), (11_300, 67, false)],
    );
    assert_eq!(
        p.iter()
            .map(|p| (p.start, p.container, p.notes.clone()))
            .collect::<Vec<_>>(),
        vec![
            (
                1000,
                Some(7),
                vec![n(0, 500, 60), n(200, 1700, 64), n(3800, 4200, 62)]
            ),
            (11_000, Some(7), vec![n(0, 100, 65)]),
            (11_200, None, vec![n(0, 100, 67)]),
        ]
    );
}

#[test]
fn silence_ends_the_phrase_without_another_key() {
    let mut k = Keys::default();
    k.key(1000, 60, 80, Some(7), GAP);
    k.key(1100, 60, 0, Some(7), GAP);
    assert!(k.playing(3099, GAP) && k.pending());
    assert!(k.take(3099, GAP).is_empty());
    assert_eq!(k.take(3100, GAP).len(), 1);
    assert!(!k.pending());
    assert!(k.finish().is_empty());
}

#[test]
fn a_key_earlier_than_the_one_before_counts_as_played_with_it() {
    let p = phrases(&[(1000, 60, true), (990, 60, false), (980, 62, true)], &[]);
    assert_eq!(p[0].notes, vec![n(0, 0, 60), n(0, 0, 62)]);
}

#[test]
fn keys_left_sounding_end_at_the_last_key() {
    let p = phrases(
        &[
            (500, 60, false),
            (1000, 60, true),
            (1300, 60, true),
            (1400, 62, true),
        ],
        &[],
    );
    assert_eq!(
        p[0].notes,
        vec![n(0, 300, 60), n(300, 100, 60), n(400, 0, 62)]
    );
}

#[test]
fn a_phrase_keeps_each_key_velocity_and_its_cc1_before_the_notes() {
    let mut k = Keys::default();
    k.key(1000, 60, 93, None, GAP);
    k.key(1500, 60, 0, None, GAP);
    k.key(1500, 62, 127, None, GAP);
    k.key(2000, 62, 0, None, GAP);
    let phrase = k.finish().remove(0);
    assert_eq!(phrase.notes[0].velocity, 93);
    assert_eq!(phrase.end(), 1000);
    // At 120 BPM 1 ms is 0.96 ticks; 1000 ms is the phrase's end, so not written.
    let (events, end) =
        super::events(480, 500_000, &phrase, &[(0, 5), (500, 9), (1000, 12)]).unwrap();
    assert_eq!(end, 960);
    assert_eq!(
        events
            .iter()
            .map(|e| (e.tick, e.status, e.data.clone()))
            .collect::<Vec<_>>(),
        vec![
            (0, 0xb0, vec![1, 5]),
            (0, 0x90, vec![60, 93]),
            (480, 0xb0, vec![1, 9]),
            (480, 0x80, vec![60, 0]),
            (480, 0x90, vec![62, 127]),
            (960, 0x80, vec![62, 0]),
        ]
    );
}

#[test]
fn a_repeated_key_never_starts_inside_the_note_before_it() {
    let phrase = Phrase {
        start: 0,
        container: None,
        notes: vec![n(0, 500, 60), n(500, 1, 60), n(1750, 500, 64)],
    };
    let (events, end) = super::events(480, 500_000, &phrase, &[]).unwrap();
    assert_eq!(
        events
            .iter()
            .map(|e| (e.tick, e.status, e.data[0]))
            .collect::<Vec<_>>(),
        vec![
            (0, 0x90, 60),
            (480, 0x80, 60),
            (480, 0x90, 60),
            (481, 0x80, 60),
            (1680, 0x90, 64),
            (2160, 0x80, 64),
        ]
    );
    assert_eq!(end, 2160);
    let empty = Phrase {
        notes: vec![],
        ..phrase
    };
    assert!(super::events(480, 500_000, &empty, &[]).is_err());
}
