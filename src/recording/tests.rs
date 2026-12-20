use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
/// Free range on the letter pads, whose `Letter(i)` is C4..B4.
fn free(division: u16, tempo: u32) -> Recorder {
    let mut s = Settings::new(Key::default(), tempo);
    s.mode = Mode::Letters;
    // CC1 has its own test; these compare notes only.
    s.modulation = Modulation::Off;
    Recorder::new(division, s).unwrap()
}
const C: Pad = Pad::Letter(0);
const E: Pad = Pad::Letter(2);
const B: Pad = Pad::Letter(6);

fn shown(take: &Take) -> Vec<(u64, u8, u8)> {
    take.events
        .iter()
        .map(|e| (e.tick, e.status, e.data[0]))
        .collect()
}

#[test]
fn rec_origin_polyphony_and_fixed_tempo() {
    let mut take = free(480, 500_000);
    take.start(ms(9000));
    take.press(C, ms(9000)).unwrap();
    assert!(take.press(C, ms(9100)).unwrap().is_empty());
    take.press(E, ms(9250)).unwrap();
    take.release(C, ms(9500)).unwrap();
    take.release(E, ms(11250)).unwrap();
    take.release_all(ms(30000)).unwrap(); // Esc silence is not take length.
    let t = take.commit(Duration::ZERO).unwrap().remove(0);
    assert_eq!(t.measures, 2);
    assert_eq!(
        shown(&t),
        vec![
            (0, 0x90, 60),
            (240, 0x90, 64),
            (480, 0x80, 60),
            (2160, 0x80, 64)
        ]
    );
}

#[test]
fn short_retrigger_is_ordered_and_never_overlaps_itself() {
    let mut take = free(480, 500_000);
    take.start(ms(0));
    take.press(C, ms(0)).unwrap();
    take.release(C, ms(0)).unwrap();
    take.press(C, ms(0)).unwrap();
    take.release_all(ms(0)).unwrap();
    let t = take.commit(Duration::ZERO).unwrap().remove(0);
    assert_eq!(
        t.events
            .iter()
            .map(|e| (e.tick, e.status))
            .collect::<Vec<_>>(),
        vec![(0, 0x90), (1, 0x80), (1, 0x90), (2, 0x80)]
    );
}

#[test]
fn a_take_ending_on_a_bar_line_has_no_extra_bar() {
    let mut take = free(480, 500_000);
    take.start(ms(0));
    take.press(B, ms(0)).unwrap();
    take.release_all(ms(4000)).unwrap();
    assert_eq!(take.commit(Duration::ZERO).unwrap()[0].measures, 2);
}

#[test]
fn empty_unfinished_and_smpte_takes_are_rejected() {
    let s = Settings::new(Key::default(), 500_000);
    assert!(Recorder::new(0, s).is_err());
    assert!(Recorder::new(0xe728, s).is_err());
    assert!(Recorder::new(480, Settings::new(Key::default(), 0)).is_err());
    let mut take = free(480, 500_000);
    assert!(!take.recorded());
    assert!(take.commit(Duration::ZERO).is_err());
    take.start(ms(0));
    take.press(C, ms(0)).unwrap();
    assert!(take.recorded());
    assert!(take.commit(Duration::ZERO).is_err());
}

#[test]
fn tempo_sets_the_tick_scale() {
    let mut take = free(480, 1_000_000);
    take.start(ms(100));
    take.press(C, ms(100)).unwrap();
    take.release(C, ms(1100)).unwrap();
    let t = take.commit(Duration::ZERO).unwrap().remove(0);
    assert_eq!(
        t.events.last().map(|e| (e.tick, e.status)),
        Some((480, 0x80))
    );
}

/// At 480 ticks and 500 ms per quarter, a 2000 ms bar.
fn bar(notes: &[(Duration, u8, u8)], kept: Option<&[Event]>, quantize: bool) -> Vec<Event> {
    repeat(480, 500_000, notes, &[], kept, quantize).unwrap()
}

#[test]
fn each_phrase_overwrites_the_loop() {
    let first = bar(&[(ms(0), 60, 80), (ms(500), 60, 0)], None, false);
    let second = bar(&[(ms(250), 64, 90), (ms(2000), 64, 0)], None, false);
    assert_eq!(
        looped(480, 500_000, &first),
        vec![(ms(0), 60, 80), (ms(500), 60, 0)]
    );
    assert_eq!(
        looped(480, 500_000, &second),
        vec![(ms(250), 64, 90), (ms(2000), 64, 0)]
    );
    assert!(repeat(480, 500_000, &[], &[], None, false).is_err());
    assert!(repeat(480, 0, &[(ms(0), 60, 80)], &[], None, false).is_err());
}

#[test]
fn a_kept_loop_gives_up_only_the_pitches_the_phrase_starts() {
    let kick_and_hat = bar(
        &[
            (ms(0), 36, 100),
            (ms(100), 36, 0),
            (ms(1000), 42, 70),
            (ms(1100), 42, 0),
        ],
        None,
        false,
    );
    let snare_and_kick = [
        (ms(500), 38, 90),
        (ms(600), 38, 0),
        (ms(1500), 36, 80),
        (ms(1600), 36, 0),
    ];
    let mut got = looped(
        480,
        500_000,
        &bar(&snare_and_kick, Some(&kick_and_hat), false),
    );
    got.sort();
    assert_eq!(
        got,
        vec![
            (ms(500), 38, 90),
            (ms(600), 38, 0),
            (ms(1000), 42, 70),
            (ms(1100), 42, 0),
            (ms(1500), 36, 80),
            (ms(1600), 36, 0),
        ]
    );
}

#[test]
fn a_loop_plays_its_first_bar_and_stops_what_still_sounds_at_its_end() {
    // As an edited loop might hold: a note past the bar, and one held over its end.
    let events = vec![
        note(0, 60, 80),
        note(240, 60, 0),
        note(1440, 62, 70),
        note(2400, 62, 0),
        note(2880, 67, 80),
        note(3000, 67, 0),
    ];
    assert_eq!(
        looped(480, 500_000, &events),
        vec![
            (ms(0), 60, 80),
            (ms(250), 60, 0),
            (ms(1500), 62, 70),
            (ms(2000), 62, 0)
        ]
    );
}

#[test]
fn a_quantized_loop_plays_its_notes_on_sixteenths() {
    // At 120 BPM a sixteenth is 125 ms; the last key is a sixteenth or less before the bar line.
    let events = bar(
        &[
            (ms(140), 60, 80),
            (ms(300), 60, 0),
            (ms(1960), 64, 90),
            (ms(2000), 64, 0),
        ],
        None,
        true,
    );
    assert_eq!(
        looped(480, 500_000, &events),
        vec![
            (ms(0), 64, 90),
            (ms(125), 64, 0),
            (ms(125), 60, 80),
            (ms(250), 60, 0),
        ]
    );
}

#[test]
fn loop_cc1_stays_inside_the_bar_and_leads_its_tick() {
    let events = repeat(
        480,
        500_000,
        &[(ms(0), 60, 80), (ms(500), 60, 0)],
        &[(ms(0), 5), (ms(1000), 9), (ms(2000), 12)],
        None,
        false,
    )
    .unwrap();
    assert_eq!(
        events
            .iter()
            .map(|e| (e.tick, e.status, e.data.clone()))
            .collect::<Vec<_>>(),
        vec![
            (0, 0xb0, vec![1, 5]),
            (0, 0x90, vec![60, 80]),
            (480, 0x80, vec![60, 0]),
            (960, 0xb0, vec![1, 9]),
        ]
    );
}
