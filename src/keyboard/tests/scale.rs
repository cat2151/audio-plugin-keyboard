use super::*;
use crate::keyboard::{dock::TAB_BAR, piano};

/// The `=` pad, at the right end of the widest row.
const EQUALS: Pad = Pad::Row { row: 3, column: 12 };

/// A session past its first frame in a window of the keyboard alone, whose pane is `pane`.
fn open_in(pane: egui::Vec2) -> (egui::Context, Session) {
    let ctx = egui::Context::default();
    let size = pane + egui::vec2(0.0, TAB_BAR);
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("test-window-size"), size));
    let mut s = Session::new(|_| false);
    crate::keyboard::dock::close(&mut s, Pane::Chain);
    run(&ctx, &mut s, vec![], true);
    (ctx, s)
}

fn side(s: &Session) -> egui::Vec2 {
    s.pad_rect(Z).unwrap().size()
}

#[test]
fn pads_keep_their_size_in_a_pane_of_the_default_size() {
    let (_, s) = open_in(window::PANE);
    assert_eq!(side(&s), egui::vec2(46.0, 46.0));
}

#[test]
fn pads_grow_square_to_fill_a_pane_twice_as_large() {
    let pane = window::PANE * 2.0;
    let (ctx, mut s) = open_in(pane);
    let output = run(&ctx, &mut s, vec![], true);
    let size = side(&s);
    assert_eq!(size.x, size.y);
    assert!(size.x >= 90.0, "{size:?}");
    let (z, equals) = (s.pad_rect(Z).unwrap(), s.pad_rect(EQUALS).unwrap());
    let one = s.pad_rect(Pad::Row { row: 3, column: 0 }).unwrap();
    // The stagger grows with the pads.
    assert_eq!(z.left() - one.left(), size.x * 1.25);
    let window = pane + egui::vec2(0.0, TAB_BAR);
    assert!(
        equals.right() <= window.x && z.bottom() <= window.y,
        "{equals:?} {z:?}"
    );
    // One more point a side would not fit across: the width limits a pane of this shape.
    assert!(window.x - equals.right() < 13.0 + 10.0, "{equals:?}");
    // The key and the note grow with the pad and stay inside it.
    let texts = texts(&output);
    let inside = |text: &str| texts.iter().find(|(t, r)| t == text && z.contains_rect(*r));
    let (_, key) = inside("z").unwrap_or_else(|| panic!("{texts:?}"));
    assert!(key.height() > 15.0, "{key:?}");
    assert!(inside("C4").is_some(), "{texts:?}");
}

#[test]
fn a_pane_only_wider_leaves_the_pads_as_they_are() {
    let (_, s) = open_in(egui::vec2(window::PANE.x * 2.0, window::PANE.y));
    assert_eq!(side(&s), egui::vec2(46.0, 46.0));
}

#[test]
fn a_pane_only_taller_grows_the_pads_only_to_its_width() {
    let (_, s) = open_in(egui::vec2(window::PANE.x, window::PANE.y * 2.0));
    let size = side(&s);
    // The default pane leaves a little room across the widest row.
    assert!(size.x > 46.0 && size.x < 46.0 * 1.2, "{size:?}");
}

#[test]
fn a_grown_pad_sounds_where_it_is_drawn() {
    let (ctx, mut s) = open_in(window::PANE * 2.0);
    let x = s.pad_rect(X).unwrap();
    assert!(x.width() > 46.0);
    run(&ctx, &mut s, pointer(x.center(), Some(true)), true);
    assert_eq!(words(&mut s), [word(62, 80)]);
    run(&ctx, &mut s, pointer(x.center(), Some(false)), true);
    assert_eq!(words(&mut s), [word(62, 0)]);
    // The right end of the widest row, far past where it is in a pane of the default size.
    let equals = s.pad_rect(EQUALS).unwrap();
    run(&ctx, &mut s, pointer(equals.center(), Some(true)), true);
    assert_eq!(words(&mut s).len(), 1);
    assert_eq!(s.recorder.held_pads().collect::<Vec<_>>(), [EQUALS]);
}

