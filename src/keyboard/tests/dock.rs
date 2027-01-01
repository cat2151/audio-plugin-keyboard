//! The panes beside the keyboard, and the settings and piano drawn and keyed headless.
use super::*;
use crate::keyboard::{
    dock::{Pane, TAB_BAR},
    piano, settings_window,
    setup::{Item, bpm, shown},
    window::Pointer,
};
use crate::recording::Range;

const DOWN: (Key, Modifiers) = (Key::ArrowDown, Modifiers::NONE);
const UP: (Key, Modifiers) = (Key::ArrowUp, Modifiers::NONE);
const RIGHT: (Key, Modifiers) = (Key::ArrowRight, Modifiers::NONE);
const LEFT: (Key, Modifiers) = (Key::ArrowLeft, Modifiers::NONE);
const BIG: (Key, Modifiers) = (Key::ArrowRight, Modifiers::SHIFT);

/// Each key pressed and released in the focused settings window.
fn settings_keys(s: &mut Session, keys: &[(Key, Modifiers)]) {
    let events: Vec<_> = keys
        .iter()
        .flat_map(|&(k, m)| [key(k, true, m), key(k, false, m)])
        .collect();
    settings_window::keys(s, &events);
}

/// One frame of `body` in a window of `size`.
pub(super) fn draw(
    ctx: &egui::Context,
    s: &mut Session,
    size: egui::Vec2,
    events: Vec<egui::Event>,
    body: fn(&mut egui::Ui, &mut Session),
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            events,
            focused: true,
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| body(ui, s));
        },
    );
    output.textures_delta.clear();
    output
}

/// The window size the settings rows take.
fn measure(s: &mut Session) -> egui::Vec2 {
    let mut size = egui::Vec2::ZERO;
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000., 700.),
            )),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| size = settings_window::rows(ui, s));
        },
    );
    output.textures_delta.clear();
    size
}

pub(super) fn ctrl(k: Key) -> Vec<egui::Event> {
    tap(k, Modifiers::CTRL).to_vec()
}

/// Where the tabs holding `pane` were drawn last.
pub(super) fn group(s: &Session, pane: Pane) -> egui::Rect {
    let group = s.dock.group(pane).unwrap();
    s.dock.tree.tiles.rect(group).unwrap()
}

pub(super) fn click(ctx: &egui::Context, s: &mut Session, at: egui::Pos2) {
    run(ctx, s, pointer(at, Some(true)), true);
    run(ctx, s, pointer(at, Some(false)), true);
}

#[test]
fn ctrl_comma_and_ctrl_period_toggle_the_panes_from_the_keyboard() {
    let (ctx, mut s) = open();
    // The settings and the piano start closed; the piano is only for when it is asked for.
    assert_eq!(s.dock.panes(), DEFAULT);
    run(
        &ctx,
        &mut s,
        [ctrl(Key::Comma), ctrl(Key::Period)].concat(),
        true,
    );
    assert!(s.dock.has(Pane::Settings) && s.dock.has(Pane::Piano));
    // The same keys work in the settings; Esc closes it.
    settings_keys(&mut s, &[(Key::Period, Modifiers::CTRL)]);
    assert!(!s.dock.has(Pane::Piano));
    settings_keys(&mut s, &[(Key::Escape, Modifiers::NONE)]);
    assert_eq!(s.dock.panes(), DEFAULT);
    assert!(words(&mut s).is_empty());
}

/// The white keys painted, left to right: the 52 tall faces of one size, at any scale.
pub(super) fn white_keys(output: &egui::FullOutput) -> Vec<(egui::Rect, egui::Color32)> {
    let tall: Vec<_> = (output.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.rect.height() > r.rect.width() => Some((r.rect, r.fill)),
            _ => None,
        })
        .collect();
    let alike = |size: egui::Vec2| tall.iter().filter(|(r, _)| r.size() == size).count();
    let mut keys: Vec<_> = (tall.iter().copied())
        .filter(|(r, _)| alike(r.size()) == 52)
        .collect();
    keys.sort_by(|a, b| a.0.left().total_cmp(&b.0.left()));
    keys
}

