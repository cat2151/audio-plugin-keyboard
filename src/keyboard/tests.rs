use super::dock::Pane;
use super::*;
use crate::{
    engine::keys::word,
    recording::{Mode, Pad},
};
use egui::{Key, Modifiers};

const Z: Pad = Pad::Row { row: 0, column: 0 };
const X: Pad = Pad::Row { row: 0, column: 1 };
/// The panes of the default layout, and with the piano opened, in tree order.
const DEFAULT: [Pane; 2] = [Pane::Chain, Pane::Keyboard];
const WITH_PIANO: [Pane; 3] = [Pane::Chain, Pane::Keyboard, Pane::Piano];

/// A key whose physical position matches its US letter, as on the measured Japanese keyboard.
fn key(key: Key, pressed: bool, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers,
    }
}

fn press(k: Key) -> egui::Event {
    key(k, true, Modifiers::NONE)
}

fn release(k: Key) -> egui::Event {
    key(k, false, Modifiers::NONE)
}

/// Pressed and released: a key pressed again while down arrives as a repeat.
fn tap(k: Key, modifiers: Modifiers) -> [egui::Event; 2] {
    [key(k, true, modifiers), key(k, false, modifiers)]
}

/// The window's inner size: `SIZE`, then what the app last asked for, as a native window
/// follows it.
fn window_size(ctx: &egui::Context) -> egui::Vec2 {
    ctx.data(|d| d.get_temp(egui::Id::unique("test-window-size")))
        .unwrap_or(SIZE)
}

fn run(
    ctx: &egui::Context,
    s: &mut Session,
    events: Vec<egui::Event>,
    focused: bool,
) -> egui::FullOutput {
    let size = window_size(ctx);
    let mut output = ctx.run_ui(
        egui::RawInput {
            events,
            focused,
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        },
        |ui| frame(ui, s),
    );
    // No renderer takes the font atlas.
    output.textures_delta.clear();
    let asked = output
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .into_iter()
        .flat_map(|v| &v.commands)
        .filter_map(|c| match c {
            egui::ViewportCommand::InnerSize(size) => Some(*size),
            _ => None,
        })
        .next_back();
    if let Some(size) = asked {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("test-window-size"), size));
    }
    output
}

/// A session past its first frame, which egui draws twice, in the Full view that reaches
/// every control.
fn open() -> (egui::Context, Session) {
    let (ctx, mut s) = open_simple();
    s.view = crate::keyboard::view::View::Full;
    run(&ctx, &mut s, vec![], true);
    (ctx, s)
}

/// A new session past its first frame, in the view it starts in.
fn open_simple() -> (egui::Context, Session) {
    let ctx = egui::Context::default();
    let mut s = Session::new(|_| false);
    run(&ctx, &mut s, vec![], true);
    (ctx, s)
}

/// Clicks the keyboard pane off its pads, which sends the keys to it.
fn focus_keyboard(ctx: &egui::Context, s: &mut Session) {
    let group = s.dock.group(Pane::Keyboard).unwrap();
    let rect = s.dock.tree.tiles.rect(group).unwrap();
    let at = rect.right_bottom() - egui::vec2(10.0, 10.0);
    run(ctx, s, pointer(at, Some(true)), true);
    run(ctx, s, pointer(at, Some(false)), true);
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
}

fn words(s: &mut Session) -> Vec<u32> {
    s.take_words()
        .into_iter()
        .map(|(lane, w)| {
            assert_eq!(lane, 0);
            w
        })
        .collect()
}

fn pointer(at: egui::Pos2, pressed: Option<bool>) -> Vec<egui::Event> {
    let mut events = vec![egui::Event::PointerMoved(at)];
    events.extend(pressed.map(|pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }));
    events
}

/// The fill of the rounded face painted for `pad`.
fn face(output: &egui::FullOutput, s: &Session, pad: Pad) -> egui::Color32 {
    let rect = s.pad_rect(pad).unwrap().shrink(1.0);
    output
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.rect == rect => Some(r.fill),
            _ => None,
        })
        .unwrap()
}

/// Every text painted, with where its galley sits.
fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    output
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.visual_bounding_rect())),
            _ => None,
        })
        .collect()
}

