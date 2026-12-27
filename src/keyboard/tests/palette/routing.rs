//! Candidates of other panes and other windows in the palette, keyed headless.
use super::super::{
    float::float,
    history::{days, pin, pins},
};
use super::*;
use crate::keyboard::{dock::Host, history_window};

#[test]
fn pin_from_the_keyboard_opens_history_and_pins_the_selected_phrase() {
    let dir = days("palette-pin");
    let (ctx, mut s) = open();
    s.keep_history_in(dir.clone());
    search(&ctx, &mut s, "pin");
    assert_eq!(listed(&ctx, &s)[0], "History: Pin / unpin / ピン留め・解除");
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.focused(), Some(Pane::History));
    let (rows, selected, _) = history_window::listed(&s).unwrap();
    let (date, number, pinned) = rows[selected].clone();
    assert!(pinned, "{rows:?}");
    assert_eq!(pins(&dir), [pin(&date, number)]);
    assert!(!is_open(&ctx));
}

#[test]
fn keys_moved_off_the_opened_pane_before_its_keys_reopen_instead() {
    let dir = days("palette-audition-moved");
    let (ctx, mut s) = open();
    s.keep_history_in(dir);
    search(&ctx, &mut s, "試聴");
    assert_eq!(listed(&ctx, &s)[0], "History: Audition / 試聴");
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.focused(), Some(Pane::History));
    s.dock.step(true);
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    run(&ctx, &mut s, vec![], true);
    assert!(is_open(&ctx));
    assert_eq!(command_palette::query(&ctx), "試聴");
    // Space in the keyboard would record.
    assert!(!s.armed());
    assert!(!history_window::auditioning(&s));
}

#[test]
fn the_current_pane_wins_and_other_panes_add_no_duplicates_or_closers() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::Comma, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, tap(Key::F6, Modifiers::NONE).to_vec(), true);
    assert_eq!(s.dock.focused(), Some(Pane::Settings));
    let commands = palette::commands(&s, Host::Main);
    let mut ids: Vec<_> = commands.iter().map(|c| c.id()).collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count);
    assert!(!ids.contains(&"close-history"));
    let rows = listed(&ctx, &s);
    let help: Vec<_> = rows.iter().filter(|r| r.contains(": Help / ")).collect();
    assert_eq!(help, ["Settings: Help / ヘルプ"]);
    assert!(
        rows.iter()
            .any(|r| r.starts_with("Settings: Next setting / "))
    );
    assert!(rows.iter().any(|r| r.starts_with("Keyboard: Record / ")));
}

#[test]
fn a_floating_pane_opens_its_own_palette() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::Comma, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    float(&ctx, &mut s, "設定");
    let host = s.dock.keys();
    assert!(matches!(host, Host::Float(_)));
    assert_eq!(s.dock.focused(), Some(Pane::Settings));
    search(&ctx, &mut s, "次の項目");
    let rows = command_palette::rows(&ctx, &palette::commands(&s, host));
    assert_eq!(rows[0], "Settings: Next setting / 次の項目へ");
    let item = s.item;
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    assert_ne!(s.item, item);
    assert!(!is_open(&ctx));
}

#[test]
fn the_help_window_does_not_block_the_main_palette() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, tap(Key::F1, Modifiers::NONE).to_vec(), true);
    run(&ctx, &mut s, vec![], true);
    assert!(s.help.open);
    run(&ctx, &mut s, ctrl_shift_p(), true);
    assert!(is_open(&ctx));
}

/// The default layout with the piano, every group folded.
fn all_folded(ctx: &egui::Context, s: &mut Session) {
    run(ctx, s, tap(Key::Period, Modifiers::CTRL).to_vec(), true);
    run(ctx, s, vec![], true);
    run(ctx, s, tap(Key::F6, Modifiers::NONE).to_vec(), true);
    assert_eq!(s.dock.focused(), Some(Pane::Piano));
    for next in [Pane::Chain, Pane::Keyboard] {
        run(ctx, s, tap(Key::F6, Modifiers::CTRL).to_vec(), true);
        assert_eq!(s.dock.focused(), Some(next));
    }
    s.dock.fold_focused();
    assert_eq!(s.dock.focused(), None);
}

#[test]
fn with_every_group_folded_window_keys_run_there_and_pad_keys_unfold_the_keyboard() {
    let (ctx, mut s) = open();
    all_folded(&ctx, &mut s);
    let velocity = s.settings().velocity;
    choose(&ctx, &mut s, "next velocity");
    run(&ctx, &mut s, vec![], true);
    assert_ne!(s.settings().velocity, velocity);
    assert_eq!(s.dock.focused(), None);

    choose(&ctx, &mut s, "record");
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    assert!(!s.armed());
    run(&ctx, &mut s, vec![], true);
    assert!(s.armed());
    assert!(!is_open(&ctx));
}