#[test]
fn ctrl_period_opens_the_piano_below_the_keyboard_and_z_lights_its_c4() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, ctrl(Key::Period), true);
    // The window grows by what the piano takes.
    let grown = egui::vec2(piano::SIZE.x, SIZE.y + 1.0 + piano::SIZE.y + TAB_BAR);
    assert_eq!(window_size(&ctx), grown);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.panes(), WITH_PIANO);
    assert_ne!(s.dock.group(Pane::Keyboard), s.dock.group(Pane::Piano));
    let (keyboard, below) = (group(&s, Pane::Keyboard), group(&s, Pane::Piano));
    assert!(below.top() >= keyboard.bottom(), "{keyboard:?} {below:?}");
    // The pads keep their room.
    let room = Pane::Keyboard.room().y;
    assert!((keyboard.height() - room).abs() < 1.0, "{keyboard:?}");
    let output = run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(words(&mut s), [word(60, 80)]);
    let keys = white_keys(&output);
    assert_eq!(keys.len(), 52);
    // A0 B0, then seven white keys an octave up to B3: C4 is the 24th.
    let lit: Vec<_> = (keys.iter().enumerate())
        .filter(|(_, (_, fill))| *fill == window::RECORDING)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(lit, [23]);
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    run(&ctx, &mut s, ctrl(Key::Period), true);
    assert_eq!(s.dock.panes(), DEFAULT);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(window_size(&ctx).y, SIZE.y);
}

#[test]
fn ctrl_comma_opens_the_settings_on_the_right_leaving_the_keys_to_the_pads() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, ctrl(Key::Comma), true);
    run(&ctx, &mut s, vec![], true);
    let (keyboard, right) = (group(&s, Pane::Keyboard), group(&s, Pane::Settings));
    assert!(right.left() >= keyboard.right(), "{keyboard:?} {right:?}");
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert_eq!(words(&mut s), [word(60, 80), word(60, 0)]);
    // A click in the settings sends the keys there.
    click(&ctx, &mut s, right.right_bottom() - egui::vec2(20.0, 20.0));
    assert_eq!(s.dock.focused(), Some(Pane::Settings));
    let keys = [
        tap(Key::ArrowDown, Modifiers::NONE),
        tap(Key::ArrowRight, Modifiers::NONE),
    ];
    run(&ctx, &mut s, keys.concat(), true);
    assert_eq!((s.item, bpm(s.settings().tempo)), (Item::Bpm, 121));
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert!(words(&mut s).is_empty());
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(!s.dock.has(Pane::Settings));
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(words(&mut s), [word(60, 86)]);
}

/// The middles of the tab close buttons painted, each drawn as two crossed lines.
pub(super) fn crosses(output: &egui::FullOutput) -> Vec<egui::Pos2> {
    let mut middles: Vec<_> = (output.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::LineSegment { points: [a, b], .. } if a.x != b.x && a.y != b.y => {
                Some(egui::Rect::from_two_pos(*a, *b).center())
            }
            _ => None,
        })
        .collect();
    middles.dedup_by(|a, b| a.distance(*b) < 1.0);
    middles
}

#[test]
fn only_the_keyboard_tab_has_no_close_button() {
    let (ctx, mut s) = open();
    let output = run(&ctx, &mut s, vec![], true);
    let [chain] = crosses(&output)[..] else {
        panic!("{:?}", crosses(&output));
    };
    assert!(group(&s, Pane::Chain).contains(chain), "{chain:?}");
    run(&ctx, &mut s, ctrl(Key::Comma), true);
    let output = run(&ctx, &mut s, vec![], true);
    let crosses = crosses(&output);
    let settings = group(&s, Pane::Settings);
    assert_eq!(crosses.len(), 2, "{crosses:?}");
    let cross = crosses.iter().find(|c| settings.contains(**c));
    let cross = *cross.unwrap_or_else(|| panic!("{crosses:?} {settings:?}"));
    click(&ctx, &mut s, cross);
    assert_eq!(s.dock.panes(), DEFAULT);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(window_size(&ctx).x, SIZE.x);
}

