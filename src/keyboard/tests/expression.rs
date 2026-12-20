//! Velocity, modulation and help, keyed and clicked headless.
use super::super::view::View;
use super::*;
use crate::{
    engine::keys::{Keys, cc1},
    recording::{Modulation, Velocity},
};
use std::time::{Duration, Instant};

fn ctrl(k: Key) -> Vec<egui::Event> {
    tap(k, Modifiers::CTRL).to_vec()
}

fn back(k: Key) -> Vec<egui::Event> {
    tap(k, Modifiers::CTRL | Modifiers::SHIFT).to_vec()
}

/// Moves the session's clock `by` into the past, as if that much time went by.
fn rewind(s: &mut Session, by: Duration) {
    s.clock = s.clock.checked_sub(by).unwrap();
}

/// The CC1 words the audio thread takes from the session's modulation at each of `times`.
fn sent_cc1(s: &Session, keys: &mut Keys, times: &[Instant]) -> Vec<u32> {
    let (lane, sweep, modulation) = s.modulation();
    assert_eq!(lane, 0);
    keys.modulate(sweep, modulation);
    let mut sent = vec![];
    for &now in times {
        let mut out = [0u32; 4];
        let count = keys.take(now, &mut out);
        sent.extend_from_slice(&out[..count]);
    }
    sent
}

#[test]
fn velocity_100_plays_every_press_at_100() {
    let (ctx, mut s) = open();
    // From 80-127 to the first choice.
    run(&ctx, &mut s, ctrl(Key::V), true);
    assert_eq!(s.settings().velocity, Velocity::V100);
    for _ in 0..3 {
        run(&ctx, &mut s, tap(Key::Z, Modifiers::NONE).to_vec(), true);
        assert_eq!(words(&mut s), [word(60, 100), word(60, 0)]);
    }
}

#[test]
fn velocity_40_100_rises_over_eight_presses_then_falls() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, back(Key::V), true);
    assert_eq!(s.settings().velocity, Velocity::Range40To100);
    let mut velocities = vec![];
    for _ in 0..10 {
        run(&ctx, &mut s, tap(Key::Z, Modifiers::NONE).to_vec(), true);
        let on = words(&mut s)[0];
        velocities.push((on & 0x7f) as u8);
    }
    assert_eq!(velocities[0], 40);
    assert_eq!(velocities[7], 100);
    assert!(
        velocities[..8].windows(2).all(|w| w[0] < w[1]),
        "{velocities:?}"
    );
    assert!(
        velocities[8..].windows(2).all(|w| w[0] > w[1]),
        "{velocities:?}"
    );
    assert!(velocities[9] < 100, "{velocities:?}");
}

#[test]
fn modulation_127_sends_cc1_127_once() {
    let (ctx, mut s) = open();
    // From the sweep back to 127.
    run(&ctx, &mut s, back(Key::W), true);
    assert_eq!(s.settings().modulation, Modulation::Fixed(127));
    let now = Instant::now();
    let times: Vec<_> = (0..5)
        .map(|n| now + Duration::from_millis(n * 700))
        .collect();
    let mut keys = Keys::default();
    assert_eq!(sent_cc1(&s, &mut keys, &times), [cc1(127)]);
    run(&ctx, &mut s, vec![], true);
    assert!(sent_cc1(&s, &mut keys, &times).is_empty());
    // Off sends nothing.
    run(&ctx, &mut s, ctrl(Key::W), true);
    run(&ctx, &mut s, ctrl(Key::W), true);
    assert_eq!(s.settings().modulation, Modulation::Off);
    assert!(sent_cc1(&s, &mut Keys::default(), &times).is_empty());
    assert!(words(&mut s).is_empty());
}