#[test]
fn z_sounds_c4_until_released_and_repeats_add_nothing() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    // The first press of the 80 -> 127 velocity sweep.
    assert_eq!(words(&mut s), [word(60, 80)]);
    let repeat = egui::Event::Key {
        key: Key::Z,
        physical_key: Some(Key::Z),
        pressed: true,
        repeat: true,
        modifiers: Modifiers::NONE,
    };
    run(&ctx, &mut s, vec![repeat, press(Key::Z)], true);
    assert!(words(&mut s).is_empty());
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert_eq!(words(&mut s), [word(60, 0)]);
}

#[test]
fn modified_presses_do_not_sound_but_modified_releases_stop() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, vec![key(Key::Z, true, Modifiers::CTRL)], true);
    assert!(words(&mut s).is_empty());
    run(&ctx, &mut s, vec![press(Key::X)], true);
    assert_eq!(words(&mut s), [word(62, 80)]);
    run(
        &ctx,
        &mut s,
        vec![key(Key::X, false, Modifiers::SHIFT)],
        true,
    );
    assert_eq!(words(&mut s), [word(62, 0)]);
}

#[test]
fn losing_the_focus_stops_every_held_key() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, vec![press(Key::Z), press(Key::X)], true);
    words(&mut s);
    run(&ctx, &mut s, vec![], false);
    let mut stopped = words(&mut s);
    stopped.sort_unstable();
    assert_eq!(stopped, [word(60, 0), word(62, 0)]);
    assert!(s.recorder.held_pads().next().is_none());
}

#[test]
fn a_mouse_press_sounds_its_pad_and_follows_a_drag_to_the_next() {
    let (ctx, mut s) = open();
    let (z, x) = (s.pad_rect(Z).unwrap(), s.pad_rect(X).unwrap());
    run(&ctx, &mut s, pointer(z.center(), Some(true)), true);
    assert_eq!(words(&mut s), [word(60, 80)]);
    run(&ctx, &mut s, pointer(x.center(), None), true);
    assert_eq!(words(&mut s), [word(60, 0), word(62, 86)]);
    // The pad the mouse holds outlives the focus.
    run(&ctx, &mut s, vec![], false);
    assert!(words(&mut s).is_empty());
    run(&ctx, &mut s, pointer(x.center(), Some(false)), true);
    assert_eq!(words(&mut s), [word(62, 0)]);
}

#[test]
fn up_moves_the_range_an_octave() {
    let (ctx, mut s) = open();
    let arrow = |k| tap(k, Modifiers::NONE);
    let events = [arrow(Key::ArrowUp).to_vec(), vec![press(Key::Z)]].concat();
    run(&ctx, &mut s, events, true);
    assert_eq!(words(&mut s), [word(72, 80)]);
    let down = [arrow(Key::ArrowDown), arrow(Key::ArrowDown)].concat();
    run(&ctx, &mut s, [vec![release(Key::Z)], down].concat(), true);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(words(&mut s), [word(72, 0), word(48, 86)]);
}

#[test]
fn tab_plays_triads_and_shift_tab_goes_back() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    assert_eq!(s.settings().mode, Mode::Triad);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(words(&mut s), [word(48, 80), word(52, 80), word(55, 80)]);
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::SHIFT).to_vec(), true);
    assert_eq!(s.settings().mode, Mode::Note);
}

#[test]
fn ctrl_keys_step_the_tonic_scale_and_bases() {
    let (ctx, mut s) = open();
    let ctrl = |k| tap(k, Modifiers::CTRL);
    let back = |k| tap(k, Modifiers::CTRL | Modifiers::SHIFT);
    run(&ctx, &mut s, [ctrl(Key::K), ctrl(Key::K)].concat(), true);
    assert_eq!(s.settings().key().tonic, 2);
    assert_eq!(s.settings().note_base, 62);
    let events = [back(Key::K), back(Key::K), ctrl(Key::M)].concat();
    run(&ctx, &mut s, events, true);
    assert_eq!(
        s.settings().key().scale,
        crate::recording::Scale::MinorPentatonic
    );
    // C minor pentatonic above C4: E♭4.
    run(&ctx, &mut s, ctrl(Key::N).to_vec(), true);
    assert_eq!(s.settings().note_base, 63);
    run(&ctx, &mut s, ctrl(Key::H).to_vec(), true);
    // The chord base row is dim outside chord mode.
    assert_eq!(s.settings().chord_base, 48);
    let events = [tap(Key::Tab, Modifiers::NONE), ctrl(Key::H)].concat();
    run(&ctx, &mut s, events, true);
    // The root above C: E flat, past the diminished D.
    assert_eq!(s.settings().chord_base, 51);
    assert!(words(&mut s).is_empty());
}