#[test]
fn arrows_choose_rows_and_change_values_skipping_dim_rows() {
    let (_, mut s) = open();
    // One container: Free hides the loop length, so ↓ skips it.
    assert_eq!(s.item, Item::Range);
    settings_keys(&mut s, &[DOWN]);
    assert_eq!(s.item, Item::Bpm);
    settings_keys(&mut s, &[UP, UP]);
    assert_eq!(s.item, Item::Range);
    // Shift+→ steps the measures by four and the BPM by ten.
    settings_keys(&mut s, &[RIGHT, DOWN, RIGHT, BIG]);
    assert_eq!(s.settings().range, Range::Loop { measures: 9 });
    settings_keys(&mut s, &[DOWN, RIGHT, BIG]);
    assert_eq!(bpm(s.settings().tempo), 131);
    settings_keys(&mut s, &[DOWN, DOWN, LEFT]);
    assert_eq!(s.settings().mode, Mode::Letters);
    // Letters dim every pitch row but the note base, whose octave they use.
    settings_keys(&mut s, &[DOWN]);
    assert_eq!(s.item, Item::NoteBase);
    settings_keys(&mut s, &[RIGHT]);
    assert_eq!(s.settings().note_base, 72);
    settings_keys(&mut s, &[LEFT, UP, RIGHT]);
    assert_eq!(s.settings().mode, Mode::Note);
    // Chord modes show the chord base row in place of the note base row.
    assert!(shown(&s, Item::NoteBase) && !shown(&s, Item::ChordBase));
    settings_keys(&mut s, &[RIGHT, DOWN, DOWN, DOWN, RIGHT]);
    assert_eq!(s.settings().mode, Mode::Triad);
    assert_eq!(s.item, Item::ChordBase);
    // C major diatonic above C3: D3; Shift moves an octave.
    assert_eq!(s.settings().chord_base, 50);
    settings_keys(&mut s, &[BIG]);
    assert_eq!(s.settings().chord_base, 62);
    assert!(words(&mut s).is_empty());
}

#[test]
fn ctrl_g_brings_the_tritones_back_in_the_chord_modes() {
    let (ctx, mut s) = open();
    let ctrl_g = || tap(Key::G, Modifiers::CTRL).to_vec();
    // The single notes hold no tritone, so there the row and its key are out.
    assert!(!shown(&s, Item::AvoidTritones));
    run(&ctx, &mut s, ctrl_g(), true);
    assert!(!s.settings().tritones);
    s.settings_mut().mode = Mode::Seventh;
    assert!(shown(&s, Item::AvoidTritones));
    run(&ctx, &mut s, ctrl_g(), true);
    assert!(s.settings().tritones);
    // B has no pad without tritones: the base moves down to the root the `z` pad plays.
    s.settings_mut().chord_base = 59;
    run(&ctx, &mut s, ctrl_g(), true);
    assert!(!s.settings().tritones);
    assert_eq!(s.settings().chord_base, 57);
}

#[test]
fn a_new_tonic_moves_both_bases_within_their_octave() {
    let (_, mut s) = open();
    // Range, BPM, Quantize, Mode, Tonic.
    settings_keys(&mut s, &[DOWN, DOWN, DOWN, DOWN, RIGHT, RIGHT]);
    assert_eq!(s.item, Item::Tonic);
    assert_eq!(s.settings().key().tonic, 2);
    assert_eq!((s.settings().note_base, s.settings().chord_base), (62, 50));
}

#[test]
fn dim_rows_are_drawn_weak_and_the_loop_length_adds_a_row() {
    let (_, mut s) = open();
    for _ in 0..5 {
        s.item = Item::Mode;
        settings_keys(&mut s, &[RIGHT]);
    }
    assert_eq!(s.settings().mode, Mode::Letters);
    let ctx = egui::Context::default();
    let size = SIZE * 2.0;
    let output = draw(&ctx, &mut s, size, vec![], |ui, s| {
        settings_window::rows(ui, s);
    });
    let color = |text: &str| {
        output.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == text => {
                Some(t.galley.job.sections[0].format.color)
            }
            _ => None,
        })
    };
    let visuals = ctx.global_style().visuals.clone();
    assert_eq!(color("Tonic"), Some(visuals.weak_text_color()));
    assert_eq!(color("Note base"), Some(visuals.text_color()));
    assert!(color("配置をリセット").is_some());
    let free = measure(&mut s);
    settings_keys(&mut s, &[(Key::R, Modifiers::CTRL)]);
    let looped = measure(&mut s);
    assert!(looped.y > free.y, "{free:?} {looped:?}");
}

#[test]
fn the_reset_row_brings_back_the_default_layout_in_a_window_of_its_size() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        [ctrl(Key::Period), ctrl(Key::Comma)].concat(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    assert_ne!(window_size(&ctx), SIZE);
    s.item = Item::Quantize;
    settings_keys(&mut s, &[DOWN, DOWN, DOWN, DOWN, DOWN, DOWN, DOWN, DOWN]);
    assert_eq!(s.item, Item::ResetPlaces);
    settings_keys(&mut s, &[(Key::Enter, Modifiers::NONE)]);
    assert_eq!(s.dock.panes(), DEFAULT);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(window_size(&ctx), SIZE);
}

