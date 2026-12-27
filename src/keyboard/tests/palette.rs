//! The command palette over the keyboard window, keyed headless.
use super::*;
use crate::{
    command_palette::{self, is_open},
    keyboard::{dock, palette, play, sounds},
};

fn ctrl_shift_p() -> Vec<egui::Event> {
    tap(Key::P, Modifiers::CTRL | Modifiers::SHIFT).to_vec()
}

#[test]
fn ctrl_shift_p_opens_the_palette_and_keeps_the_container() {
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
    let selected = s.selected;
    run(&ctx, &mut s, ctrl_shift_p(), true);
    assert!(is_open(&ctx));
    assert_eq!(s.selected, selected);
}

#[test]
fn typing_in_the_palette_sounds_no_pad() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, ctrl_shift_p(), true);
    assert!(is_open(&ctx));
    let typed = vec![
        press(Key::Z),
        egui::Event::Text("z".into()),
        release(Key::Z),
    ];
    run(&ctx, &mut s, typed, true);
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(words(&mut s).is_empty());
    assert!(!is_open(&ctx));
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(words(&mut s), [word(60, 80)]);
}

const HISTORY: &str = "command-palette-history.json";

/// Ctrl+Shift+P, `query`, Enter: the palette closes with the first row it lists chosen, which
/// runs on the next frame.
pub(super) fn choose(ctx: &egui::Context, s: &mut Session, query: &str) {
    search(ctx, s, query);
    run(ctx, s, tap(Key::Enter, Modifiers::NONE).to_vec(), true);
    assert!(!is_open(ctx));
}

/// Ctrl+Shift+P, then `query` typed.
pub(super) fn search(ctx: &egui::Context, s: &mut Session, query: &str) {
    run(ctx, s, ctrl_shift_p(), true);
    run(ctx, s, vec![egui::Event::Text(query.into())], true);
    run(ctx, s, vec![], true);
    assert!(is_open(ctx));
    assert_eq!(command_palette::query(ctx), query);
}

/// The rows the main window's palette lists.
fn listed(ctx: &egui::Context, s: &Session) -> Vec<String> {
    command_palette::rows(ctx, &palette::commands(s, dock::Host::Main))
}

/// Whether the main window's palette lists the row named `english`.
pub(super) fn lists(ctx: &egui::Context, s: &Session, english: &str) -> bool {
    let name = format!(": {english} / ");
    listed(ctx, s).iter().any(|row| row.contains(&name))
}

/// A scratch directory for the palette's history, without it.
fn history_dir(name: &str) -> std::path::PathBuf {
    let dir = crate::workspace::tests::scratch(name);
    let _ = std::fs::remove_file(dir.join(HISTORY));
    dir
}

/// The keyboard, its palette keeping its history in `dir`.
fn open_in(dir: &std::path::Path) -> (egui::Context, Session) {
    let (ctx, s) = open();
    command_palette::configure(&ctx, Some(dir));
    (ctx, s)
}

#[test]
fn piano_then_enter_opens_the_piano_pane() {
    let (ctx, mut s) = open();
    choose(&ctx, &mut s, "piano");
    run(&ctx, &mut s, vec![], true);
    assert!(s.dock.has(Pane::Piano));
}

#[test]
fn rand_then_enter_asks_for_a_random_patch() {
    let (ctx, mut s) = open();
    choose(&ctx, &mut s, "rand");
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.take_random(), Some(0));
}

#[test]
fn query_history_and_recency_reorder_the_rows_and_survive_a_restart() {
    const VELOCITY: &str = "Keyboard: Next velocity / 次のベロシティへ";
    const QUANTIZE: &str = "Keyboard: Toggle quantize / Quantize の切り替え";
    let dir = history_dir("palette-history-order");
    let (ctx, mut s) = open_in(&dir);
    search(&ctx, &mut s, "v");
    let rows = listed(&ctx, &s);
    let below = rows.iter().position(|r| r == VELOCITY).unwrap();
    assert!(below > 0, "{rows:?}");
    let down = (0..below)
        .flat_map(|_| tap(Key::ArrowDown, Modifiers::NONE))
        .collect();
    run(&ctx, &mut s, down, true);
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    let velocity = s.settings().velocity;
    run(&ctx, &mut s, vec![], true);
    assert_ne!(s.settings().velocity, velocity);
    search(&ctx, &mut s, "quant");
    assert_eq!(listed(&ctx, &s)[0], QUANTIZE);
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    assert!(s.settings().quantize);

    let (ctx, mut s) = open_in(&dir);
    search(&ctx, &mut s, "v");
    assert_eq!(listed(&ctx, &s)[0], VELOCITY);
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    search(&ctx, &mut s, "");
    assert_eq!(listed(&ctx, &s)[0], QUANTIZE);
}