#[test]
fn the_cc1_sweep_waits_at_its_start_until_the_keys_are_recorded() {
    let (ctx, mut s) = open();
    assert_eq!(s.settings().modulation, Modulation::Sweep);
    let ms = Duration::from_millis;
    rewind(&mut s, ms(1000));
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.sweep, None);
    assert_eq!(s.cc1(s.clock.elapsed()), Some(0));
    assert_eq!(
        sent_cc1(&s, &mut Keys::default(), &[Instant::now()]),
        [cc1(0)]
    );
    // A key starts a phrase, and the sweep with it.
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert!(s.sweep.is_some());
    rewind(&mut s, ms(1000));
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    // A second up the sweep, plus the milliseconds the frames really took.
    let up = s.cc1(s.clock.elapsed()).unwrap();
    assert!((63..=66).contains(&up), "{up}");
    // Silence ends the phrase, and the sweep waits at its start again.
    rewind(&mut s, ms(1000));
    run(&ctx, &mut s, vec![], true);
    assert!(s.sweep.is_some());
    rewind(&mut s, ms(1500));
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.sweep, None);
    assert_eq!(s.cc1(s.clock.elapsed()), Some(0));
    // The phrase keeps the CC1 the key was played under.
    let entries = s.take_entries();
    let cc1: Vec<u8> = (entries[0].events.iter())
        .filter(|e| e.status == 0xb0)
        .map(|e| e.data[1])
        .collect();
    assert_eq!(cc1.first(), Some(&0));
    assert!(cc1.windows(2).all(|w| w[0] < w[1]), "{cc1:?}");
    assert!((60..=up).contains(cc1.last().unwrap()), "{cc1:?}");
}

#[test]
fn simple_sends_no_cc1_and_keeps_the_full_choice() {
    let (ctx, mut s) = open_simple();
    assert_eq!(s.settings().modulation, Modulation::Sweep);
    let ms = Duration::from_millis;
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    rewind(&mut s, ms(1000));
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert_eq!(s.cc1(s.clock.elapsed()), None);
    let now = Instant::now();
    let times: Vec<_> = (0..5).map(|n| now + ms(n * 700)).collect();
    assert!(sent_cc1(&s, &mut Keys::default(), &times).is_empty());
    // Ctrl+W reaches no modulation either.
    run(&ctx, &mut s, ctrl(Key::W), true);
    run(&ctx, &mut s, back(Key::W), true);
    assert_eq!(s.settings().modulation, Modulation::Sweep);
    // The phrase in the history has no CC1 either.
    rewind(&mut s, ms(2500));
    run(&ctx, &mut s, vec![], true);
    let entries = s.take_entries();
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].events.iter().any(|e| e.status == 0xb0));
    // The Full view sends its sweep again.
    s.view = crate::keyboard::view::View::Full;
    run(&ctx, &mut s, vec![], true);
    assert_eq!(
        sent_cc1(&s, &mut Keys::default(), &[Instant::now()]),
        [cc1(0)]
    );
}

#[test]
fn clicking_vel_lists_the_four_velocities_and_mod_shows_the_cc1() {
    let (ctx, mut s) = open();
    s.settings_mut().modulation = Modulation::Fixed(127);
    let output = run(&ctx, &mut s, vec![], true);
    let shown = texts(&output);
    assert!(shown.iter().any(|(t, _)| t == "mod 127"), "{shown:?}");
    let (_, vel) = shown.iter().find(|(t, _)| t == "vel   -").unwrap();
    run(&ctx, &mut s, pointer(vel.center(), Some(true)), true);
    run(&ctx, &mut s, pointer(vel.center(), Some(false)), true);
    let output = run(&ctx, &mut s, vec![], true);
    let listed: Vec<String> = texts(&output).into_iter().map(|(t, _)| t).collect();
    for label in Velocity::ALL.map(Velocity::label) {
        assert_eq!(
            listed.iter().filter(|t| *t == label).count(),
            1,
            "{label} in {listed:?}"
        );
    }
}

