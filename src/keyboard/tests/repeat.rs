//! The Simple view's repeat: the last phrase repeats as it was played, without tempo or measure.
use super::float::click_text;
use super::*;
use crate::engine::phrase::Command;
use std::time::Duration;

/// The silence that ends a phrase, and a little more.
const SILENCE: Duration = Duration::from_millis(2100);

fn rewind(s: &mut Session, by: Duration) {
    s.clock = s.clock.checked_sub(by).unwrap();
}

/// Plays `k` for `held`.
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

fn checkbox(ctx: &egui::Context, s: &mut Session) {
    click_text(ctx, s, "repeat", egui::PointerButton::Primary);
}

/// The Simple view with its keys on the pads.
fn simple() -> (egui::Context, Session) {
    let (ctx, mut s) = open_simple();
    focus_keyboard(&ctx, &mut s);
    s.take_sent();
    (ctx, s)
}

/// The pitch, velocity and length of the one note a repeat plays, and its lap.
fn one_note(command: &Command) -> (u8, Duration, Duration) {
    let Command::Play { length, notes, .. } = command else {
        panic!("{command:?}");
    };
    let [(on, pitch, velocity), (off, _, 0)] = notes.as_slice() else {
        panic!("{notes:?}");
    };
    assert!(*velocity > 0 && on.is_zero(), "{notes:?}");
    (*pitch, *off - *on, *length)
}

#[test]
fn the_phrase_played_repeats_once_silence_ends_it_at_its_own_length() {
    let (ctx, mut s) = simple();
    checkbox(&ctx, &mut s);
    assert!(s.repeat);
    assert!(commands(&mut s).is_empty(), "nothing played yet");
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(300));
    assert!(commands(&mut s).is_empty(), "the phrase goes on");
    pass(&ctx, &mut s, SILENCE);
    let sent = commands(&mut s);
    let [(0, play)] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    let (pitch, held, lap) = one_note(play);
    assert_eq!(pitch, 60);
    assert!(held >= Duration::from_millis(300), "{held:?}");
    // No measure: the last release and a short rest.
    assert_eq!(lap, held + Duration::from_millis(500));
}

#[test]
fn a_key_stops_the_repeat_and_its_phrase_repeats_in_its_place() {
    let (ctx, mut s) = simple();
    checkbox(&ctx, &mut s);
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(100));
    pass(&ctx, &mut s, SILENCE);
    commands(&mut s);
    // The next phrase is heard alone.
    run(&ctx, &mut s, vec![press(Key::X)], true);
    assert_eq!(commands(&mut s), [(0, Command::Stop)]);
    rewind(&mut s, Duration::from_millis(100));
    run(&ctx, &mut s, vec![release(Key::X)], true);
    assert!(commands(&mut s).is_empty());
    pass(&ctx, &mut s, SILENCE);
    let sent = commands(&mut s);
    let [(0, play)] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(one_note(play).0, 62);
}

#[test]
fn checking_repeat_plays_the_last_phrase_and_unchecking_stops_it() {
    let (ctx, mut s) = simple();
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(100));
    pass(&ctx, &mut s, SILENCE);
    assert!(commands(&mut s).is_empty(), "repeat is off");
    checkbox(&ctx, &mut s);
    let sent = commands(&mut s);
    assert!(
        matches!(sent.as_slice(), [(0, Command::Play { .. })]),
        "{sent:?}"
    );
    // Space's random patch arrives as any patch does; the repeat goes on.
    s.set_patch(0, super::macros::surge());
    run(&ctx, &mut s, vec![], true);
    assert!(commands(&mut s).is_empty());
    checkbox(&ctx, &mut s);
    assert!(!s.repeat);
    assert_eq!(commands(&mut s), [(0, Command::Stop)]);
}

#[test]
fn checking_repeat_while_playing_waits_for_the_phrase_to_end() {
    let (ctx, mut s) = simple();
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(100));
    pass(&ctx, &mut s, SILENCE);
    run(&ctx, &mut s, vec![press(Key::X)], true);
    checkbox(&ctx, &mut s);
    assert!(commands(&mut s).is_empty(), "not the phrase before");
    run(&ctx, &mut s, vec![release(Key::X)], true);
    pass(&ctx, &mut s, SILENCE);
    let sent = commands(&mut s);
    let [(0, play)] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(one_note(play).0, 62);
}