#[test]
fn the_tonic_pad_is_yellow_and_a_held_pad_pink() {
    let (ctx, mut s) = open();
    let output = run(&ctx, &mut s, vec![press(Key::X)], true);
    assert_eq!(face(&output, &s, Z), window::TONIC);
    assert_eq!(face(&output, &s, X), window::RECORDING);
    let other = Pad::Row { row: 0, column: 2 };
    assert_eq!(face(&output, &s, other), egui::Color32::from_gray(210));
}

#[test]
fn pads_are_staggered_46_point_squares_with_key_and_note() {
    let (ctx, mut s) = open_simple();
    let output = run(&ctx, &mut s, vec![], true);
    let z = s.pad_rect(Z).unwrap();
    assert_eq!(z.size(), egui::vec2(46.0, 46.0));
    let a = s.pad_rect(Pad::Row { row: 1, column: 0 }).unwrap();
    let one = s.pad_rect(Pad::Row { row: 3, column: 0 }).unwrap();
    assert_eq!(z.left() - one.left(), 46.0 * 1.25);
    assert_eq!(a.left() - one.left(), 46.0 * 0.75);
    assert_eq!(z.top() - a.bottom(), 0.0);
    assert_eq!(
        s.pad_rect(Pad::Row { row: 3, column: 12 }).unwrap().width(),
        46.0
    );
    let texts = texts(&output);
    let inside = |text: &str| texts.iter().any(|(t, r)| t == text && z.contains_rect(*r));
    assert!(inside("z") && inside("C4"), "{texts:?}");
    // Everything fits the window, the last row included.
    assert!(z.bottom() <= SIZE.y);
}

#[test]
fn letters_mode_plays_white_keys_on_one_row() {
    let (ctx, mut s) = open();
    for _ in 0..5 {
        run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    }
    assert_eq!(s.settings().mode, Mode::Letters);
    run(&ctx, &mut s, vec![press(Key::E)], true);
    assert_eq!(words(&mut s), [word(64, 80)]);
    assert!(s.pad_rect(Pad::Letter(6)).is_some() && s.pad_rect(Z).is_none());
}

#[test]
fn the_frame_is_gray_until_recording() {
    let (ctx, mut s) = open();
    let output = run(&ctx, &mut s, vec![], true);
    let gray = egui::Stroke::new(2.0, egui::Color32::from_gray(90));
    assert!(output.shapes.iter().any(|c| matches!(
        &c.shape,
        egui::Shape::Rect(r) if r.stroke == gray
    )));
}

#[test]
fn the_error_shows_below_the_pads() {
    let (ctx, mut s) = open();
    s.fail("cannot open the instrument".into());
    let output = run(&ctx, &mut s, vec![], true);
    let z = s.pad_rect(Z).unwrap();
    let (_, at) = texts(&output)
        .into_iter()
        .find(|(t, _)| t == "cannot open the instrument")
        .unwrap();
    assert!(at.top() >= z.bottom());
}

mod analysis;
mod arpeggio;
mod browse;
mod chain_pane;
mod containers;
mod dock;
mod dock_languages;
mod effect_keys;
mod effect_row;
mod effects;
mod errors;
mod expression;
mod float;
mod fold;
mod help;
mod history;
mod kit;
mod languages;
mod layout_file;
mod layout_picker;
mod macros;
mod naming;
mod palette;
mod phrase;
mod random;
mod repeat;
mod resume;
mod scale;
mod space_bar;
mod takes;
mod view;