/// The piano alone, drawn in a pane of `pane`.
fn piano_in(s: &mut Session, ctx: &egui::Context, pane: egui::Vec2) -> egui::FullOutput {
    let show = |ui: &mut egui::Ui, s: &mut Session| piano::show(ui, s);
    super::dock::draw(ctx, s, pane, vec![], show)
}

/// The white key under C4, with the half point its face leaves.
fn c4(output: &egui::FullOutput) -> egui::Rect {
    let keys = super::dock::white_keys(output);
    assert_eq!(keys.len(), 52);
    keys[23].0.expand(0.5)
}

#[test]
fn piano_keys_keep_their_size_in_a_pane_of_the_default_size() {
    let (_, mut s) = open();
    let ctx = egui::Context::default();
    assert_eq!(
        c4(&piano_in(&mut s, &ctx, piano::SIZE)).size(),
        piano::WHITE
    );
}

#[test]
fn piano_keys_grow_in_shape_to_fill_a_pane_twice_as_large() {
    let (_, mut s) = open();
    let ctx = egui::Context::default();
    let pane = piano::SIZE * 2.0;
    let output = piano_in(&mut s, &ctx, pane);
    let key = c4(&output);
    assert_eq!(key.size(), egui::vec2(36.0, 200.0));
    let last = super::dock::white_keys(&output).last().unwrap().0;
    assert!(
        last.right() <= pane.x && last.bottom() <= pane.y,
        "{last:?}"
    );
    // The key cap and the octave's name grow with the key and stay inside it.
    let texts = texts(&output);
    let inside = |text: &str| {
        texts
            .iter()
            .find(|(t, r)| t == text && key.contains_rect(*r))
    };
    let (_, cap) = inside("z").unwrap_or_else(|| panic!("{texts:?}"));
    assert!(cap.height() > 11.0, "{cap:?}");
    assert!(inside("C4").is_some(), "{texts:?}");
}

#[test]
fn a_piano_pane_only_wider_or_only_taller_leaves_the_keys_as_they_are() {
    let (_, mut s) = open();
    let ctx = egui::Context::default();
    for pane in [
        egui::vec2(piano::SIZE.x * 2.0, piano::SIZE.y),
        egui::vec2(piano::SIZE.x, piano::SIZE.y * 2.0),
    ] {
        let key = c4(&piano_in(&mut s, &ctx, pane));
        assert_eq!(key.size(), piano::WHITE, "{pane:?}");
    }
}

#[test]
fn a_grown_piano_key_sounds_where_it_is_drawn() {
    let (_, mut s) = open();
    let ctx = egui::Context::default();
    let pane = piano::SIZE * 2.0;
    let show = |ui: &mut egui::Ui, s: &mut Session| piano::show(ui, s);
    let key = c4(&piano_in(&mut s, &ctx, pane));
    // Low on the key, past where a key of the default size ends.
    let at = key.center_bottom() - egui::vec2(0.0, 10.0);
    assert!(at.y > piano::SIZE.y, "{at:?}");
    super::dock::draw(&ctx, &mut s, pane, pointer(at, Some(true)), show);
    assert_eq!(words(&mut s), [word(60, 80)]);
    super::dock::draw(&ctx, &mut s, pane, pointer(at, Some(false)), show);
    assert_eq!(words(&mut s), [word(60, 0)]);
}

#[test]
fn the_docked_piano_grows_with_the_window() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::Period, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    let grown = window_size(&ctx) * 2.0;
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("test-window-size"), grown));
    run(&ctx, &mut s, vec![], true);
    let output = run(&ctx, &mut s, vec![], true);
    let key = c4(&output);
    let piano = s
        .dock
        .tree
        .tiles
        .rect(s.dock.group(Pane::Piano).unwrap())
        .unwrap();
    assert!(key.width() > piano::WHITE.x, "{key:?} in {piano:?}");
    assert!(piano.contains_rect(key), "{key:?} in {piano:?}");
    run(&ctx, &mut s, pointer(key.center(), Some(true)), true);
    assert_eq!(words(&mut s), [word(60, 80)]);
}
