//! The oscilloscope, Lissajous and spectrum panes, opened from the settings and drawn headless.
use super::dock::{click, group};
use super::*;
use crate::keyboard::setup::Item;
use std::time::{Duration, Instant};

fn enter() -> Vec<egui::Event> {
    tap(Key::Enter, Modifiers::NONE).to_vec()
}

/// The settings open with the keys, on `item`.
fn settings_on(ctx: &egui::Context, s: &mut Session, item: Item) {
    crate::keyboard::dock::open(s, Pane::Settings, true);
    run(ctx, s, vec![], true);
    s.item = item;
    assert_eq!(s.dock.focused(), Some(Pane::Settings));
}

#[test]
fn enter_on_a_row_of_the_settings_opens_its_pane_and_again_closes_it() {
    for (item, pane) in [
        (Item::Spectrum, Pane::Spectrum),
        (Item::Lissajous, Pane::Lissajous),
        (Item::Oscilloscope, Pane::Oscilloscope),
    ] {
        let (ctx, mut s) = open();
        settings_on(&ctx, &mut s, item);
        assert!(!s.analyzing());
        run(&ctx, &mut s, enter(), true);
        assert!(s.dock.has(pane), "{pane:?}");
        assert!(s.analyzing());
        // The keys stay on the settings, so Enter again closes it.
        assert_eq!(s.dock.focused(), Some(Pane::Settings));
        run(&ctx, &mut s, vec![], true);
        let (keyboard, right) = (group(&s, Pane::Keyboard), group(&s, pane));
        assert!(right.left() >= keyboard.right(), "{keyboard:?} {right:?}");
        run(&ctx, &mut s, enter(), true);
        assert!(!s.dock.has(pane), "{pane:?}");
        assert!(!s.analyzing());
    }
}

#[test]
fn a_click_on_a_row_of_the_settings_opens_its_pane() {
    let (ctx, mut s) = open();
    settings_on(&ctx, &mut s, Item::Range);
    let output = run(&ctx, &mut s, vec![], true);
    let (_, row) = (texts(&output).into_iter())
        .find(|(text, _)| text == "スペクトラムアナライザ")
        .unwrap();
    click(&ctx, &mut s, row.center());
    assert!(s.dock.has(Pane::Spectrum));
    assert_eq!(s.item, Item::Spectrum);
}

#[test]
fn the_keys_play_the_pads_while_an_analysis_pane_has_them() {
    let (ctx, mut s) = open();
    settings_on(&ctx, &mut s, Item::Lissajous);
    run(&ctx, &mut s, enter(), true);
    run(&ctx, &mut s, vec![], true);
    let pane = group(&s, Pane::Lissajous);
    click(&ctx, &mut s, pane.center());
    assert_eq!(s.dock.focused(), Some(Pane::Lissajous));
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert_eq!(words(&mut s), [word(60, 80), word(60, 0)]);
}

/// Every line painted with at least `points` points.
fn lines(output: &egui::FullOutput, points: usize) -> usize {
    (output.shapes.iter())
        .filter(|c| matches!(&c.shape, egui::Shape::Path(p) if p.points.len() >= points))
        .count()
}

#[test]
fn the_open_panes_draw_what_the_analysis_shows_and_keep_drawing() {
    let (ctx, mut s) = open();
    settings_on(&ctx, &mut s, Item::Spectrum);
    run(&ctx, &mut s, enter(), true);
    for item in [Item::Lissajous, Item::Oscilloscope] {
        s.item = item;
        run(&ctx, &mut s, enter(), true);
    }
    let output = run(&ctx, &mut s, vec![], true);
    assert_eq!(lines(&output, 10), 0, "nothing analyzed yet");
    let repaint = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(repaint <= Duration::from_millis(50), "{repaint:?}");
    let (mut capture, scope) = crate::scope::Scope::start(48_000).unwrap();
    let sine: Vec<f32> = (0..crate::spectrum::FFT_SIZE)
        .map(|i| (i as f32 * std::f32::consts::TAU * 440.0 / 48_000.0).sin() * 0.5)
        .collect();
    capture.record(&sine, 1, &[crate::seq::note_on(0, 69, 100)]);
    let deadline = Instant::now() + Duration::from_secs(2);
    while scope.spectrum().is_none() || scope.lissajous().is_none() || scope.display().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    s.see_analysis(Some(&scope));
    let output = run(&ctx, &mut s, vec![], true);
    // The spectrum's L and R, the Lissajous trace, and the oscilloscope's L and R.
    assert_eq!(lines(&output, 10), 5);
}
