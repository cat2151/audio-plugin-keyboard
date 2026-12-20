//! Phrases and takes handed to the history: Rec, Stop, Esc, the count-in and the lap bar.
use super::*;
use crate::{
    history::{self, Entry, Kind},
    workspace::tests::scratch,
};
use std::time::{Duration, Instant};

fn rewind(s: &mut Session, by: Duration) {
    s.clock = s.clock.checked_sub(by).unwrap();
}

/// Takes back the wall time the frames took since `wall`, so that only `rewind` moves the
/// session's clock: a loaded test run can take longer than half a sixteenth.
fn freeze(s: &mut Session, wall: &mut Instant) {
    s.clock += wall.elapsed();
    *wall = Instant::now();
}

fn plain(k: Key) -> Vec<egui::Event> {
    tap(k, Modifiers::NONE).to_vec()
}

/// Presses `k`, holds it for `held`, and releases it.
fn hold(ctx: &egui::Context, s: &mut Session, k: Key, held: Duration) {
    run(ctx, s, vec![press(k)], true);
    rewind(s, held);
    run(ctx, s, vec![release(k)], true);
}

/// The ticks at 120 BPM a key held for 300 ms since `wall` can take: the frames drawn meanwhile
/// add up to the wall time they took.
fn held_300ms(wall: Instant) -> std::ops::RangeInclusive<u64> {
    let most = Duration::from_millis(300) + wall.elapsed();
    288..=(most.as_secs_f64() * 960.0).ceil() as u64
}

/// The entries handed over so far, of `kind`.
fn of(entries: &[Entry], kind: Kind) -> Vec<Entry> {
    entries.iter().filter(|e| e.kind == kind).cloned().collect()
}

/// (tick, pitch) of each Note On.
fn ons(entry: &Entry) -> Vec<(u64, u8)> {
    let e = entry.events.iter().filter(|e| crate::recording::note_on(e));
    e.map(|e| (e.tick, e.data[0])).collect()
}

/// Lets the metronome play its first block, as the audio thread would.
fn click_starts(s: &Session) {
    s.click.render(&mut [0.0; 256], 2, 48_000, Instant::now());
}

#[test]
fn two_phrases_two_seconds_apart_are_two_entries() {
    let (ctx, mut s) = open();
    let wall = Instant::now();
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(300));
    let held = held_300ms(wall);
    run(&ctx, &mut s, vec![], true);
    assert!(s.take_entries().is_empty(), "the phrase may still go on");
    rewind(&mut s, Duration::from_millis(2100));
    run(&ctx, &mut s, vec![], true);
    let first = s.take_entries();
    assert_eq!(first.len(), 1);
    assert_eq!(
        (first[0].kind, first[0].container.as_str()),
        (Kind::Phrase, "Init Saw")
    );
    assert_eq!(ons(&first[0]), [(0, 60)]);
    assert!(held.contains(&first[0].length), "{}", first[0].length);
    let wall = Instant::now();
    hold(&ctx, &mut s, Key::X, Duration::from_millis(300));
    run(&ctx, &mut s, vec![press(Key::C)], true);
    let held = held_300ms(wall);
    run(&ctx, &mut s, vec![release(Key::C)], true);
    s.finish();
    let second = s.take_entries();
    assert_eq!(second.len(), 1);
    let second = ons(&second[0]);
    assert_eq!(second.iter().map(|n| n.1).collect::<Vec<_>>(), [62, 64]);
    assert!(held.contains(&second[1].0), "{second:?}");
}

#[test]
fn another_containers_key_ends_the_phrase() {
    let (ctx, mut s) = open();
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(100));
    // Enter alone creates an Init Saw and plays it.
    run(
        &ctx,
        &mut s,
        tap(Key::N, Modifiers::CTRL | Modifiers::SHIFT).to_vec(),
        true,
    );
    run(&ctx, &mut s, plain(Key::Enter), true);
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(100));
    let first = s.take_entries();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].container, "Init Saw");
    s.finish();
    let second = s.take_entries();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].container, "Init Saw 2");
}