/// The face of the white key `pitch`, in a piano drawn from the central panel's margin.
fn white_key(pitch: u8) -> egui::Rect {
    let whites = (21..pitch).filter(|p| !matches!(p % 12, 1 | 3 | 6 | 8 | 10));
    let x = 8.0 + piano::EDGE + piano::WHITE.x * whites.count() as f32;
    egui::Rect::from_min_size(egui::pos2(x, 8.0 + piano::HEAD), piano::WHITE)
}

fn fill_of(output: &egui::FullOutput, rect: egui::Rect) -> Option<egui::Color32> {
    output.shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Rect(r) if r.rect == rect => Some(r.fill),
        _ => None,
    })
}

#[test]
fn a_piano_key_sounds_and_a_drag_moves_to_the_next() {
    let (_, mut s) = open();
    let ctx = egui::Context::default();
    let size = piano::SIZE;
    let show = |ui: &mut egui::Ui, s: &mut Session| piano::show(ui, s);
    let output = draw(&ctx, &mut s, size, vec![], show);
    let (c4, d4) = (white_key(60), white_key(62));
    // Pads play C4 from `z`; C#4 is no pad's.
    assert_eq!(
        fill_of(&output, c4.shrink(0.5)),
        Some(piano::PLAYABLE_WHITE)
    );
    let texts = texts(&output);
    assert!(texts.iter().any(|(t, r)| t == "z" && c4.contains_rect(*r)));
    assert!(texts.iter().any(|(t, r)| t == "C4" && c4.contains_rect(*r)));
    let at = c4.center_bottom() - egui::vec2(0.0, 10.0);
    draw(&ctx, &mut s, size, pointer(at, Some(true)), show);
    assert_eq!(words(&mut s), [word(60, 80)]);
    assert!(s.mouse[Pointer::Piano as usize].is_some());
    // The keys are painted before the press is read; the next frame shows it.
    let output = draw(&ctx, &mut s, size, vec![], show);
    assert_eq!(fill_of(&output, c4.shrink(0.5)), Some(window::RECORDING));
    let to = d4.center_bottom() - egui::vec2(0.0, 10.0);
    draw(&ctx, &mut s, size, pointer(to, None), show);
    assert_eq!(words(&mut s), [word(60, 0), word(62, 86)]);
    draw(&ctx, &mut s, size, pointer(to, Some(false)), show);
    assert_eq!(words(&mut s), [word(62, 0)]);
}

#[test]
fn a_kit_shows_its_rows_on_the_piano_and_its_two_modes_in_the_settings() {
    let (_, mut s) = open();
    let mut kit = crate::workspace::tests::kit();
    // Rows off the four drum lanes' notes, which the pads would play without the kit.
    kit.rows = Some(vec![Some(50), Some(45)]);
    s.add_kit(&mut Some((crate::workspace::tests::instrument(), kit)));
    let ctx = egui::Context::default();
    let show = |ui: &mut egui::Ui, s: &mut Session| piano::show(ui, s);
    let output = draw(&ctx, &mut s, piano::SIZE, vec![], show);
    let texts = texts(&output);
    // The rows from the bottom are 45 and 50; the kick's 36 is no pad's.
    for (pitch, label) in [(45, "z"), (50, "x")] {
        let at = white_key(pitch);
        assert_eq!(
            fill_of(&output, at.shrink(0.5)),
            Some(piano::PLAYABLE_WHITE)
        );
        assert!(
            texts
                .iter()
                .any(|(t, r)| t == label && at.contains_rect(*r))
        );
    }
    assert_eq!(
        fill_of(&output, white_key(36).shrink(0.5)),
        Some(egui::Color32::from_gray(235))
    );
    // Mode toggles between the kit's two, both shown.
    s.item = Item::Mode;
    settings_keys(&mut s, &[RIGHT]);
    assert_eq!(s.settings().mode, Mode::Chromatic);
    settings_keys(&mut s, &[RIGHT]);
    assert_eq!(s.settings().mode, Mode::Note);
    let output = draw(&ctx, &mut s, SIZE * 2.0, vec![], |ui, s| {
        settings_window::rows(ui, s);
    });
    let shown: Vec<_> = super::texts(&output).into_iter().map(|(t, _)| t).collect();
    for label in ["Note", "Chromatic"] {
        assert!(shown.iter().any(|t| t == label), "{label} in {shown:?}");
    }
}