#[test]
fn the_full_view_has_no_repeat_and_going_there_stops_it() {
    let (ctx, mut s) = simple();
    checkbox(&ctx, &mut s);
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(100));
    pass(&ctx, &mut s, SILENCE);
    commands(&mut s);
    click_text(&ctx, &mut s, "☰", egui::PointerButton::Primary);
    click_text(
        &ctx,
        &mut s,
        crate::i18n::t(crate::keyboard::window::FULL),
        egui::PointerButton::Primary,
    );
    assert!(!s.repeat);
    assert!(commands(&mut s).contains(&(0, Command::Stop)));
    let output = run(&ctx, &mut s, vec![], true);
    assert!(!texts(&output).iter().any(|(t, _)| t == "repeat"));
}

/// The rest bar's center, where its value is written.
fn rest_bar(ctx: &egui::Context, s: &mut Session) -> egui::Pos2 {
    let output = run(ctx, s, vec![], true);
    let label = format!("{} ms", s.rest);
    let texts = texts(&output);
    let (_, at) = (texts.iter())
        .find(|(t, _)| *t == label)
        .unwrap_or_else(|| panic!("{label:?} is not drawn in {texts:?}"));
    at.center()
}

fn button(at: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn dragging_the_rest_bar_sets_the_rest_and_the_repeat_starts_again_with_it() {
    let (ctx, mut s) = simple();
    checkbox(&ctx, &mut s);
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(300));
    pass(&ctx, &mut s, SILENCE);
    let sent = commands(&mut s);
    let held = one_note(&sent[0].1).1;
    let at = rest_bar(&ctx, &mut s);
    // A click alone keeps it.
    run(&ctx, &mut s, vec![egui::Event::PointerMoved(at)], true);
    run(&ctx, &mut s, vec![button(at, true)], true);
    run(&ctx, &mut s, vec![button(at, false)], true);
    assert_eq!(s.rest, 500);
    assert!(commands(&mut s).is_empty());
    // 30 of 120 points: a quarter of 2000 ms.
    run(&ctx, &mut s, vec![button(at, true)], true);
    let to = at + egui::vec2(30.0, 0.0);
    run(&ctx, &mut s, vec![egui::Event::PointerMoved(to)], true);
    run(&ctx, &mut s, vec![egui::Event::PointerMoved(to)], true);
    assert_eq!(s.rest, 1000);
    assert!(
        commands(&mut s).is_empty(),
        "the repeat waits for the release"
    );
    run(&ctx, &mut s, vec![button(to, false)], true);
    let sent = commands(&mut s);
    let [(0, Command::Stop), (0, play)] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(one_note(play).2, held + Duration::from_millis(1000));
    // The bar ends at its width.
    let at = rest_bar(&ctx, &mut s);
    run(&ctx, &mut s, vec![egui::Event::PointerMoved(at)], true);
    run(&ctx, &mut s, vec![button(at, true)], true);
    let far = at + egui::vec2(400.0, 0.0);
    run(&ctx, &mut s, vec![egui::Event::PointerMoved(far)], true);
    run(&ctx, &mut s, vec![button(far, false)], true);
    assert_eq!(s.rest, 2000);
}

#[test]
fn ctrl_e_switches_the_repeat_in_the_simple_view() {
    let (ctx, mut s) = simple();
    hold(&ctx, &mut s, Key::Z, Duration::from_millis(100));
    pass(&ctx, &mut s, SILENCE);
    run(&ctx, &mut s, tap(Key::E, Modifiers::CTRL).to_vec(), true);
    assert!(s.repeat && !s.phrase_loop);
    let sent = commands(&mut s);
    assert!(
        matches!(sent.as_slice(), [(0, Command::Play { .. })]),
        "{sent:?}"
    );
    run(&ctx, &mut s, tap(Key::E, Modifiers::CTRL).to_vec(), true);
    assert!(!s.repeat);
    assert_eq!(commands(&mut s), [(0, Command::Stop)]);
    // The palette lists it as its key.
    super::palette::choose(&ctx, &mut s, "repeat");
    run(&ctx, &mut s, vec![], true);
    assert!(s.repeat);
}
