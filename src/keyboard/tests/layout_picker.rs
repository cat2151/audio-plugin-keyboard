//! The list of layouts: the selected one shows at once and is not written until it is chosen;
//! Esc and the app's exit bring back the layout the list opened with. The layout replaced by a
//! choice, by the settings' reset or left at exit is kept to be chosen again.
use super::layout_file::{directory, kept, poll, text};
use super::palette::{choose, lists, search};
use super::*;
use crate::keyboard::dock::{self, Pane, layout_history};

/// The default layout with the piano below, written to `dir`'s layout file.
fn with_piano(dir: &std::path::Path) -> (egui::Context, Session) {
    let (ctx, mut s) = kept(dir);
    dock::open(&mut s, Pane::Piano, false);
    poll(&ctx, &mut s);
    assert_eq!(s.dock.panes(), WITH_PIANO);
    assert!(text(dir).contains("view = \"piano\""), "{}", text(dir));
    (ctx, s)
}

/// The panes of each kept layout, newest first.
fn kept_panes(dir: &std::path::Path) -> Vec<Vec<Pane>> {
    let entries = layout_history::entries(&dir.join(layout_history::DIRECTORY)).unwrap();
    (entries.iter())
        .map(|e| e.snapshot.as_ref().unwrap().layout().unwrap().panes())
        .collect()
}

fn key(ctx: &egui::Context, s: &mut Session, k: Key) {
    run(ctx, s, tap(k, Modifiers::NONE).to_vec(), true);
}

#[test]
fn a_preview_is_not_written_and_escape_brings_the_layout_back() {
    let dir = directory("layout-picker-preview");
    let (ctx, mut s) = with_piano(&dir);
    let written = text(&dir);
    dock::picker::open(&mut s, None).unwrap();
    run(&ctx, &mut s, vec![], true);
    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), DEFAULT);
    poll(&ctx, &mut s);
    poll(&ctx, &mut s);
    assert_eq!(text(&dir), written);
    // The keys are the list's: no pad sounds, no palette opens.
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert!(words(&mut s).is_empty());
    run(
        &ctx,
        &mut s,
        tap(Key::P, Modifiers::CTRL | Modifiers::SHIFT).to_vec(),
        true,
    );
    assert!(!crate::command_palette::is_open(&ctx));
    assert!(s.picker.active());

    key(&ctx, &mut s, Key::Escape);
    assert!(!s.picker.active());
    assert_eq!(s.dock.panes(), WITH_PIANO);
    poll(&ctx, &mut s);
    assert_eq!(text(&dir), written);
}

#[test]
fn closing_the_app_while_previewing_keeps_the_layout_before_preview() {
    let dir = directory("layout-picker-exit");
    let (ctx, mut s) = with_piano(&dir);
    dock::picker::open(&mut s, None).unwrap();
    run(&ctx, &mut s, vec![], true);
    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), DEFAULT);

    s.save_layout();
    assert!(!s.picker.active());
    assert_eq!(s.dock.panes(), WITH_PIANO);
    let (_, r) = kept(&dir);
    assert_eq!(r.dock.panes(), WITH_PIANO);
}

#[test]
fn enter_keeps_the_previewed_layout_in_the_file() {
    let dir = directory("layout-picker-enter");
    let (ctx, mut s) = with_piano(&dir);
    dock::picker::open(&mut s, None).unwrap();
    run(&ctx, &mut s, vec![], true);
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::Enter);
    assert!(!s.picker.active());
    assert_eq!(s.dock.panes(), DEFAULT);
    assert!(!text(&dir).contains("view = \"piano\""), "{}", text(&dir));
    let (_, r) = kept(&dir);
    assert_eq!(r.dock.panes(), DEFAULT);
    // The layout it replaced is kept.
    assert_eq!(kept_panes(&dir), [WITH_PIANO]);
}

#[test]
fn typing_layout_lists_layout_history() {
    let dir = directory("layout-picker-palette");
    let (ctx, mut s) = with_piano(&dir);
    for pane in [Pane::Keyboard, Pane::Piano] {
        dock::open(&mut s, pane, true);
        run(&ctx, &mut s, vec![], true);
        assert_eq!(s.dock.focused(), Some(pane));
        search(&ctx, &mut s, "layout");
        assert!(lists(&ctx, &s, "Layout history"), "{pane:?}");
        key(&ctx, &mut s, Key::Escape);
    }
}

#[test]
fn exit_archives_the_layout_once() {
    let dir = directory("layout-history-exit");
    let (_, mut s) = with_piano(&dir);
    s.save_layout();
    s.save_layout();
    assert_eq!(kept_panes(&dir), [WITH_PIANO]);
    let (_, mut r) = kept(&dir);
    r.save_layout();
    assert_eq!(kept_panes(&dir), [WITH_PIANO]);
}

#[test]
fn reset_archives_the_layout_before_it() {
    let dir = directory("layout-history-reset");
    let (ctx, mut s) = with_piano(&dir);
    dock::reset(&mut s);
    assert_eq!(s.dock.panes(), DEFAULT);
    assert_eq!(kept_panes(&dir), [WITH_PIANO]);
    // Not kept again by the poll that writes the reset layout.
    poll(&ctx, &mut s);
    assert_eq!(kept_panes(&dir), [WITH_PIANO]);
}

mod languages;
mod list;
mod preset;
