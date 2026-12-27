//! The Simple view's arpeggio: its pane turns it on, the keys choose its notes, and the settings
//! change it while it plays.
use super::dock::{click, crosses, group};
use super::float::click_text;
use super::layout_file::{directory, kept};
use super::*;
use crate::{
    engine::arpeggio::{Command, Steps},
    i18n::t,
    keyboard::{dock::TAB_BAR, view::View},
};

const NONE: Modifiers = Modifiers::NONE;
const WITH_ARPEGGIO: [Pane; 3] = [Pane::Chain, Pane::Keyboard, Pane::Arpeggio];

/// The Simple view in `Triad` with the keys on the pads.
fn triads() -> (egui::Context, Session) {
    let (ctx, mut s) = open_simple();
    s.settings_mut().mode = Mode::Triad;
    focus_keyboard(&ctx, &mut s);
    s.take_sent();
    (ctx, s)
}

/// The same with the arpeggio on.
fn on() -> (egui::Context, Session) {
    let (ctx, mut s) = triads();
    button(&ctx, &mut s);
    assert!(s.dock.has(Pane::Arpeggio));
    assert!(s.take_sent().is_empty());
    (ctx, s)
}

/// Clicks the button on the keyboard pane; the pane's tab has the same name.
fn button(ctx: &egui::Context, s: &mut Session) {
    let output = run(ctx, s, vec![], true);
    let keyboard = group(s, Pane::Keyboard);
    let texts = texts(&output);
    let at = (texts.iter()).find(|(text, at)| {
        text == t("pane_arpeggio")
            && keyboard.contains(at.center())
            && at.top() > keyboard.top() + TAB_BAR
    });
    click(ctx, s, at.expect("the button").1.center());
    run(ctx, s, vec![], true);
}

/// Clicks `text` in the arpeggio's pane.
fn set(ctx: &egui::Context, s: &mut Session, text: &str) {
    let output = run(ctx, s, vec![], true);
    let pane = group(s, Pane::Arpeggio);
    let texts = texts(&output);
    let at = texts
        .iter()
        .find(|(drawn, at)| drawn == text && pane.contains(at.center()));
    let at = at.unwrap_or_else(|| panic!("{text:?} in {texts:?}"));
    click(ctx, s, at.1.center());
}

fn down(ctx: &egui::Context, s: &mut Session, k: Key) {
    run(ctx, s, vec![press(k)], true);
}

fn up(ctx: &egui::Context, s: &mut Session, k: Key) {
    run(ctx, s, vec![release(k)], true);
}

/// What was sent since the last call, which is nothing but the arpeggio's, on container 0.
fn commands(s: &mut Session) -> Vec<Command> {
    (s.take_sent().into_iter())
        .map(|sent| match sent {
            (0, Sent::Arpeggio(command)) => command,
            other => panic!("{other:?}"),
        })
        .collect()
}

/// The pitches of the one lap sent since the last call.
fn lap(s: &mut Session) -> Vec<u8> {
    let sent = commands(s);
    let [Command::Play { steps, .. }] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    steps.iter().map(|&(pitch, _)| pitch).collect()
}

fn stopped(s: &mut Session) {
    assert_eq!(commands(s), [Command::Stop]);
}

/// Whether a tap of Z plays its triad as the pads do without the arpeggio.
fn plays_chords(ctx: &egui::Context, s: &mut Session) -> bool {
    s.take_sent();
    run(ctx, s, tap(Key::Z, NONE).to_vec(), true);
    let sent = s.take_sent();
    sent.len() == 6 && sent.iter().all(|(_, w)| matches!(w, Sent::Word(_)))
}

#[test]
fn the_button_opens_the_pane_and_the_keys_play_one_note_at_a_time_until_it_closes() {
    let (ctx, mut s) = triads();
    let pad = s.pad_rect(Z).unwrap().size();
    button(&ctx, &mut s);
    assert_eq!(s.dock.panes(), WITH_ARPEGGIO);
    assert!(group(&s, Pane::Keyboard).bottom() <= group(&s, Pane::Arpeggio).top());
    assert_eq!(s.pad_rect(Z).unwrap().size(), pad);
    down(&ctx, &mut s, Key::Z);
    let steps: Steps = [48, 52, 55, 60, 64, 67].map(|p| (p, 80)).to_vec();
    let (ms, chord) = (125, None);
    assert_eq!(commands(&mut s), [Command::Play { steps, ms, chord }]);
    run(&ctx, &mut s, vec![], true);
    assert!(commands(&mut s).is_empty(), "sent once");
    up(&ctx, &mut s, Key::Z);
    stopped(&mut s);
    button(&ctx, &mut s);
    assert_eq!(s.dock.panes(), DEFAULT);
    assert!(plays_chords(&ctx, &mut s));
}

