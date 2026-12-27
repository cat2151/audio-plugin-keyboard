//! The history pane drawn in Japanese and in English.
use super::super::languages::{speaks_both, speaks_both_within};
use super::*;
use crate::i18n::with_language;

/// The pane with a pinned row, its tab, and the tab's title at rest and while the audition waits
/// for the next entry.
fn history_texts(language: &str) -> Vec<String> {
    let dir = days(&format!("history-languages-{language}"));
    let (ctx, mut s, window) = opened(&dir);
    keys(&window, &mut s, &[plain(Key::ArrowDown), plain(Key::P)]);
    let words = |output: egui::FullOutput| texts(&output).into_iter().map(|(t, _)| t);
    let mut all: Vec<String> = words(draw(&window, &mut s, vec![])).collect();
    all.extend(words(run(&ctx, &mut s, vec![], true)));
    all.push(history_window::title(&s));
    // The pinned 12-09 #1, then 12-09 #2 after a silent measure.
    keys(&window, &mut s, &[plain(Key::Space)]);
    rewind(&mut s, Duration::from_millis(700));
    run(&ctx, &mut s, vec![], true);
    all.push(history_window::title(&s));
    all
}

#[test]
fn history_speaks_both_languages() {
    let ja = history_texts("ja");
    let en = with_language("en", || history_texts("en"));
    speaks_both(
        &ja,
        &en,
        &[
            "pane_history",
            "history_pinned",
            "history_all_containers",
            "history_loop",
        ],
    );
    speaks_both_within(&ja, &en, &["history_waiting"]);
}
