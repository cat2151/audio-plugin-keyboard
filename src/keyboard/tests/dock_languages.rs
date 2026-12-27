//! The dock's menus, tooltips, finder and layout file errors drawn in Japanese and in English.
use super::dock::group;
use super::float::click_text;
use super::languages::{drawn, hovering, speaks_both, speaks_both_within};
use super::layout_file::{directory, edit, kept, poll, red_lines};
use super::*;
use crate::i18n::{t, text_in, with_language};
use crate::keyboard::dock::{Pane, TAB_BAR};

/// The keyboard over the piano: the piano's chevron and strip with their tooltips, the finder
/// of Ctrl+Shift+F6, the tab's menu and the window the piano floats to.
fn dock_texts() -> (Vec<String>, Vec<String>) {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::Period, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    let finder = tap(Key::F6, Modifiers::CTRL | Modifiers::SHIFT).to_vec();
    run(&ctx, &mut s, finder, true);
    assert!(s.dock.finding());
    let mut all = drawn(&ctx, &mut s);
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(!s.dock.finding());
    let mut tips = vec![];
    let chevron = group(&s, Pane::Piano).min + egui::Vec2::splat(TAB_BAR / 2.0);
    tips.extend(hovering(&ctx, &mut s, chevron));
    run(&ctx, &mut s, pointer(chevron, Some(true)), true);
    run(&ctx, &mut s, pointer(chevron, Some(false)), true);
    run(&ctx, &mut s, vec![], true);
    assert!(s.dock.is_folded(Pane::Piano));
    let strip = group(&s, Pane::Piano).center();
    tips.extend(hovering(&ctx, &mut s, strip));
    run(&ctx, &mut s, pointer(strip, Some(true)), true);
    run(&ctx, &mut s, pointer(strip, Some(false)), true);
    run(&ctx, &mut s, vec![], true);
    assert!(!s.dock.is_folded(Pane::Piano));
    click_text(&ctx, &mut s, "Piano", egui::PointerButton::Secondary);
    all.extend(drawn(&ctx, &mut s));
    click_text(&ctx, &mut s, t("dock_float"), egui::PointerButton::Primary);
    assert_eq!(s.dock.floating_panes(), [Pane::Piano]);
    all.extend(drawn(&ctx, &mut s));
    (all, tips)
}

#[test]
fn dock_actions_speak_both_languages() {
    let ((ja, ja_tips), (en, en_tips)) = (dock_texts(), with_language("en", dock_texts));
    speaks_both(&ja, &en, &["dock_float", "dock_dock", "dock_find_hint"]);
    speaks_both(&ja_tips, &en_tips, &["dock_fold", "dock_unfold"]);
    speaks_both_within(&ja, &en, &["dock_find_row"]);
    for (drawn, language) in [(&ja, "ja"), (&en, "en")] {
        for pane in ["Keyboard", "Piano"] {
            let row = text_in(language, "dock_find_row").replace("{$name}", pane);
            assert!(drawn.contains(&row), "{row} in {drawn:?}");
        }
    }
}

/// A text of `layout-auto.toml` for each error the file can have.
const BROKEN: [&str; 6] = [
    "[root]\nview = \"foo\"\n",
    "[root]\nrow = [{ view = \"keyboard\" }, { view = \"keyboard\" }]\n",
    "[root]\nview = \"piano\"\n",
    "foo = 1\n",
    "[root]\n",
    "[main]\nx = 1\n",
];

/// The red lines on the keyboard pane after each of `BROKEN` is polled.
fn error_lines(language: &str) -> Vec<String> {
    let dir = directory(&format!("layout-languages-{language}"));
    let (ctx, mut s) = kept(&dir);
    poll(&ctx, &mut s);
    let mut lines = vec![];
    for broken in BROKEN {
        edit(&dir, broken);
        poll(&ctx, &mut s);
        let shown = red_lines(&ctx, &mut s);
        assert!(!shown.is_empty(), "{broken}");
        lines.extend(shown);
    }
    lines
}

#[test]
fn layout_errors_speak_both_languages() {
    let (ja, en) = (error_lines("ja"), with_language("en", || error_lines("en")));
    speaks_both_within(
        &ja,
        &en,
        &[
            "layout_kept",
            "layout_unknown_view",
            "layout_view_twice",
            "layout_no_keyboard",
            "layout_misplaced",
            "layout_node",
            "layout_place",
        ],
    );
    for (lines, language) in [(&ja, "ja"), (&en, "en")] {
        let named = |key: &str, name: &str| text_in(language, key).replace("{$name}", name);
        let kinds = ["view", "row", "column", "tabs", "grid"];
        for part in [
            named("layout_unknown_view", "foo"),
            named("layout_view_twice", "keyboard"),
            named("layout_no_keyboard", "keyboard"),
            kinds.join(text_in(language, "layout_separator")),
        ] {
            assert!(
                lines.iter().any(|l| l.contains(&part)),
                "{part} in {lines:?}"
            );
        }
    }
}