#[test]
fn ctrl_a_switches_it_and_releases_the_key_held() {
    let (ctx, mut s) = triads();
    let toggle = tap(Key::A, Modifiers::CTRL).to_vec();
    down(&ctx, &mut s, Key::Z);
    s.take_sent();
    // A key of the same frame is already the arpeggio's.
    run(
        &ctx,
        &mut s,
        [toggle.clone(), vec![press(Key::X)]].concat(),
        true,
    );
    let sent = s.take_sent();
    let released = [48, 52, 55].map(|p| (0, Sent::Word(word(p, 0))));
    assert_eq!(sent[..3], released);
    assert!(
        matches!(&sent[3..], [(0, Sent::Arpeggio(Command::Play { .. }))]),
        "{sent:?}"
    );
    run(&ctx, &mut s, toggle.clone(), true);
    stopped(&mut s);
    assert!(s.recorder.held_pads().next().is_none());
    up(&ctx, &mut s, Key::X);
    up(&ctx, &mut s, Key::Z);
    assert!(commands(&mut s).is_empty());
    // The settings pane shares the window keys; the Full view has no arpeggio.
    crate::keyboard::dock::open(&mut s, Pane::Settings, true);
    run(&ctx, &mut s, toggle.clone(), true);
    assert!(s.dock.has(Pane::Arpeggio));
    run(&ctx, &mut s, toggle.clone(), true);
    s.view = View::Full;
    run(&ctx, &mut s, toggle, true);
    assert!(!s.dock.has(Pane::Arpeggio));
}

#[test]
fn closing_the_tab_or_going_to_the_full_view_stops_it() {
    let (ctx, mut s) = on();
    s.arpeggio.settings.hold = true;
    let play = |ctx: &egui::Context, s: &mut Session| {
        run(ctx, s, tap(Key::Z, NONE).to_vec(), true);
        assert_eq!(lap(s).len(), 6);
    };
    play(&ctx, &mut s);
    let tab = group(&s, Pane::Arpeggio);
    let crosses = crosses(&run(&ctx, &mut s, vec![], true));
    let at = crosses.iter().find(|c| tab.contains(**c));
    click(&ctx, &mut s, *at.expect("the close button"));
    assert!(!s.dock.has(Pane::Arpeggio));
    stopped(&mut s);
    assert!(plays_chords(&ctx, &mut s));

    button(&ctx, &mut s);
    play(&ctx, &mut s);
    click_text(&ctx, &mut s, "☰", egui::PointerButton::Primary);
    let full = t(crate::keyboard::window::FULL);
    click_text(&ctx, &mut s, full, egui::PointerButton::Primary);
    assert!(s.full() && !s.dock.has(Pane::Arpeggio));
    let sent = s.take_sent();
    assert!(sent.contains(&(0, Sent::Arpeggio(Command::Stop))));
    assert!(plays_chords(&ctx, &mut s));
    let drawn = texts(&run(&ctx, &mut s, vec![], true));
    assert!(!drawn.iter().any(|(text, _)| text == t("pane_arpeggio")));
}

