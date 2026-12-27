//! Folding a group into a strip, and F6 / Shift+F6 / Ctrl+F6 / Ctrl+Shift+F6.
use super::*;
use crate::keyboard::dock::{Pane, TAB_BAR};

fn ctrl(k: Key) -> Vec<egui::Event> {
    tap(k, Modifiers::CTRL).to_vec()
}

/// Where the tabs holding `pane` were drawn last.
fn group(s: &Session, pane: Pane) -> egui::Rect {
    let group = s.dock.group(pane).unwrap();
    s.dock.tree.tiles.rect(group).unwrap()
}

fn click(ctx: &egui::Context, s: &mut Session, at: egui::Pos2) {
    run(ctx, s, pointer(at, Some(true)), true);
    run(ctx, s, pointer(at, Some(false)), true);
    run(ctx, s, vec![], true);
}

/// The middles of the chevrons painted.
fn chevrons(output: &egui::FullOutput) -> Vec<egui::Pos2> {
    (output.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Path(p) if p.points.len() == 3 && p.stroke.width == 1.75 => {
                Some(p.points[1])
            }
            _ => None,
        })
        .collect()
}

/// Whether a tap of Z sounds C4.
fn z_sounds(ctx: &egui::Context, s: &mut Session) -> bool {
    run(ctx, s, vec![press(Key::Z)], true);
    run(ctx, s, vec![release(Key::Z)], true);
    let words = words(s);
    assert!(words.is_empty() || words.len() == 2, "{words:?}");
    !words.is_empty()
}

#[test]
fn the_piano_folds_by_its_chevron_and_the_keyboard_takes_the_height_left() {
    let (ctx, mut s) = open();
    // One group: nothing to fold.
    crate::keyboard::dock::close(&mut s, Pane::Chain);
    run(&ctx, &mut s, vec![], true);
    assert!(chevrons(&run(&ctx, &mut s, vec![], true)).is_empty());
    run(&ctx, &mut s, ctrl(Key::Period), true);
    let output = run(&ctx, &mut s, vec![], true);
    let piano = group(&s, Pane::Piano);
    let button = piano.min + egui::Vec2::splat(TAB_BAR / 2.0);
    let marks = chevrons(&output);
    assert_eq!(marks.len(), 2, "{marks:?}");
    assert!(marks.iter().any(|m| m.distance(button) < 6.0), "{marks:?}");
    click(&ctx, &mut s, button);
    assert!(s.dock.is_folded(Pane::Piano));
    let height = window_size(&ctx).y;
    let (keyboard, strip) = (group(&s, Pane::Keyboard), group(&s, Pane::Piano));
    assert!((strip.height() - TAB_BAR).abs() < 1.0, "{strip:?}");
    assert!(
        (keyboard.height() - (height - TAB_BAR - 1.0)).abs() < 1.0,
        "{keyboard:?} in {height}"
    );
    // The strip unfolds it.
    click(&ctx, &mut s, strip.center());
    assert!(!s.dock.is_folded(Pane::Piano));
    let unfolded = group(&s, Pane::Piano);
    assert!(unfolded.height() > 100.0, "{unfolded:?}");
}

#[test]
fn f6_moves_the_keys_between_groups_and_ctrl_f6_folds_the_focused_one() {
    let (ctx, mut s) = open();
    let f6 = |m| tap(Key::F6, m).to_vec();
    run(
        &ctx,
        &mut s,
        [ctrl(Key::Period), ctrl(Key::Comma)].concat(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    // The effects above the keyboard with the settings at its right, the piano below both.
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    assert!(z_sounds(&ctx, &mut s));
    for (pane, sounds) in [
        (Pane::Settings, false),
        (Pane::Piano, true),
        (Pane::Chain, true),
    ] {
        run(&ctx, &mut s, f6(Modifiers::NONE), true);
        assert_eq!(s.dock.focused(), Some(pane));
        assert_eq!(z_sounds(&ctx, &mut s), sounds, "{pane:?}");
    }
    run(&ctx, &mut s, f6(Modifiers::NONE), true);
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    for _ in 0..2 {
        run(&ctx, &mut s, f6(Modifiers::SHIFT), true);
    }
    assert_eq!(s.dock.focused(), Some(Pane::Piano));
    // Folding the piano sends the keys to the next open group, round to the first.
    run(&ctx, &mut s, f6(Modifiers::CTRL), true);
    assert!(s.dock.is_folded(Pane::Piano));
    assert_eq!(s.dock.focused(), Some(Pane::Chain));
    assert!(z_sounds(&ctx, &mut s));
    // F6 passes over the strip.
    for pane in [Pane::Keyboard, Pane::Settings, Pane::Chain] {
        run(&ctx, &mut s, f6(Modifiers::NONE), true);
        assert_eq!(s.dock.focused(), Some(pane));
    }
}

#[test]
fn with_every_group_folded_no_pad_sounds_but_the_window_keys_work() {
    let (ctx, mut s) = open();
    let f6 = |m| tap(Key::F6, m).to_vec();
    run(&ctx, &mut s, ctrl(Key::Period), true);
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, f6(Modifiers::CTRL), true);
    for pane in [Pane::Piano, Pane::Chain] {
        assert_eq!(s.dock.focused(), Some(pane));
        run(&ctx, &mut s, f6(Modifiers::CTRL), true);
    }
    assert!(WITH_PIANO.iter().all(|&pane| s.dock.is_folded(pane)));
    assert_eq!(s.dock.focused(), None);
    assert!(!z_sounds(&ctx, &mut s));
    run(&ctx, &mut s, ctrl(Key::Comma), true);
    assert!(s.dock.has(Pane::Settings));
}

#[test]
fn the_finder_folds_the_piano_by_part_of_its_name() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, ctrl(Key::Period), true);
    run(&ctx, &mut s, vec![], true);
    let finder = tap(Key::F6, Modifiers::CTRL | Modifiers::SHIFT).to_vec();
    run(&ctx, &mut s, finder, true);
    assert!(s.dock.finding());
    // What is typed goes to the finder, not to the pads.
    let typed: Vec<_> = [Key::P, Key::I, Key::A]
        .into_iter()
        .flat_map(|k| tap(k, Modifiers::NONE))
        .chain([egui::Event::Text("pia".into())])
        .collect();
    run(&ctx, &mut s, typed, true);
    assert!(words(&mut s).is_empty());
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(!s.dock.finding());
    assert!(s.dock.is_folded(Pane::Piano) && !s.dock.is_folded(Pane::Keyboard));
    assert!(words(&mut s).is_empty());
}

#[test]
fn opening_a_folded_pane_again_unfolds_it() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, ctrl(Key::J), true);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.focused(), Some(Pane::History));
    run(&ctx, &mut s, tap(Key::F6, Modifiers::CTRL).to_vec(), true);
    assert!(s.dock.is_folded(Pane::History));
    // Closed while folded, the history opens unfolded.
    run(&ctx, &mut s, ctrl(Key::J), true);
    assert!(!s.dock.has(Pane::History));
    run(&ctx, &mut s, ctrl(Key::J), true);
    assert!(!s.dock.is_folded(Pane::History));
    assert_eq!(s.dock.focused(), Some(Pane::History));
}
