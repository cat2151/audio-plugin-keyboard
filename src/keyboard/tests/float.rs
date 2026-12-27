//! Panes in windows of their own, and the panes opened from the ☰ menu.
use super::*;
use crate::keyboard::dock::Pane;

fn click_at(ctx: &egui::Context, s: &mut Session, at: egui::Pos2, button: egui::PointerButton) {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run(ctx, s, vec![egui::Event::PointerMoved(at)], true);
    run(ctx, s, vec![press(true)], true);
    run(ctx, s, vec![press(false)], true);
    run(ctx, s, vec![], true);
}

/// Clicks the last drawn text `text`.
pub(super) fn click_text(
    ctx: &egui::Context,
    s: &mut Session,
    text: &str,
    button: egui::PointerButton,
) {
    let output = run(ctx, s, vec![], true);
    let texts = texts(&output);
    let (_, at) = (texts.iter().rev())
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("{text:?} is not drawn in {texts:?}"));
    click_at(ctx, s, at.center(), button);
}

#[test]
fn the_menu_opens_and_closes_the_piano() {
    let (ctx, mut s) = open();
    click_text(&ctx, &mut s, "☰", egui::PointerButton::Primary);
    click_text(&ctx, &mut s, "Piano", egui::PointerButton::Primary);
    assert_eq!(s.dock.panes(), WITH_PIANO);
    click_text(&ctx, &mut s, "☰", egui::PointerButton::Primary);
    click_text(&ctx, &mut s, "Piano", egui::PointerButton::Primary);
    assert_eq!(s.dock.panes(), DEFAULT);
}

const FLOAT: &str = "フローティングする";
const DOCK: &str = "ドッキングする";

/// The tab's menu item that moves the pane named `tab` into a window of its own.
pub(super) fn float(ctx: &egui::Context, s: &mut Session, tab: &str) {
    click_text(ctx, s, tab, egui::PointerButton::Secondary);
    click_text(ctx, s, FLOAT, egui::PointerButton::Primary);
}

/// Whether a tap of Z sounds C4.
fn z_sounds(ctx: &egui::Context, s: &mut Session) -> bool {
    run(ctx, s, vec![press(Key::Z)], true);
    run(ctx, s, vec![release(Key::Z)], true);
    let words = words(s);
    assert!(words.is_empty() || words == [word(60, 80), word(60, 0)] || words.len() == 2);
    !words.is_empty()
}

#[test]
fn the_piano_floats_from_its_tab_sounds_by_mouse_there_and_docks_back() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::Period, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    float(&ctx, &mut s, "Piano");
    assert_eq!(s.dock.panes(), DEFAULT);
    assert_eq!(s.dock.floating_panes(), [Pane::Piano]);
    assert!(s.dock.has(Pane::Piano));
    // The main window gives back the height the piano took.
    assert_eq!(window_size(&ctx).y, SIZE.y);
    let output = run(&ctx, &mut s, vec![], true);
    let keys = super::dock::white_keys(&output);
    assert_eq!(keys.len(), 52);
    let c4 = keys[23].0;
    run(&ctx, &mut s, pointer(c4.center(), Some(true)), true);
    assert_eq!(words(&mut s), [word(60, 80)]);
    run(&ctx, &mut s, pointer(c4.center(), Some(false)), true);
    assert_eq!(words(&mut s), [word(60, 0)]);
    click_text(&ctx, &mut s, DOCK, egui::PointerButton::Primary);
    assert!(s.dock.floating_panes().is_empty());
    // Back as a tab of the main window's focused group.
    assert_eq!(s.dock.panes(), WITH_PIANO);
    assert_eq!(s.dock.group(Pane::Keyboard), s.dock.group(Pane::Piano));
}

#[test]
fn a_floating_keyboard_plays_while_its_window_has_the_keys() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::Comma, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    float(&ctx, &mut s, "Keyboard");
    assert_eq!(s.dock.panes(), [Pane::Chain, Pane::Settings]);
    assert_eq!(s.dock.floating_panes(), [Pane::Keyboard]);
    // The new window has the keys.
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    assert!(z_sounds(&ctx, &mut s));
    // Room beside the floating window, which is drawn inside the main one here.
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("test-window-size"), SIZE * 2.0));
    run(&ctx, &mut s, vec![], true);
    // Z held while the settings in the main window are clicked is let go.
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(words(&mut s), [word(60, 86)]);
    let settings = s
        .dock
        .tree
        .tiles
        .rect(s.dock.group(Pane::Settings).unwrap());
    let at = settings.unwrap().right_bottom() - egui::vec2(20.0, 20.0);
    run(&ctx, &mut s, pointer(at, Some(true)), true);
    run(&ctx, &mut s, pointer(at, Some(false)), true);
    assert_eq!(s.dock.focused(), Some(Pane::Settings));
    assert_eq!(words(&mut s), [word(60, 0)]);
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert!(!z_sounds(&ctx, &mut s));
    // A click in the floating keyboard right of its top row gives it the keys again.
    let last = s.pad_rect(crate::recording::Pad::Row { row: 3, column: 12 });
    let at = last.unwrap().right_center() + egui::vec2(20.0, 0.0);
    run(&ctx, &mut s, pointer(at, Some(true)), true);
    run(&ctx, &mut s, pointer(at, Some(false)), true);
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    assert!(z_sounds(&ctx, &mut s));
}

#[test]
fn esc_in_floating_settings_closes_its_window() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::Comma, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    float(&ctx, &mut s, "設定");
    assert_eq!(s.dock.focused(), Some(Pane::Settings));
    assert!(!z_sounds(&ctx, &mut s));
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(s.dock.floating_panes().is_empty() && !s.dock.has(Pane::Settings));
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    assert!(z_sounds(&ctx, &mut s));
}
