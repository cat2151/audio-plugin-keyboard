//! Velocity and modulation, keyed and clicked headless.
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
    assert_eq!(s.settings().velocity, Velocity::Fixed(100));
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
    let started = Instant::now();
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert!(s.sweep.is_some());
    rewind(&mut s, ms(1000));
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    // A second up the sweep, plus the milliseconds the frames really took.
    let up = s.cc1(s.clock.elapsed()).unwrap();
    let late = (started.elapsed().as_secs_f32() * 64.0).ceil() as u8;
    assert!((63..=64 + late).contains(&up), "{up}, {late} late");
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
    let (_, vel) = shown.iter().find(|(t, _)| t == "vel 80-127").unwrap();
    let listed = click(&ctx, &mut s, vel.center());
    let listed: Vec<String> = listed.into_iter().map(|(t, _)| t).collect();
    for label in Velocity::ALL.map(Velocity::label) {
        assert_eq!(
            listed.iter().filter(|t| **t == label).count(),
            1,
            "{label} in {listed:?}"
        );
    }
}

/// Clicks at `at`; returns the texts drawn the frame after.
fn click(ctx: &egui::Context, s: &mut Session, at: egui::Pos2) -> Vec<(String, egui::Rect)> {
    run(ctx, s, pointer(at, Some(true)), true);
    run(ctx, s, pointer(at, Some(false)), true);
    texts(&run(ctx, s, vec![], true))
}

/// Where `text` is drawn, the frame after `shown`.
fn at(shown: &[(String, egui::Rect)], text: &str) -> egui::Pos2 {
    let found = shown.iter().find(|(t, _)| t == text);
    found
        .unwrap_or_else(|| panic!("{text} not in {shown:?}"))
        .1
        .center()
}

/// The velocity of the Note On `z` sends.
fn z_velocity(ctx: &egui::Context, s: &mut Session) -> u8 {
    run(ctx, s, tap(Key::Z, Modifiers::NONE).to_vec(), true);
    let sent = words(s);
    assert_eq!(sent.len(), 2, "{sent:x?}");
    (sent[0] & 0x7f) as u8
}

#[test]
fn choosing_40_100_in_the_list_shows_it_at_once_and_the_next_press_plays_40() {
    let (ctx, mut s) = open();
    let shown = texts(&run(&ctx, &mut s, vec![], true));
    // The setting, before any press.
    let listed = click(&ctx, &mut s, at(&shown, "vel 80-127"));
    let shown = click(&ctx, &mut s, at(&listed, "40-100"));
    assert!(shown.iter().any(|(t, _)| t == "vel 40-100"), "{shown:?}");
    assert_eq!(s.settings().velocity, Velocity::Range40To100);
    assert_eq!(z_velocity(&ctx, &mut s), 40);
}

#[test]
fn choosing_the_current_velocity_closes_the_list_and_keeps_the_sweep() {
    let (ctx, mut s) = open();
    let shown = texts(&run(&ctx, &mut s, vec![], true));
    let listed = click(&ctx, &mut s, at(&shown, "vel 80-127"));
    let shown = click(&ctx, &mut s, at(&listed, "80-127"));
    assert!(!shown.iter().any(|(t, _)| t == "40-100"), "{shown:?}");
    assert!(shown.iter().any(|(t, _)| t == "vel 80-127"), "{shown:?}");
    assert_eq!(s.settings().velocity, Velocity::Range80To127);
    assert_eq!(z_velocity(&ctx, &mut s), 80);
}

#[test]
fn presses_up_the_sweep_keep_the_setting_on_vel() {
    let (ctx, mut s) = open();
    let mut played = vec![];
    for _ in 0..3 {
        played.push(z_velocity(&ctx, &mut s));
    }
    assert_eq!(played, [80, 86, 93]);
    let shown = texts(&run(&ctx, &mut s, vec![], true));
    assert!(shown.iter().any(|(t, _)| t == "vel 80-127"), "{shown:?}");
    assert!(!shown.iter().any(|(t, _)| t.contains("93")), "{shown:?}");
}

/// The velocity bar drawn in `output`, behind its `vel` text.
pub(super) fn velocity_bar(output: &egui::FullOutput) -> egui::Rect {
    let shown = texts(output);
    let (_, text) = (shown.iter())
        .find(|(t, _)| t.starts_with("vel "))
        .unwrap_or_else(|| panic!("no vel in {shown:?}"));
    (output.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.rect.size() == egui::vec2(120.0, 18.0) && r.rect.contains(text.center()) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no bar behind {text:?}"))
}

/// The x of each vertical line drawn across `bar` in `output`.
pub(super) fn bar_lines(output: &egui::FullOutput, bar: egui::Rect) -> Vec<f32> {
    (output.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::LineSegment { points: [a, b], .. }
                if a.x == b.x && a.y == bar.min.y && b.y == bar.max.y =>
            {
                Some(a.x)
            }
            _ => None,
        })
        .collect()
}