#[test]
fn an_unreadable_history_file_is_reported_and_never_overwritten() {
    let dir = history_dir("palette-history-broken");
    std::fs::write(dir.join(HISTORY), "broken").unwrap();
    let (ctx, mut s) = open_in(&dir);
    choose(&ctx, &mut s, "rand");
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.take_random(), Some(0));
    assert!(s.error.as_ref().is_some_and(|e| e.contains(HISTORY)));
    assert_eq!(std::fs::read(dir.join(HISTORY)).unwrap(), b"broken");
}

/// Every file in `dir` with its bytes.
fn files(dir: &std::path::Path) -> Vec<(std::ffi::OsString, Vec<u8>)> {
    let mut files: Vec<_> = (std::fs::read_dir(dir).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .map(|p| {
            (
                p.file_name().unwrap().to_owned(),
                std::fs::read(&p).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn opening_and_escaping_writes_no_file_but_the_history() {
    let dir = history_dir("palette-escape");
    let _ = std::fs::remove_file(dir.join("layout-auto.toml"));
    let (ctx, mut s) = open_in(&dir);
    s.keep_layout_in(&dir);
    run(&ctx, &mut s, vec![], true);
    s.save_layout();
    let before = files(&dir);
    assert!(before.iter().any(|(name, _)| name == "layout-auto.toml"));
    search(&ctx, &mut s, "piano");
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    assert!(!is_open(&ctx));
    s.save_layout();
    let after = files(&dir);
    let others = |files: &[(std::ffi::OsString, Vec<u8>)]| -> Vec<_> {
        files
            .iter()
            .filter(|(n, _)| n != HISTORY)
            .cloned()
            .collect()
    };
    assert_eq!(others(&after), others(&before));
    assert!(!s.dock.has(Pane::Piano));
}

#[test]
fn an_unhandled_candidate_reopens_with_its_query_and_adds_no_history() {
    let dir = history_dir("palette-unhandled");
    let (ctx, mut s) = open_in(&dir);
    choose(&ctx, &mut s, "record");
    // A menu open when the keys arrive takes them, so no key handler reads Space.
    egui::Popup::open_id(&ctx, egui::Id::unique("palette-test-menu"));
    run(&ctx, &mut s, vec![], true);
    assert!(!s.armed());
    assert!(is_open(&ctx));
    assert_eq!(command_palette::query(&ctx), "record");
    assert!(!dir.join(HISTORY).exists());
}

#[test]
fn a_candidate_disabled_before_dispatch_reopens() {
    let dir = history_dir("palette-disabled");
    let (ctx, mut s) = open_in(&dir);
    choose(&ctx, &mut s, "record");
    let at = s.clock.elapsed();
    play::arm(&mut s, at);
    assert!(s.armed());
    run(&ctx, &mut s, vec![], true);
    assert!(is_open(&ctx));
    assert_eq!(command_palette::query(&ctx), "record");
    assert!(!dir.join(HISTORY).exists());
}

#[test]
fn disabled_candidates_follow_their_conditions() {
    let (ctx, mut s) = open();
    assert!(lists(&ctx, &s, "Random patch"));
    assert!(!lists(&ctx, &s, "Next container"));
    assert!(lists(&ctx, &s, "Open piano") && !lists(&ctx, &s, "Close piano"));
    assert!(!lists(&ctx, &s, "Stop recording") && !lists(&ctx, &s, "Next kit rows"));

    run(
        &ctx,
        &mut s,
        tap(Key::Period, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    assert!(!lists(&ctx, &s, "Open piano") && lists(&ctx, &s, "Close piano"));

    let at = s.clock.elapsed();
    play::arm(&mut s, at);
    assert!(lists(&ctx, &s, "Stop recording") && !lists(&ctx, &s, "Record"));
    play::end(&mut s, at);
    assert!(!s.armed());

    sounds::create(&mut s, true);
    assert!(!lists(&ctx, &s, "Random patch"));
    assert!(lists(&ctx, &s, "Next container"));
    s.add_kit(&mut Some((
        crate::workspace::tests::instrument(),
        crate::workspace::tests::kit(),
    )));
    assert!(lists(&ctx, &s, "Next kit rows") && !lists(&ctx, &s, "Octave up"));
    assert!(!lists(&ctx, &s, "Random patch"));
}

mod guard;
mod languages;
mod routing;
