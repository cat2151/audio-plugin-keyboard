//! Phrase loop: the measure from the first key repeats, a key over it replaces it and keeps the
//! replaced Loop in the history, later Loops start on the bar lines of the first, and a drum
//! container layers its pitches.
use super::*;
use crate::keyboard::phrase::Looper;
use crate::{
    engine::phrase::{Command, Notes},
    history::{Entry, Kind},
    recording::{drums, note_on},
};
use std::time::Duration;

/// 4/4 at 120 BPM.
const MEASURE: Duration = Duration::from_secs(2);

fn rewind(s: &mut Session, by: Duration) {
    s.clock = s.clock.checked_sub(by).unwrap();
}

fn ctrl(k: Key) -> Vec<egui::Event> {
    tap(k, Modifiers::CTRL).to_vec()
}

fn hold(ctx: &egui::Context, s: &mut Session, k: Key, held: Duration) {
    run(ctx, s, vec![press(k)], true);
    rewind(s, held);
    run(ctx, s, vec![release(k)], true);
}

/// Lets `by` pass and draws a frame.
fn pass(ctx: &egui::Context, s: &mut Session, by: Duration) {
    rewind(s, by);
    run(ctx, s, vec![], true);
}

/// The phrase commands sent since the last call, with their containers.
fn commands(s: &mut Session) -> Vec<(usize, Command)> {
    s.take_sent()
        .into_iter()
        .filter_map(|(i, sent)| match sent {
            Sent::Phrase(c) => Some((i, c)),
            _ => None,
        })
        .collect()
}

/// The pitches the notes start.
fn started(notes: &Notes) -> Vec<u8> {
    notes.iter().filter(|n| n.2 > 0).map(|n| n.1).collect()
}

fn start_of(s: &Session, i: usize) -> Duration {
    match s.sounds[i].looper {
        Looper::Looping { start, .. } => start,
        ref other => panic!("container {i} does not loop: {other:?}"),
    }
}

fn loops(entries: &[Entry]) -> Vec<&Entry> {
    entries.iter().filter(|e| e.kind == Kind::Loop).collect()
}

fn loop_pitches(events: &[crate::smf::model::Event]) -> Vec<u8> {
    events
        .iter()
        .filter(|e| note_on(e))
        .map(|e| e.data[0])
        .collect()
}

/// Turns the phrase loop on and plays `k` for 100 ms, then lets the measure pass.
fn looped(ctx: &egui::Context, s: &mut Session, k: Key) {
    run(ctx, s, ctrl(Key::E), true);
    hold(ctx, s, k, Duration::from_millis(100));
    pass(ctx, s, MEASURE);
}

#[test]
fn a_key_after_ctrl_e_becomes_a_loop_a_measure_later() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, ctrl(Key::E), true);
    assert!(matches!(s.sounds[0].looper, Looper::Waiting));
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(100));
    assert!(matches!(s.sounds[0].looper, Looper::Capturing { .. }));
    assert!(!s.looping());
    assert!(commands(&mut s).is_empty());
    pass(&ctx, &mut s, MEASURE);
    assert!(s.looping());
    let sent = commands(&mut s);
    let [(0, Command::Play { length, notes, .. })] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(*length, MEASURE);
    assert_eq!(started(notes), [60]);
    assert_eq!(loop_pitches(&s.sounds[0].loop_events), [60]);
    // The first Loop replaces nothing.
    assert!(loops(&s.take_entries()).is_empty());
    // Ctrl+E stops it and releases what it left sounding.
    run(&ctx, &mut s, ctrl(Key::E), true);
    assert_eq!(commands(&mut s), [(0, Command::Stop)]);
    assert!(matches!(s.sounds[0].looper, Looper::Off));
    assert!(!s.phrase_loop);
}

#[test]
fn a_key_over_the_loop_replaces_it_and_the_old_loop_goes_to_the_history() {
    let (ctx, mut s) = open();
    looped(&ctx, &mut s, Key::Z);
    s.take_entries();
    s.take_sent();
    run(&ctx, &mut s, vec![press(Key::X)], true);
    // The old Loop stops before the new key sounds.
    let sent = s.take_sent();
    assert_eq!(
        sent,
        [
            (0, Sent::Phrase(Command::Stop)),
            (0, Sent::Word(word(62, s.recorder.velocity())))
        ]
    );
    rewind(&mut s, Duration::from_millis(100));
    run(&ctx, &mut s, vec![release(Key::X)], true);
    pass(&ctx, &mut s, MEASURE);
    let sent = commands(&mut s);
    let [(0, Command::Play { notes, .. })] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(started(notes), [62]);
    let entries = s.take_entries();
    let replaced = loops(&entries);
    assert_eq!(replaced.len(), 1);
    assert_eq!(loop_pitches(&replaced[0].events), [60]);
    assert_eq!(replaced[0].length, 1920);
    assert_eq!(replaced[0].container, "Init Saw");
}

