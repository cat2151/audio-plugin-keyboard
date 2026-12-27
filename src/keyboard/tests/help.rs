//! The help, opened and read headless; F3 on the keyboard.
use super::super::view::View;
use super::*;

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
        "← → / Ctrl+P",
        "Ctrl+W",
        "Shift+Esc",
    ] {
        assert!(!simple.iter().any(|t| t == key), "{key} in {simple:?}");
        assert!(full.iter().any(|t| t == key), "{key} not in {full:?}");
    }
    assert!(simple.iter().any(|t| t == "F3"), "F3 not in {simple:?}");
    assert!(!full.iter().any(|t| t == "F3"), "F3 in {full:?}");
    for (texts, loop_word, other) in [
        (&simple, "Repeat", "Phrase loop"),
        (&full, "Phrase loop", "Repeat"),
    ] {
        let at = texts.iter().position(|t| t == "Ctrl+E").unwrap();
        assert_eq!(texts[at + 1], loop_word);
        assert!(!texts.iter().any(|t| t == other), "{other} in {texts:?}");
    }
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
fn help_speaks_both_languages() {
    use crate::i18n::{text_in, with_language};
    let texts = || [help_texts(View::Simple), help_texts(View::Full)].concat();
    let (ja, en) = (texts(), with_language("en", texts));
    super::languages::speaks_both(&ja, &en, &super::super::help::words());
    for (drawn, language) in [(&ja, "ja"), (&en, "en")] {
        let close = format!("Esc: {}", text_in(language, "help_close"));
        assert!(drawn.contains(&close), "{close} in {drawn:?}");
    }
    let title = super::super::help::title;
    assert_eq!(title(), "ヘルプ");
    assert_eq!(with_language("en", title), text_in("en", "help_title"));
    assert_ne!(text_in("en", "help_title"), "ヘルプ");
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
