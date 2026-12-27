//! `Rnd` in the Simple view: where the Space bar is, lit while Space or the mouse holds it.
use super::*;
use crate::keyboard::view::View;

const C: Pad = Pad::Row { row: 0, column: 2 };
const N: Pad = Pad::Row { row: 0, column: 5 };
const GRAY: egui::Color32 = egui::Color32::from_gray(210);

/// The face under the only `Rnd` drawn: its button's rect, its fill, and whether all of it is
/// inside its clip.
fn rnd(output: &egui::FullOutput) -> (egui::Rect, egui::Color32, bool) {
    let shown = texts(output);
    let labels: Vec<_> = shown.iter().filter(|(t, _)| t.starts_with("Rnd")).collect();
    let [(_, label)] = labels[..] else {
        panic!("{labels:?}");
    };
    let faces = output.shapes.iter().filter_map(|c| match &c.shape {
        egui::Shape::Rect(r) if r.rect.contains_rect(*label) && r.fill.a() > 0 => Some((
            r.rect.expand(1.0),
            r.fill,
            c.clip_rect.contains_rect(r.rect),
        )),
        _ => None,
    });
    faces
        .min_by(|a, b| a.0.area().total_cmp(&b.0.area()))
        .expect("the face of Rnd")
}

fn fill(output: &egui::FullOutput) -> egui::Color32 {
    rnd(output).1
}

fn close_to(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.1
}

fn keyboard_pane(s: &Session) -> egui::Rect {
    let group = s.dock.group(Pane::Keyboard).unwrap();
    s.dock.tree.tiles.rect(group).unwrap()
}

fn resize(ctx: &egui::Context, size: egui::Vec2) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("test-window-size"), size));
}

#[test]
fn rnd_is_under_the_pads_from_c_to_n() {
    let (ctx, mut s) = open_simple();
    let (bar, color, _) = rnd(&run(&ctx, &mut s, vec![], true));
    let (c, n) = (s.pad_rect(C).unwrap(), s.pad_rect(N).unwrap());
    assert!(bar.top() >= c.bottom() - 0.1, "{bar:?} {c:?}");
    assert!(close_to(bar.left(), c.left()), "{bar:?} {c:?}");
    assert!(close_to(bar.right(), n.right()), "{bar:?} {n:?}");
    assert!(close_to(bar.height(), c.height() * 0.6), "{bar:?}");
    assert_eq!(color, GRAY);

    while s.settings().mode != Mode::Letters {
        run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    }
    let (one_row, _, _) = rnd(&run(&ctx, &mut s, vec![], true));
    let letter = s.pad_rect(Pad::Letter(0)).unwrap();
    assert!(one_row.top() >= letter.bottom() - 0.1, "{one_row:?}");
    assert!(close_to(one_row.left(), bar.left()), "{one_row:?} {bar:?}");
    assert!(close_to(one_row.right(), bar.right()));
}

#[test]
fn rnd_fits_the_default_window_under_a_macro_row_and_grows_with_the_window() {
    let (ctx, mut s) = open_simple();
    assert_eq!(window_size(&ctx), SIZE);
    let (without, ..) = rnd(&run(&ctx, &mut s, vec![], true));
    s.set_patch(0, super::macros::surge());
    run(&ctx, &mut s, vec![], true);
    let (bar, _, unclipped) = rnd(&run(&ctx, &mut s, vec![], true));
    assert!(bar.top() > without.top(), "the Macro row is shown");
    assert_eq!(bar.size(), without.size(), "the pads keep their size");
    assert!(unclipped, "{bar:?}");
    let pane = keyboard_pane(&s);
    assert!(pane.contains_rect(bar), "{bar:?} in {pane:?}");

    let pad = s.pad_rect(Z).unwrap();
    resize(&ctx, egui::vec2(SIZE.x * 1.4, SIZE.y * 1.3));
    run(&ctx, &mut s, vec![], true);
    let (grown, _, unclipped) = rnd(&run(&ctx, &mut s, vec![], true));
    assert!(s.pad_rect(Z).unwrap().width() > pad.width());
    assert!(grown.width() > bar.width() && grown.height() > bar.height());
    assert!(unclipped && keyboard_pane(&s).contains_rect(grown));
}

#[test]
fn rnd_is_lit_while_space_is_held() {
    let (ctx, mut s) = open_simple();
    for z in [false, true] {
        if z {
            run(&ctx, &mut s, vec![press(Key::Z)], true);
        }
        let output = run(&ctx, &mut s, vec![press(Key::Space)], true);
        assert_eq!(fill(&output), window::RECORDING);
        let output = run(&ctx, &mut s, vec![], true);
        assert_eq!(fill(&output), window::RECORDING, "still held");
        let output = run(&ctx, &mut s, vec![release(Key::Space)], true);
        assert_eq!(fill(&output), GRAY);
        assert_eq!(s.recorder.held(Z), z);
    }
    // Where Space asks for no random patch.
    let shift_space = vec![
        egui::Event::ModifiersChanged(Modifiers::SHIFT),
        key(Key::Space, true, Modifiers::SHIFT),
    ];
    let output = run(&ctx, &mut s, shift_space, true);
    assert_eq!(fill(&output), GRAY);
}