#[test]
fn a_second_containers_loop_starts_on_the_bar_lines_of_the_first() {
    let (ctx, mut s) = open();
    looped(&ctx, &mut s, Key::Z);
    let first = start_of(&s, 0);
    // The new container waits with the switch on.
    run(
        &ctx,
        &mut s,
        tap(Key::N, Modifiers::CTRL | Modifiers::SHIFT).to_vec(),
        true,
    );
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(matches!(s.sounds[1].looper, Looper::Waiting));
    // 0.6 of a measure into the first Loop's lap: from the bar line before the key.
    let at = s.clock.elapsed();
    let into = (at - first).as_nanos() % MEASURE.as_nanos();
    rewind(&mut s, MEASURE * 6 / 10 - Duration::from_nanos(into as u64));
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(100));
    pass(&ctx, &mut s, MEASURE);
    let second = start_of(&s, 1);
    assert_eq!((second - first).as_nanos() % MEASURE.as_nanos(), 0);
    // The first Loop goes on.
    assert_eq!(start_of(&s, 0), first);

    // A key a sixteenth or less before a bar line starts at that bar line.
    s.take_sent();
    run(&ctx, &mut s, vec![], true);
    let at = s.clock.elapsed();
    let into = (at - first).as_nanos() % MEASURE.as_nanos();
    let to_bar = MEASURE - Duration::from_nanos(into as u64);
    rewind(&mut s, to_bar - Duration::from_millis(60));
    hold(&ctx, &mut s, Key::X, Duration::from_millis(100));
    let Looper::Capturing { origin, .. } = s.sounds[1].looper else {
        panic!("{:?}", s.sounds[1].looper);
    };
    assert_eq!((origin - first).as_nanos() % MEASURE.as_nanos(), 0);
    // The bar line before is a whole measure further back.
    assert!(origin > s.clock.elapsed() - MEASURE / 2);
}

#[test]
fn a_drum_loop_replaces_only_the_pitches_its_keys_start_and_plays_on() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::N, Modifiers::CTRL | Modifiers::SHIFT).to_vec(),
        true,
    );
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowDown, Modifiers::NONE).to_vec(),
        true,
    );
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(s.settings().drums);
    looped(&ctx, &mut s, Key::Z);
    let start = start_of(&s, 1);
    s.take_sent();
    s.take_entries();
    // The snare row over the kick Loop: the Loop goes on, the snare joins it.
    hold(&ctx, &mut s, Key::A, Duration::from_millis(100));
    let sent = commands(&mut s);
    assert!(!sent.iter().any(|(_, c)| *c == Command::Stop), "{sent:?}");
    let Some((1, Command::Replace { notes, .. })) = sent.last() else {
        panic!("{sent:?}");
    };
    let mut layered = started(notes);
    layered.sort();
    assert_eq!(layered, [drums::NOTES[0], drums::NOTES[1]]);
    pass(&ctx, &mut s, MEASURE);
    assert_eq!(
        start_of(&s, 1),
        start,
        "on the laps of the Loop it played over"
    );
    let mut pitches = loop_pitches(&s.sounds[1].loop_events);
    pitches.sort();
    assert_eq!(pitches, [drums::NOTES[0], drums::NOTES[1]]);
    assert_eq!(loops(&s.take_entries()).len(), 1, "the kick alone is kept");
}

#[test]
fn ctrl_enter_pins_each_repeating_loop_once_and_they_go_on() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, ctrl(Key::Enter), true);
    assert!(s.take_pinned().is_empty(), "nothing repeats yet");
    looped(&ctx, &mut s, Key::Z);
    s.take_sent();
    run(&ctx, &mut s, ctrl(Key::Enter), true);
    let pinned = s.take_pinned();
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].kind, Kind::Loop);
    assert_eq!(loop_pitches(&pinned[0].events), [60]);
    assert!(s.looping());
    assert!(commands(&mut s).is_empty(), "the Loop goes on");
    run(&ctx, &mut s, ctrl(Key::Enter), true);
    assert!(s.take_pinned().is_empty(), "kept already");
    // Replacing a kept Loop does not keep it again.
    s.take_entries();
    hold(&ctx, &mut s, Key::X, Duration::from_millis(100));
    pass(&ctx, &mut s, MEASURE);
    assert!(loops(&s.take_entries()).is_empty());
}

#[test]
fn the_led_stays_while_the_loop_repeats() {
    let (ctx, mut s) = open();
    let led = |output: &egui::FullOutput| texts(output).iter().any(|(t, _)| t == "browse");
    let output = run(&ctx, &mut s, vec![], true);
    assert!(led(&output), "the LED row before any Loop");
    looped(&ctx, &mut s, Key::Z);
    let output = run(&ctx, &mut s, vec![], true);
    assert!(led(&output), "K5: the LED row while the Loop repeats");
    // vel shows the setting, not the velocity the Loop plays.
    assert!(texts(&output).iter().any(|(t, _)| t == "vel 80-127"));
}

#[test]
fn the_velocity_bar_shows_the_setting_while_a_loop_plays() {
    use super::expression::{bar_lines, bar_x, velocity_bar};
    let (ctx, mut s) = open();
    looped(&ctx, &mut s, Key::Z);
    // The Loop plays its 80 on; 100 is chosen for the next press.
    run(&ctx, &mut s, ctrl(Key::V), true);
    assert_eq!(
        s.settings().velocity,
        crate::recording::Velocity::Fixed(100)
    );
    pass(&ctx, &mut s, MEASURE / 4);
    let output = run(&ctx, &mut s, vec![], true);
    assert!(
        matches!(s.sound().looper, Looper::Looping { .. }),
        "{:?}",
        s.sound().looper
    );
    let shown = texts(&output);
    assert!(shown.iter().any(|(t, _)| t == "vel 100"), "{shown:?}");
    assert!(!shown.iter().any(|(t, _)| t.contains("80")), "{shown:?}");
    let bar = velocity_bar(&output);
    assert_eq!(bar_lines(&output, bar), [bar_x(bar, 80)]);
}