#[test]
fn a_layout_without_the_pane_stops_it_and_the_full_view_closes_one_with_it() {
    let dir = directory("arpeggio-layout");
    let (ctx, mut s) = kept(&dir);
    crate::keyboard::dock::open(&mut s, Pane::Arpeggio, false);
    super::layout_file::poll(&ctx, &mut s);
    let with = super::layout_file::text(&dir);
    assert!(with.contains("view = \"arpeggio\""), "{with}");
    s.arpeggio.settings.hold = true;
    run(&ctx, &mut s, tap(Key::Z, NONE).to_vec(), true);
    assert_eq!(lap(&mut s), [60, 72]);
    // The initial layout, under the one the list opened with.
    crate::keyboard::dock::picker::open(&mut s, None).unwrap();
    run(&ctx, &mut s, vec![], true);
    assert!(commands(&mut s).is_empty());
    run(&ctx, &mut s, tap(Key::ArrowDown, NONE).to_vec(), true);
    run(&ctx, &mut s, tap(Key::Enter, NONE).to_vec(), true);
    assert_eq!(s.dock.panes(), DEFAULT);
    stopped(&mut s);

    // Open at exit is on at the next start, without a click.
    super::layout_file::edit(&dir, &with);
    let (ctx, mut s) = kept(&dir);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(lap(&mut s), [60, 72]);
    s.view = View::Full;
    run(&ctx, &mut s, vec![], true);
    assert!(!s.dock.has(Pane::Arpeggio));
    stopped(&mut s);
    super::layout_file::edit(&dir, &with);
    super::layout_file::poll(&ctx, &mut s);
    run(&ctx, &mut s, vec![], true);
    assert!(!s.dock.has(Pane::Arpeggio));
}

#[test]
fn it_stays_on_folded_and_in_a_window_of_its_own() {
    let (ctx, mut s) = on();
    let at = group(&s, Pane::Arpeggio).min + egui::Vec2::splat(TAB_BAR / 2.0);
    click(&ctx, &mut s, at);
    run(&ctx, &mut s, vec![], true);
    assert!(s.dock.is_folded(Pane::Arpeggio));
    run(&ctx, &mut s, tap(Key::Z, NONE).to_vec(), true);
    assert_eq!(commands(&mut s).len(), 2);

    let (ctx, mut s) = on();
    super::float::float(&ctx, &mut s, t("pane_arpeggio"));
    assert_eq!(s.dock.floating_panes(), [Pane::Arpeggio]);
    focus_keyboard(&ctx, &mut s);
    run(&ctx, &mut s, tap(Key::Z, NONE).to_vec(), true);
    assert_eq!(commands(&mut s).len(), 2);
}

#[test]
fn hold_goes_on_until_the_next_chord_and_escape_stops_it() {
    let (ctx, mut s) = on();
    set(&ctx, &mut s, "hold");
    assert!(s.arpeggio.settings.hold);
    down(&ctx, &mut s, Key::Z);
    assert_eq!(lap(&mut s), [48, 52, 55, 60, 64, 67]);
    up(&ctx, &mut s, Key::Z);
    // The window without the focus plays on.
    run(&ctx, &mut s, vec![], false);
    run(&ctx, &mut s, vec![], true);
    assert!(commands(&mut s).is_empty());
    down(&ctx, &mut s, Key::X);
    assert_eq!(lap(&mut s), [50, 53, 57, 62, 65, 69]);
    up(&ctx, &mut s, Key::X);
    // A key pressed while another is held joins it.
    down(&ctx, &mut s, Key::Z);
    lap(&mut s);
    down(&ctx, &mut s, Key::X);
    let both = [48, 50, 52, 53, 55, 57, 60, 62, 64, 65, 67, 69];
    assert_eq!(lap(&mut s), both);
    up(&ctx, &mut s, Key::Z);
    up(&ctx, &mut s, Key::X);
    assert!(commands(&mut s).is_empty(), "the chord keeps its notes");
    let escape = tap(Key::Escape, NONE).to_vec();
    run(&ctx, &mut s, escape.clone(), true);
    stopped(&mut s);
    assert!(s.dock.has(Pane::Arpeggio));
    run(&ctx, &mut s, escape, true);
    assert!(commands(&mut s).is_empty());
}

#[test]
fn hold_off_leaves_the_keys_held_or_stops() {
    let (ctx, mut s) = on();
    set(&ctx, &mut s, "hold");
    down(&ctx, &mut s, Key::Z);
    down(&ctx, &mut s, Key::X);
    up(&ctx, &mut s, Key::Z);
    s.take_sent();
    set(&ctx, &mut s, "hold");
    assert_eq!(lap(&mut s), [50, 53, 57, 62, 65, 69]);
    // Sent again as a held one, for the history.
    set(&ctx, &mut s, "hold");
    assert_eq!(lap(&mut s), [50, 53, 57, 62, 65, 69]);
    up(&ctx, &mut s, Key::X);
    assert!(commands(&mut s).is_empty());
    set(&ctx, &mut s, "hold");
    stopped(&mut s);
}

