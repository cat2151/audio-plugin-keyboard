//! The history pane among the others: which pane the keys go to while it is open.
use super::*;

#[test]
fn a_take_committed_while_the_window_is_open_is_selected() {
    let dir = days("history-window-take");
    let (ctx, mut s, window) = opened(&dir);
    keys(
        &window,
        &mut s,
        &[plain(Key::ArrowDown), plain(Key::ArrowDown)],
    );
    focus_keyboard(&ctx, &mut s);
    run(
        &ctx,
        &mut s,
        tap(Key::Space, Modifiers::NONE).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    rewind(&mut s, Duration::from_millis(200));
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    run(
        &ctx,
        &mut s,
        tap(Key::Space, Modifiers::SHIFT).to_vec(),
        true,
    );
    // As the app adds them to today's file after the frame.
    let entries = s.take_entries();
    assert_eq!(entries.iter().filter(|e| e.kind == Kind::Take).count(), 1);
    for (number, entry) in (1..).zip(entries) {
        s.kept("2026-12-10".into(), number, entry, false);
    }
    // The phrase of `z` went first, then its take.
    let (rows, selected) = listed(&s);
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[selected], row("2026-12-10", 2, false));
}

#[test]
fn esc_and_ctrl_j_close_the_window_and_stop_the_audition() {
    let dir = days("history-window-close");
    let (_, mut s, window) = opened(&dir);
    keys(&window, &mut s, &[plain(Key::Space)]);
    auditions(&mut s);
    keys(&window, &mut s, &[plain(Key::Escape)]);
    assert!(s.history.is_none());
    assert_eq!(auditions(&mut s), [(0, Command::Stop)]);
    let (_, mut s, window) = opened(&dir);
    // The keyboard's window keys work in the history window.
    keys(&window, &mut s, &[(Key::J, Modifiers::CTRL)]);
    assert!(s.history.is_none());
}

#[test]
fn ctrl_j_opens_the_history_pane_with_the_keys_and_esc_closes_it() {
    let dir = days("history-pane-keys");
    let (ctx, mut s) = open();
    s.keep_history_in(dir);
    run(&ctx, &mut s, tap(Key::J, Modifiers::CTRL).to_vec(), true);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.focused(), Some(Pane::History));
    let (keyboard, history) = (s.dock.group(Pane::Keyboard), s.dock.group(Pane::History));
    assert_ne!(keyboard, history);
    assert_eq!(listed(&s).1, 0);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowDown, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(listed(&s).1, 1);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowUp, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(listed(&s).1, 0);
    // The pads have no keys meanwhile.
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert!(s.take_words().is_empty());
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(!s.dock.has(Pane::History) && s.history.is_none());
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(words(&mut s), [word(60, 80)]);
}

#[test]
fn space_in_simple_auditions_in_the_history_and_does_nothing_in_the_settings() {
    let dir = days("history-pane-space-simple");
    let (ctx, mut s) = open_simple();
    s.keep_history_in(dir);
    let space = || tap(Key::Space, Modifiers::NONE).to_vec();
    run(&ctx, &mut s, tap(Key::J, Modifiers::CTRL).to_vec(), true);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.focused(), Some(Pane::History));
    run(&ctx, &mut s, space(), true);
    assert!(matches!(auditions(&mut s)[..], [(0, Command::Play { .. })]));
    assert_eq!(s.take_random(), None);
    crate::keyboard::dock::open(&mut s, Pane::Settings, true);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.focused(), Some(Pane::Settings));
    run(&ctx, &mut s, space(), true);
    assert_eq!(s.take_random(), None);
}

#[test]
fn an_audition_stops_the_arpeggio_that_goes_on_without_its_keys() {
    let dir = days("history-pane-arpeggio");
    let (ctx, mut s) = open_simple();
    s.keep_history_in(dir);
    s.arpeggio.settings.hold = true;
    run(&ctx, &mut s, tap(Key::A, Modifiers::CTRL).to_vec(), true);
    run(&ctx, &mut s, tap(Key::Z, Modifiers::NONE).to_vec(), true);
    run(&ctx, &mut s, tap(Key::J, Modifiers::CTRL).to_vec(), true);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.focused(), Some(Pane::History));
    assert!(crate::keyboard::arpeggio::holds(&s));
    s.take_sent();
    let space = tap(Key::Space, Modifiers::NONE).to_vec();
    run(&ctx, &mut s, space, true);
    let sent = s.take_sent();
    use crate::engine::arpeggio::Command::Stop;
    assert!(
        matches!(
            sent[..],
            [
                (0, Sent::Arpeggio(Stop)),
                (0, Sent::Audition(Command::Play { .. }))
            ]
        ),
        "{sent:?}"
    );
}