#[test]
fn rnd_goes_dark_when_the_window_loses_the_focus() {
    let (ctx, mut s) = open_simple();
    let output = run(&ctx, &mut s, vec![press(Key::Space)], true);
    assert_eq!(fill(&output), window::RECORDING);
    let lost = vec![egui::Event::WindowFocused(false)];
    assert_eq!(fill(&run(&ctx, &mut s, lost, false)), GRAY);
    assert_eq!(fill(&run(&ctx, &mut s, vec![], false)), GRAY);
}

#[test]
fn rnd_stays_dark_while_space_goes_elsewhere() {
    // The palette's search, the finder and the History pane take Space for themselves.
    for (k, modifiers) in [
        (Key::P, Modifiers::CTRL | Modifiers::SHIFT),
        (Key::F6, Modifiers::CTRL | Modifiers::SHIFT),
        (Key::J, Modifiers::CTRL),
    ] {
        let (ctx, mut s) = open_simple();
        // The finder opens with two groups.
        let piano = tap(Key::Period, Modifiers::CTRL).to_vec();
        run(&ctx, &mut s, piano, true);
        run(&ctx, &mut s, vec![], true);
        run(&ctx, &mut s, tap(k, modifiers).to_vec(), true);
        run(&ctx, &mut s, vec![], true);
        let output = run(&ctx, &mut s, vec![press(Key::Space)], true);
        assert_eq!(fill(&output), GRAY, "{k:?}");
        assert_eq!(s.take_random(), None, "{k:?}");
    }
}

#[test]
fn a_click_then_space_ask_once_each() {
    let (ctx, mut s) = open_simple();
    let at = rnd(&run(&ctx, &mut s, vec![], true)).0.center();
    let output = run(&ctx, &mut s, pointer(at, Some(true)), true);
    assert_eq!(fill(&output), window::RECORDING, "held by the mouse");
    assert_eq!(s.take_random(), None);
    let output = run(&ctx, &mut s, pointer(at, Some(false)), true);
    assert_eq!(s.take_random(), Some(0));
    assert_eq!(fill(&output), GRAY);
    run(&ctx, &mut s, vec![press(Key::Space)], true);
    assert_eq!(s.take_random(), Some(0));
    for events in [vec![release(Key::Space)], vec![]] {
        run(&ctx, &mut s, events, true);
        assert_eq!(s.take_random(), None);
    }
    assert!(words(&mut s).is_empty(), "no pad sounds");
}

#[test]
fn rnd_names_its_keys_in_its_tooltip() {
    for (view, keys) in [(View::Simple, "Space / F2"), (View::Full, "F2")] {
        let (ctx, mut s) = open_simple();
        s.view = view;
        run(&ctx, &mut s, vec![], true);
        let at = rnd(&run(&ctx, &mut s, vec![], true)).0.center();
        run(&ctx, &mut s, pointer(at, None), true);
        let shown = (0..120).any(|_| {
            let output = run(&ctx, &mut s, vec![], true);
            let texts = texts(&output);
            ["Random patch", keys]
                .iter()
                .all(|tip| texts.iter().any(|(t, _)| t == tip))
        });
        assert!(shown, "{view:?}");
    }
}

#[test]
fn full_keeps_rnd_on_the_led_row_and_dark() {
    let (ctx, mut s) = open();
    let output = run(&ctx, &mut s, vec![], true);
    let (before, color, _) = rnd(&output);
    let browse = texts(&output).into_iter().find(|(t, _)| t == "browse");
    let browse = browse.unwrap().1;
    assert!(before.y_range().contains(browse.center().y));
    let one = s.pad_rect(Pad::Row { row: 3, column: 0 }).unwrap();
    assert!(before.bottom() <= one.top());
    let output = run(&ctx, &mut s, vec![press(Key::Space)], true);
    assert!(s.armed());
    let (after, held, _) = rnd(&output);
    assert_eq!((after, held), (before, color));
}

#[test]
fn rnd_stays_dark_under_an_open_menu() {
    let (ctx, mut s) = open_simple();
    super::float::click_text(&ctx, &mut s, "☰", egui::PointerButton::Primary);
    assert!(egui::Popup::is_any_open(&ctx));
    let output = run(&ctx, &mut s, vec![press(Key::Space)], true);
    assert_eq!(fill(&output), GRAY);
    assert_eq!(s.take_random(), None);
}