/// Where velocity `v` sits on `bar`: its left edge is 1, its right edge 127.
pub(super) fn bar_x(bar: egui::Rect, v: u8) -> f32 {
    bar.min.x + bar.width() * f32::from(v - 1) / 126.0
}

/// Presses at `from`, drags to `to` and releases there; returns the texts drawn while held.
fn drag(
    ctx: &egui::Context,
    s: &mut Session,
    from: egui::Pos2,
    to: egui::Pos2,
) -> Vec<(String, egui::Rect)> {
    run(ctx, s, pointer(from, Some(true)), true);
    run(ctx, s, vec![egui::Event::PointerMoved(to)], true);
    let held = texts(&run(ctx, s, vec![egui::Event::PointerMoved(to)], true));
    run(ctx, s, pointer(to, Some(false)), true);
    held
}

#[test]
fn dragging_the_velocity_bar_plays_the_next_press_at_that_velocity() {
    let (ctx, mut s) = open();
    let bar = velocity_bar(&run(&ctx, &mut s, vec![], true));
    // 24 of 120 points right of the middle: 1 + 84 / 120 * 126.
    let held = drag(
        &ctx,
        &mut s,
        bar.center(),
        bar.center() + egui::vec2(24.0, 0.0),
    );
    assert!(held.iter().any(|(t, _)| t == "vel 89"), "{held:?}");
    assert_eq!(s.settings().velocity, Velocity::Fixed(89));
    let shown = texts(&run(&ctx, &mut s, vec![], true));
    assert!(
        !shown.iter().any(|(t, _)| t == "40-100"),
        "a drag lists nothing"
    );
    assert_eq!(z_velocity(&ctx, &mut s), 89);
    assert_eq!(z_velocity(&ctx, &mut s), 89);
    // Past either end, that end's velocity.
    let far = egui::vec2(400.0, 0.0);
    drag(&ctx, &mut s, bar.center(), bar.center() - far);
    assert_eq!(s.settings().velocity, Velocity::Fixed(1));
    drag(&ctx, &mut s, bar.center(), bar.center() + far);
    assert_eq!(s.settings().velocity, Velocity::Fixed(127));
    assert_eq!(z_velocity(&ctx, &mut s), 127);
}

#[test]
fn a_click_on_the_velocity_bar_lists_the_choices_and_keeps_the_velocity() {
    let (ctx, mut s) = open();
    let bar = velocity_bar(&run(&ctx, &mut s, vec![], true));
    let listed = click(&ctx, &mut s, bar.center());
    assert_eq!(s.settings().velocity, Velocity::Range80To127);
    let shown = click(&ctx, &mut s, at(&listed, "40-100"));
    assert!(shown.iter().any(|(t, _)| t == "vel 40-100"), "{shown:?}");
    assert_eq!(z_velocity(&ctx, &mut s), 40);
}

#[test]
fn hovering_the_velocity_bar_shows_its_name_and_keys() {
    let (ctx, mut s) = open();
    let bar = velocity_bar(&run(&ctx, &mut s, vec![], true));
    run(&ctx, &mut s, pointer(bar.center(), None), true);
    let shown = (0..120).any(|_| {
        let texts = texts(&run(&ctx, &mut s, vec![], true));
        texts
            .iter()
            .any(|(t, _)| t == "Velocity  Ctrl+V / Ctrl+Shift+V")
    });
    assert!(shown);
}

#[test]
fn a_line_on_the_velocity_bar_marks_the_last_velocity_played() {
    let (ctx, mut s) = open();
    let output = run(&ctx, &mut s, vec![], true);
    let bar = velocity_bar(&output);
    assert!(bar_lines(&output, bar).is_empty(), "nothing played yet");
    for played in [80, 86] {
        assert_eq!(z_velocity(&ctx, &mut s), played);
        let output = run(&ctx, &mut s, vec![], true);
        assert_eq!(bar_lines(&output, bar), [bar_x(bar, played)]);
    }
}

#[test]
fn the_simple_view_shows_the_velocity_bar_inside_the_window() {
    let (ctx, mut s) = open_simple();
    let output = run(&ctx, &mut s, vec![], true);
    let bar = velocity_bar(&output);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, window_size(&ctx));
    assert!(window.contains_rect(bar), "{bar:?} out of {window:?}");
    // Nothing else on the top row overlaps it.
    let shown = texts(&output);
    let row: Vec<_> = (shown.iter())
        .filter(|(t, r)| !t.starts_with("vel ") && r.intersects(bar))
        .collect();
    assert!(row.is_empty(), "{row:?} over {bar:?}");
}
