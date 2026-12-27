//! `layout-auto.toml`: the layout written reads back the same, an edit of the file is applied
//! at the next poll, and a text that does not read is shown and left alone.
use super::*;
use crate::keyboard::dock::Pane;
use crate::workspace::tests::scratch;
use std::path::{Path, PathBuf};

/// A scratch directory without a layout file and kept layouts.
pub(super) fn directory(name: &str) -> PathBuf {
    let dir = scratch(name);
    let _ = std::fs::remove_file(dir.join("layout-auto.toml"));
    let _ = std::fs::remove_dir_all(dir.join("layouts"));
    dir
}

/// A session past its first frame, keeping its layout in `dir`.
pub(super) fn kept(dir: &Path) -> (egui::Context, Session) {
    let ctx = egui::Context::default();
    let mut s = Session::new(|_| false);
    s.keep_layout_in(dir);
    run(&ctx, &mut s, vec![], true);
    (ctx, s)
}

/// A frame that polls the file.
pub(super) fn poll(ctx: &egui::Context, s: &mut Session) {
    s.layout_file.as_mut().unwrap().due();
    run(ctx, s, vec![], true);
}

pub(super) fn text(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("layout-auto.toml")).unwrap()
}

pub(super) fn edit(dir: &Path, text: &str) {
    std::fs::write(dir.join("layout-auto.toml"), text).unwrap();
}

#[test]
fn a_layout_with_a_fold_and_a_window_reads_back_the_same() {
    let dir = directory("layout-same");
    let (ctx, mut s) = kept(&dir);
    run(
        &ctx,
        &mut s,
        tap(Key::Period, Modifiers::CTRL).to_vec(),
        true,
    );
    run(
        &ctx,
        &mut s,
        tap(Key::Comma, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    super::float::float(&ctx, &mut s, "設定");
    // F6 from the settings' window does not reach the main one: the piano is folded there.
    s.dock.enter(crate::keyboard::dock::Host::Main);
    run(&ctx, &mut s, tap(Key::F6, Modifiers::NONE).to_vec(), true);
    assert_eq!(s.dock.focused(), Some(Pane::Piano));
    run(&ctx, &mut s, tap(Key::F6, Modifiers::CTRL).to_vec(), true);
    assert!(s.dock.is_folded(Pane::Piano));
    poll(&ctx, &mut s);
    let written = text(&dir);
    assert!(written.contains("view = \"piano\""), "{written}");
    assert!(
        written.contains("[[window]]\nview = \"settings\""),
        "{written}"
    );
    assert!(
        written.starts_with("folded_tabs = [[{ view = \"piano\" }]]"),
        "{written}"
    );

    let (_, r) = kept(&dir);
    assert_eq!(r.dock.panes(), WITH_PIANO);
    assert_ne!(r.dock.group(Pane::Keyboard), r.dock.group(Pane::Piano));
    assert_eq!(r.dock.floating_panes(), [Pane::Settings]);
    assert!(r.dock.is_folded(Pane::Piano));
    assert_eq!(r.dock.text(), s.dock.text());
}

#[test]
fn an_edit_of_the_file_is_applied_at_the_next_poll() {
    let dir = directory("layout-edit");
    let (ctx, mut s) = kept(&dir);
    run(
        &ctx,
        &mut s,
        tap(Key::Period, Modifiers::CTRL).to_vec(),
        true,
    );
    poll(&ctx, &mut s);
    assert!(text(&dir).contains("view = \"piano\""));
    // Without the piano, and the main window placed.
    edit(
        &dir,
        "[main]\nx = 10\ny = 20\nwidth = 900\nheight = 300\n\n[root]\nview = \"keyboard\"\n",
    );
    poll(&ctx, &mut s);
    assert!(!s.dock.has(Pane::Piano));
    assert_eq!(s.dock.panes(), [Pane::Keyboard]);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(window_size(&ctx), egui::vec2(900.0, 300.0));
    // The piano in a window of its own.
    edit(
        &dir,
        "[root]\nview = \"keyboard\"\n\n[[window]]\nview = \"piano\"\n",
    );
    poll(&ctx, &mut s);
    assert_eq!(s.dock.floating_panes(), [Pane::Piano]);
    // A text without a tree is the default layout.
    edit(&dir, "");
    poll(&ctx, &mut s);
    assert_eq!(s.dock.panes(), DEFAULT);
    assert!(s.dock.floating_panes().is_empty());
}

/// The red lines of the keyboard pane.
pub(super) fn red_lines(ctx: &egui::Context, s: &mut Session) -> Vec<String> {
    let output = run(ctx, s, vec![], true);
    let red = ctx.global_style().visuals.error_fg_color;
    (output.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.job.sections.iter().all(|s| s.format.color == red) => {
                Some(t.galley.text().to_owned())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_text_that_does_not_read_is_shown_and_left_alone() {
    let dir = directory("layout-broken");
    let (ctx, mut s) = kept(&dir);
    run(
        &ctx,
        &mut s,
        tap(Key::Period, Modifiers::CTRL).to_vec(),
        true,
    );
    poll(&ctx, &mut s);
    for (broken, why) in [
        ("[root]\nview = \"foo\"\n", "view \"foo\" はありません"),
        (
            "[root]\nrow = [{ view = \"keyboard\" }, { view = \"keyboard\" }]\n",
            "view \"keyboard\" が2か所にあります",
        ),
        (
            "[root]\nview = \"piano\"\n",
            "view \"keyboard\" がありません",
        ),
        ("[root\n", "layout-auto.toml"),
    ] {
        edit(&dir, broken);
        poll(&ctx, &mut s);
        assert_eq!(s.dock.panes(), WITH_PIANO, "{broken}");
        let lines = red_lines(&ctx, &mut s);
        assert!(
            (lines.iter()).any(|l| l.starts_with("layout-auto.toml: ") && l.contains(why)),
            "{broken}: {lines:?}"
        );
        // Not written over while it does not read, even as the layout changes.
        run(
            &ctx,
            &mut s,
            tap(Key::Comma, Modifiers::CTRL).to_vec(),
            true,
        );
        poll(&ctx, &mut s);
        assert_eq!(text(&dir), broken);
        run(
            &ctx,
            &mut s,
            tap(Key::Comma, Modifiers::CTRL).to_vec(),
            true,
        );
    }
    // Fixed, it is applied and the line goes.
    edit(&dir, "[root]\nview = \"keyboard\"\n");
    poll(&ctx, &mut s);
    assert_eq!(s.dock.panes(), [Pane::Keyboard]);
    assert!(red_lines(&ctx, &mut s).is_empty());
}

#[test]
fn a_file_that_does_not_read_at_startup_opens_the_default_layout() {
    let dir = directory("layout-startup");
    edit(&dir, "[root]\nview = \"foo\"\n");
    let (ctx, mut s) = kept(&dir);
    assert_eq!(s.dock.panes(), DEFAULT);
    assert!(!red_lines(&ctx, &mut s).is_empty());
    // The main window's place of `[main]` is what the window opens with.
    edit(&dir, "[main]\nx = 1\ny = 2\nwidth = 900\nheight = 400\n");
    let mut r = Session::new(|_| false);
    let place = r.keep_layout_in(&dir);
    assert_eq!(
        place,
        Some(egui::Rect::from_min_size(
            egui::pos2(1.0, 2.0),
            egui::vec2(900.0, 400.0)
        ))
    );
}