#[test]
fn loop_rec_counts_in_and_commits_one_take_per_lap_on_esc() {
    let (ctx, mut s) = open();
    // Loop of 1 bar: Ctrl+R, then Ctrl+Shift+D three times from 4.
    run(&ctx, &mut s, tap(Key::R, Modifiers::CTRL).to_vec(), true);
    for _ in 0..3 {
        run(
            &ctx,
            &mut s,
            tap(Key::D, Modifiers::CTRL | Modifiers::SHIFT).to_vec(),
            true,
        );
    }
    assert_eq!(
        s.settings().range,
        crate::recording::Range::Loop { measures: 1 }
    );
    // On sixteenths, so the time the frames take does not move the notes.
    run(&ctx, &mut s, tap(Key::Q, Modifiers::CTRL).to_vec(), true);
    run(&ctx, &mut s, plain(Key::Space), true);
    assert!(
        s.armed() && !s.recorder.started(),
        "waits for the first click"
    );
    let mut wall = Instant::now();
    click_starts(&s);
    run(&ctx, &mut s, vec![], true);
    assert!(s.recorder.started());
    // Played during the count-in: sounds, but is not in a take.
    freeze(&mut s, &mut wall);
    hold(&ctx, &mut s, Key::V, Duration::from_millis(100));
    rewind(&mut s, Duration::from_millis(1900));
    // A bar is 2 s at 120 BPM; the first lap starts now.
    rewind(&mut s, Duration::from_millis(500));
    freeze(&mut s, &mut wall);
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(500));
    rewind(&mut s, Duration::from_millis(1000));
    freeze(&mut s, &mut wall);
    hold(&ctx, &mut s, Key::X, Duration::from_millis(250));
    let output = run(&ctx, &mut s, vec![], true);
    // The lap bar is filled up to the lap's position in pink.
    assert!(output.shapes.iter().any(|c| matches!(
        &c.shape,
        egui::Shape::Rect(r) if r.fill == window::RECORDING && r.rect.height() == 10.0
            && r.rect.width() > 1.0
    )));
    run(&ctx, &mut s, plain(Key::Escape), true);
    assert!(!s.armed() && !s.click.requested(), "the metronome stops");
    let entries = s.take_entries();
    let takes = of(&entries, Kind::Take);
    assert_eq!(takes.len(), 2);
    assert!(takes.iter().all(|t| t.length == 1920 && t.tempo == 500_000));
    assert_eq!(ons(&takes[0]), [(480, 60)]);
    assert_eq!(ons(&takes[1]), [(0, 62)]);
    // Every key went into a phrase too, the count-in's included.
    let phrases = of(&entries, Kind::Phrase);
    let pitches: Vec<u8> = phrases.iter().flat_map(ons).map(|(_, p)| p).collect();
    assert_eq!(pitches, [67, 60, 62]);
    // Rec again counts in again.
    run(&ctx, &mut s, plain(Key::Space), true);
    assert!(s.click.requested() && s.click.origin().is_none());
}

#[test]
fn quantize_starts_take_notes_on_sixteenths_with_the_cc1_of_the_sweep() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, tap(Key::Q, Modifiers::CTRL).to_vec(), true);
    run(&ctx, &mut s, plain(Key::Space), true);
    assert!(s.recorder.started(), "Free starts at once");
    // 130 ms is 124.8 ticks; the sixteenth before is 120.
    rewind(&mut s, Duration::from_millis(130));
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(300));
    run(
        &ctx,
        &mut s,
        tap(Key::Space, Modifiers::SHIFT).to_vec(),
        true,
    );
    assert!(!s.armed());
    let entries = s.take_entries();
    let takes = of(&entries, Kind::Take);
    assert_eq!(takes.len(), 1);
    assert_eq!(ons(&takes[0]), [(120, 60)]);
    assert_eq!(takes[0].length, 1920);
    // The sweep ran while recording.
    assert!(takes[0].events.iter().any(|e| e.status == 0xb0));
    // As the day file holds them.
    let dir = scratch("history-from-a-take");
    let path = history::day_path(&dir, "2026-12-12");
    let _ = std::fs::remove_file(&path);
    for entry in &entries {
        history::append(&path, entry).unwrap();
    }
    let read = history::read(&path).unwrap();
    assert_eq!(read.len(), entries.len());
    for ((_, got), want) in read.iter().zip(&entries) {
        let shown = |e: &Entry| -> Vec<_> {
            let e = &e.events;
            e.iter()
                .map(|e| (e.tick, e.status, e.data.clone()))
                .collect()
        };
        assert_eq!(shown(got), shown(want));
        assert_eq!(
            (got.kind, got.length, &got.patch),
            (want.kind, want.length, &want.patch)
        );
    }
}

#[test]
fn shift_esc_drops_the_take_but_keeps_the_phrase_and_esc_alone_does_nothing() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, plain(Key::Escape), true);
    assert!(!s.armed());
    run(&ctx, &mut s, plain(Key::Space), true);
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(200));
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::SHIFT).to_vec(),
        true,
    );
    assert!(!s.armed());
    let entries = s.take_entries();
    assert!(of(&entries, Kind::Take).is_empty());
    assert_eq!(of(&entries, Kind::Phrase).len(), 1);
}

/// The center of the circle painted in `fill`.
fn circle(output: &egui::FullOutput, fill: egui::Color32) -> egui::Pos2 {
    output
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Circle(circle) if circle.fill == fill => Some(circle.center),
            _ => None,
        })
        .unwrap()
}

fn click(ctx: &egui::Context, s: &mut Session, at: egui::Pos2) -> egui::FullOutput {
    run(ctx, s, pointer(at, None), true);
    run(ctx, s, pointer(at, Some(true)), true);
    run(ctx, s, pointer(at, Some(false)), true)
}

#[test]
fn the_rec_and_stop_buttons_record_a_take() {
    let (ctx, mut s) = open();
    let output = run(&ctx, &mut s, vec![], true);
    let rec = circle(&output, window::REC_IDLE);
    click(&ctx, &mut s, rec);
    assert!(s.recorder.started());
    let output = run(&ctx, &mut s, vec![], true);
    // Stop's square turns black once it can be clicked.
    let stop = output
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.fill == egui::Color32::BLACK && r.rect.width() < 20.0 => {
                Some(r.rect.center())
            }
            _ => None,
        })
        .unwrap();
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(200));
    click(&ctx, &mut s, stop);
    assert!(!s.armed());
    assert_eq!(of(&s.take_entries(), Kind::Take).len(), 1);
}
