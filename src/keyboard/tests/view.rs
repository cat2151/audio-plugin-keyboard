//! The Simple and Full views: what the keyboard pane shows and what its keys reach.
use super::float::click_text;
use super::palette::choose;
use super::*;
use crate::{
    engine::phrase::Command,
    history::Kind,
    i18n::t,
    keyboard::{phrase::moving, view::View, window::FULL},
    workspace::{self, tests::scratch},
};
use std::time::Duration;

/// Clicks the ☰ menu's view row.
fn toggle_view(ctx: &egui::Context, s: &mut Session) {
    click_text(ctx, s, "☰", egui::PointerButton::Primary);
    click_text(ctx, s, t(FULL), egui::PointerButton::Primary);
}

fn drawn(ctx: &egui::Context, s: &mut Session) -> Vec<String> {
    let output = run(ctx, s, vec![], true);
    texts(&output).into_iter().map(|(t, _)| t).collect()
}

#[test]
fn a_new_keyboard_is_simple() {
    let (_, s) = open_simple();
    assert_eq!(s.view, View::Simple);
    // As the app starts without a status file.
    let mut r = Session::new(|_| false);
    r.restore(None, None);
    assert_eq!(r.view, View::Simple);
}

#[test]
fn simple_reaches_no_take_loop_or_other_container_until_full() {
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
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!((s.containers(), s.selected()), (2, 1));
    toggle_view(&ctx, &mut s);
    assert_eq!(s.view, View::Simple);

    for (k, modifiers) in [
        (Key::Space, Modifiers::NONE),
        (Key::ArrowLeft, Modifiers::NONE),
        (Key::ArrowRight, Modifiers::NONE),
        (Key::P, Modifiers::CTRL),
        (Key::E, Modifiers::CTRL),
        (Key::Enter, Modifiers::CTRL),
        (Key::N, Modifiers::CTRL | Modifiers::SHIFT),
    ] {
        run(&ctx, &mut s, tap(k, modifiers).to_vec(), true);
        run(&ctx, &mut s, vec![], true);
        assert!(!s.armed(), "{k:?} {modifiers:?} armed a take");
        assert_eq!(s.selected(), 1, "{k:?} {modifiers:?} changed the container");
        assert!(!moving(&s) && !s.phrase_loop, "{k:?} {modifiers:?}");
        assert!(
            s.new_sound.is_none(),
            "{k:?} {modifiers:?} asked for a container"
        );
    }
    // Ctrl+Shift+N is not Ctrl+Shift+N(ote base) either.
    assert_eq!(s.settings().note_base, 60);

    toggle_view(&ctx, &mut s);
    assert_eq!(s.view, View::Full);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowLeft, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(s.selected(), 0);
    run(
        &ctx,
        &mut s,
        tap(Key::Space, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(s.armed());
}

#[test]
fn simple_hides_the_recording_loop_container_and_mod_controls() {
    let (ctx, mut s) = open();
    let full = drawn(&ctx, &mut s);
    for text in ["to song", "Init Saw", "Rnd: all", "☰"] {
        assert!(full.contains(&text.to_owned()), "{text} in {full:?}");
    }
    assert!(full.iter().any(|t| t.starts_with("mod")), "{full:?}");
    toggle_view(&ctx, &mut s);
    let simple = drawn(&ctx, &mut s);
    for text in ["to song", "Init Saw"] {
        assert!(!simple.contains(&text.to_owned()), "{text} in {simple:?}");
    }
    assert!(!simple.iter().any(|t| t.starts_with("mod")), "{simple:?}");
    assert!(simple.iter().any(|t| t.starts_with("vel")), "{simple:?}");
    assert!(simple.contains(&"Rnd: all".to_owned()) && simple.contains(&"☰".to_owned()));
}

/// The ids of the candidates the main window's palette lists.
fn listed(s: &Session) -> Vec<&'static str> {
    let commands = crate::keyboard::palette::commands(s, crate::keyboard::dock::Host::Main);
    commands.iter().map(|c| c.id()).collect()
}

/// The candidates of takes, Loops and other containers; Full lists them all with two containers.
const REACHED: [&str; 6] = [
    "record",
    "new-container",
    "phrase-loop",
    "next-container",
    "previous-container",
    "simple-view",
];

#[test]
fn the_palette_lists_only_what_the_view_reaches_and_switches_it() {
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
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(s.containers(), 2);
    let full = listed(&s);
    for id in REACHED {
        assert!(full.contains(&id), "{id} is not listed in Full: {full:?}");
    }
    assert!(!full.contains(&"full-view"));
    choose(&ctx, &mut s, "simple view");
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.view, View::Simple);
    let simple = listed(&s);
    for id in REACHED {
        assert!(!simple.contains(&id), "{id} is listed in Simple");
    }
    assert!(simple.contains(&"full-view") && simple.contains(&"random-patch"));
    choose(&ctx, &mut s, "full view");
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.view, View::Full);
}

#[test]
fn going_simple_ends_the_take_as_stop_does() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::Space, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(s.recorder.started(), "Free starts at once");
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    s.clock = s.clock.checked_sub(Duration::from_millis(300)).unwrap();
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    toggle_view(&ctx, &mut s);
    assert!(!s.armed());
    let takes = s
        .take_entries()
        .into_iter()
        .filter(|e| e.kind == Kind::Take);
    assert_eq!(takes.count(), 1);
}

#[test]
fn going_simple_stops_the_phrase_loop() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, tap(Key::E, Modifiers::CTRL).to_vec(), true);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    s.clock = s.clock.checked_sub(Duration::from_millis(2100)).unwrap();
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert!(s.looping());
    s.take_sent();
    toggle_view(&ctx, &mut s);
    assert!(!moving(&s) && !s.phrase_loop);
    assert!(
        s.take_sent().contains(&(0, Sent::Phrase(Command::Stop))),
        "the Loop's notes are released"
    );
}

#[test]
fn the_view_is_saved_and_a_status_without_it_opens_simple() {
    let dir = scratch("view-saved");
    let (ctx, mut s) = open_simple();
    toggle_view(&ctx, &mut s);
    Autosave::new(dir.clone()).follow(&mut s, true);
    let path = workspace::status_path(&dir);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"view\": \"Full\""), "{text}");
    let mut r = Session::new(|_| false);
    r.restore(None, workspace::read_json(&path));
    assert_eq!(r.view, View::Full);

    // An older file: the view is missing, the rest is kept.
    let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json.as_object_mut().unwrap().remove("view");
    json["phrase_loop"] = true.into();
    std::fs::write(&path, json.to_string()).unwrap();
    let mut r = Session::new(|_| false);
    r.restore(None, workspace::read_json(&path));
    assert_eq!(r.view, View::Simple);
    assert_eq!(r.settings(), s.settings());
    // Simple has no switch to stop a Loop with.
    assert!(!r.phrase_loop);
}