#[test]
fn f1_and_question_mark_open_the_help_without_sounding() {
    let (ctx, mut s) = open();
    assert!(!s.help.open);
    run(&ctx, &mut s, tap(Key::F1, Modifiers::NONE).to_vec(), true);
    assert!(s.help.open);
    s.help.open = false;
    // `?` comes as Shift and the slash key, a pad's.
    let question = |pressed| egui::Event::Key {
        key: Key::Questionmark,
        physical_key: Some(Key::Slash),
        pressed,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    };
    run(&ctx, &mut s, vec![question(true), question(false)], true);
    assert!(s.help.open);
    assert!(words(&mut s).is_empty());
}

/// The texts the help body draws in `view`.
fn help_texts(view: View) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| super::super::help::body(ui, view));
    });
    output.textures_delta.clear();
    texts(&output).into_iter().map(|(t, _)| t).collect()
}

#[test]
fn the_help_lists_this_apps_keys_only() {
    let listed = help_texts(View::Full);
    for shown in ["Ctrl+V", "Velocity", "Ctrl+W", "Modulation", "History"] {
        assert!(listed.iter().any(|t| t == shown), "{shown} in {listed:?}");
    }
    // The editor's song and Capture keys are not this app's.
    for gone in ["pattern化", "履歴を全削除", "Ctrl+Shift+Delete", "Capture"] {
        assert!(!listed.iter().any(|t| t == gone), "{gone} in {listed:?}");
    }
}

/// The texts of the keyboard's section, before the settings heading; History also has Space.
fn keyboard_help(view: View) -> Vec<String> {
    let mut texts = help_texts(view);
    let row = texts.iter().position(|t| t == "項目選択").unwrap();
    let heading = texts[..row].iter().rposition(|t| t == "設定").unwrap();
    texts.truncate(heading);
    texts
}

#[test]
fn the_help_lists_only_the_keys_that_work_in_the_view() {
    let simple = keyboard_help(View::Simple);
    let full = keyboard_help(View::Full);
    for key in [
        "Space",
        "Shift+Space",
        "Ctrl+E",
        "← → / Ctrl+P",
        "Ctrl+W",
        "Shift+Esc",
    ] {
        assert!(!simple.iter().any(|t| t == key), "{key} in {simple:?}");
        assert!(full.iter().any(|t| t == key), "{key} not in {full:?}");
    }
    assert!(simple.iter().any(|t| t == "F3"), "F3 not in {simple:?}");
    assert!(!full.iter().any(|t| t == "F3"), "F3 in {full:?}");
    for (texts, key, other) in [(&simple, "Space / F2", "F2"), (&full, "F2", "Space / F2")] {
        let at = texts.iter().position(|t| t == key);
        let at = at.unwrap_or_else(|| panic!("{key} not in {texts:?}"));
        assert_eq!(texts[at + 1], "Random patch");
        assert!(!texts.iter().any(|t| t == other), "{other} in {texts:?}");
    }
    for key in ["Ctrl+T", "Ctrl+Shift+P"] {
        assert!(simple.iter().any(|t| t == key), "{key} not in {simple:?}");
        assert!(full.iter().any(|t| t == key), "{key} not in {full:?}");
    }
    // The settings and History sections are the same in both views.
    let rest = |view| {
        let mut texts = help_texts(view);
        texts.drain(..keyboard_help(view).len());
        texts
    };
    assert_eq!(rest(View::Simple), rest(View::Full));
}

#[test]
fn f3_does_nothing_on_the_keyboard() {
    let (ctx, mut s) = open();
    s.take_sent();
    let rects = |output: &egui::FullOutput| {
        (output.shapes.iter())
            .filter(|c| matches!(c.shape, egui::Shape::Rect(_)))
            .count()
    };
    let before = rects(&run(&ctx, &mut s, vec![], true));
    for event in tap(Key::F3, Modifiers::NONE) {
        let drawn = rects(&run(&ctx, &mut s, vec![event], true));
        assert_eq!(drawn, before);
        assert!(s.take_sent().is_empty());
    }
    assert!(!s.help.open);
    assert!(s.take_browse().is_none());
}