#[test]
fn space_asks_for_a_patch_and_the_arpeggio_goes_on() {
    let (ctx, mut s) = on();
    down(&ctx, &mut s, Key::Z);
    commands(&mut s);
    run(&ctx, &mut s, tap(Key::Space, NONE).to_vec(), true);
    assert_eq!(s.take_random(), Some(0));
    s.set_patch(0, super::macros::surge());
    run(&ctx, &mut s, vec![], true);
    assert!(commands(&mut s).is_empty());
}

#[test]
fn a_click_in_the_pane_leaves_the_keys_to_the_pads() {
    let (ctx, mut s) = on();
    set(&ctx, &mut s, "hold");
    assert_eq!(s.dock.focused(), Some(Pane::Arpeggio));
    run(&ctx, &mut s, tap(Key::Space, NONE).to_vec(), true);
    assert!(s.arpeggio.settings.hold, "Space is not the checkbox's");
    assert_eq!(s.take_random(), Some(0));
    down(&ctx, &mut s, Key::Z);
    assert_eq!(lap(&mut s).len(), 6);
}

#[test]
fn drums_and_kits_play_as_without_it() {
    for kit in [false, true] {
        let (ctx, mut s) = open();
        if kit {
            let kit = crate::workspace::tests::kit();
            let mut loaded = Some((crate::workspace::tests::instrument(), kit));
            s.add_kit(&mut loaded);
        } else {
            sounds::create(&mut s, true);
        }
        crate::keyboard::view::set(&mut s, View::Simple);
        focus_keyboard(&ctx, &mut s);
        let tapped = |s: &mut Session| {
            s.take_sent();
            // The bottom row of either has notes.
            for k in [Key::Z, Key::X, Key::C, Key::A, Key::Q] {
                run(&ctx, s, tap(k, NONE).to_vec(), true);
            }
            s.take_sent()
                .into_iter()
                .map(|(container, sent)| match sent {
                    Sent::Word(word) => (container, word & 0xffff_ff00),
                    other => panic!("{other:?}"),
                })
                .collect::<Vec<_>>()
        };
        let before = tapped(&mut s);
        assert!(!before.is_empty());
        button(&ctx, &mut s);
        assert!(s.dock.has(Pane::Arpeggio));
        assert_eq!(tapped(&mut s), before, "kit {kit}");
        set(&ctx, &mut s, "hold");
        assert!(!s.arpeggio.settings.hold, "the pane is dim");
    }
}

#[test]
fn another_container_stops_it_on_the_one_left() {
    let (ctx, mut s) = on();
    s.arpeggio.settings.hold = true;
    run(&ctx, &mut s, tap(Key::Z, NONE).to_vec(), true);
    commands(&mut s);
    // As a kit asked for in the Full view arrives after going back to Simple.
    let kit = crate::workspace::tests::kit();
    s.add_kit(&mut Some((crate::workspace::tests::instrument(), kit)));
    assert_eq!(s.selected(), 1);
    stopped(&mut s);
    run(&ctx, &mut s, vec![], true);
    assert!(s.take_sent().is_empty());
}

#[test]
fn the_palette_switches_it_and_stops_what_hold_keeps() {
    let (ctx, mut s) = triads();
    super::palette::choose(&ctx, &mut s, "arpeggio");
    run(&ctx, &mut s, vec![], true);
    assert!(s.dock.has(Pane::Arpeggio));
    super::palette::search(&ctx, &mut s, "arpeggio");
    assert!(!super::palette::lists(&ctx, &s, "Stop arpeggio"));
    run(&ctx, &mut s, tap(Key::Escape, NONE).to_vec(), true);
    s.arpeggio.settings.hold = true;
    run(&ctx, &mut s, tap(Key::Z, NONE).to_vec(), true);
    commands(&mut s);
    super::palette::choose(&ctx, &mut s, "stop arpeggio");
    run(&ctx, &mut s, vec![], true);
    stopped(&mut s);
}

mod history;
mod settings;
