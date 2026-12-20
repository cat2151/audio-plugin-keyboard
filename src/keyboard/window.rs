//! What the keyboard pane draws: the controls, the lap bar, the pads and the error.
use super::{
    Session, choices,
    dock::{self, Host, Pane},
    macros, panel, play,
    setup::{self, Item},
    view::{self, View},
};
use crate::{
    pads,
    recording::{Mode, Pad, ROW_KEYS, Range, Settings, drums, pitches},
};
use eframe::egui;
use std::time::Duration;

pub const TITLE: &str = "Virtual MIDI keyboard";
/// The least side of a pad, and the Simple view's in a pane of the size `PANE`.
const PAD: f32 = 46.0;
/// Height of the lap bar.
const LAP: f32 = 10.0;
/// Height of the Simple view's `Rnd`, in pads.
const RND: f32 = 0.6;
/// Four rows of pads with their stagger, `Rnd` in the next 28 points, and the controls with one
/// row of Macros. Whole points, as a window's size is.
pub(super) const PANE: egui::Vec2 = egui::vec2(PAD * 15.5, PAD * 4.0 + 28.0 + 100.0);
pub(super) const RECORDING: egui::Color32 = egui::Color32::from_rgb(0xf9, 0x26, 0x72);
pub(super) const REC_IDLE: egui::Color32 = egui::Color32::from_rgb(0xa0, 0x18, 0x48);
pub(super) const BUTTON: f32 = 26.0;
pub(super) const TONIC: egui::Color32 = egui::Color32::from_rgb(0xe6, 0xdb, 0x74);
/// The ☰ row that shows the Full view while unchecked and the Simple one while checked.
pub(super) const FULL: &str = "Full 表示";
/// Horizontal stagger of the `z`, `a`, `q` and `1` rows, in pads.
const STAGGER: [f32; 4] = [1.25, 0.75, 0.5, 0.0];
/// A pad or `Rnd` while nothing holds it.
const FACE: egui::Color32 = egui::Color32::from_gray(210);

pub(super) fn pitch_class(pitch: u8) -> &'static str {
    [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ][usize::from(pitch % 12)]
}

/// Pitch class and octave, `C4` for 60.
pub(super) fn note_name(pitch: u8) -> String {
    format!("{}{}", pitch_class(pitch), i16::from(pitch) / 12 - 1)
}

/// Root position from the root, e.g. `Dm7`; `None` for an unnamed stack.
fn chord_name(notes: &[u8]) -> Option<String> {
    let root = *notes.first()?;
    let above: Vec<u8> = notes[1..].iter().map(|&p| p - root).collect();
    let quality = match above.as_slice() {
        [4, 7] => "",
        [3, 7] => "m",
        [3, 6] => "dim",
        [4, 8] => "aug",
        [4, 7, 11] => "M7",
        [4, 7, 10] => "7",
        [3, 7, 10] => "m7",
        [3, 6, 10] => "m7b5",
        [3, 7, 11] => "mM7",
        [3, 6, 9] => "dim7",
        _ => return None,
    };
    Some(format!("{}{quality}", pitch_class(root)))
}

/// Pad caption and whether its note or chord root is the tonic.
fn caption(t: &Settings, pad: Pad) -> (String, bool) {
    let notes = pitches(t, pad);
    if t.drums {
        let lane = notes
            .first()
            .and_then(|p| drums::NOTES.iter().position(|n| n == p));
        return (lane.map_or("", |i| drums::NAMES[i]).into(), false);
    }
    match (pad, t.mode.chord_notes()) {
        (Pad::Row { .. }, Some(tones)) => {
            // Same pad without inversions: root position, so the stack has a name.
            let mut root = *t;
            root.mode = if tones == 3 {
                Mode::Triad
            } else {
                Mode::Seventh
            };
            let stack = pitches(&root, pad);
            let tonic = stack.first().is_some_and(|p| p % 12 == t.key().tonic);
            (chord_name(&stack).unwrap_or_default(), tonic)
        }
        (Pad::Row { .. }, None) => notes.first().map_or((String::new(), false), |&p| {
            (note_name(p), p % 12 == t.key().tonic)
        }),
        (Pad::Letter(_) | Pad::Pitch(_), _) => (
            notes.first().map_or(String::new(), |&p| note_name(p)),
            false,
        ),
    }
}

/// The windows whose keys sound by mouse, each holding at most one pad.
#[derive(Clone, Copy)]
pub(super) enum Pointer {
    Pads,
    Piano,
}

/// The key under the pointer while a press that began on one of `keys` is held.
pub(super) fn pointed(ui: &egui::Ui, keys: &[(Pad, egui::Response)]) -> Option<Pad> {
    if !keys.iter().any(|(_, r)| r.is_pointer_button_down_on()) {
        return None;
    }
    let at = ui.input(|i| i.pointer.interact_pos())?;
    keys.iter()
        .find(|(_, r)| r.rect.contains(at))
        .map(|&(pad, _)| pad)
}

/// The side of a pad: the four rows with their stagger, and the Simple view's `Rnd`, grown,
/// keeping their shape, to fill `free` with the lap bar and a line for the error left below;
/// never less than `PAD`.
fn side(ui: &egui::Ui, s: &Session, free: egui::Vec2) -> f32 {
    let high = if s.full() { 4.0 } else { 4.0 + RND };
    let rows = (0..4)
        .map(|r| STAGGER[r] + f32::from(ROW_KEYS[r]))
        .fold(0.0, f32::max);
    let below = LAP + ui.spacing().item_spacing.y + ui.text_style_height(&egui::TextStyle::Body);
    let grown = (free.x / (PAD * rows)).min((free.y - below) / (PAD * high));
    (PAD * grown.max(1.0)).floor()
}

fn pad(ui: &mut egui::Ui, s: &Session, side: f32, pad: Pad, label: &str) -> egui::Response {
    let kit = super::kit::caption(s, pad);
    let (caption, tonic) = match &kit {
        Some(name) => (name.clone(), false),
        None => caption(s.settings(), pad),
    };
    let k = side / PAD;
    // A fixed id, so a held press survives the controls above the pads changing.
    let rect = ui
        .allocate_exact_size(egui::vec2(side, side), egui::Sense::hover())
        .0;
    let id = egui::Id::unique(("virtual-midi-keyboard-pad", pad));
    let response = ui.interact(rect, id, egui::Sense::drag());
    let fill = if s.recorder.held(pad) {
        RECORDING
    } else if tonic {
        TONIC
    } else {
        FACE
    };
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect.shrink(1.0), 3.0, fill);
    p.text(
        rect.left_top() + egui::vec2(5.0, 3.0) * k,
        egui::Align2::LEFT_TOP,
        label,
        egui::FontId::monospace(15.0 * k),
        egui::Color32::BLACK,
    );
    p.text(
        rect.center_bottom() - egui::vec2(0.0, 9.0) * k,
        egui::Align2::CENTER_CENTER,
        caption,
        egui::FontId::proportional(11.0 * k),
        egui::Color32::BLACK,
    );
    match kit {
        Some(name) => response.on_hover_text(format!("{name}  ·  Kit range  ↑ / ↓")),
        None => response,
    }
}

/// The Simple view's `Rnd`, where the Space bar is: under the `c` to `n` pads of the `z` row.
/// Lit as a held pad while Space or the mouse holds it.
fn space_bar(ui: &mut egui::Ui, s: &mut Session, host: Host, side: f32) {
    let response = ui
        .horizontal(|ui| {
            ui.add_space(side * (STAGGER[0] + 2.0));
            let size = egui::vec2(side * 4.0, side * RND);
            ui.allocate_exact_size(size, egui::Sense::click()).1
        })
        .inner
        .on_hover_text("Random patch  Space / F2");
    let held = response.is_pointer_button_down_on() || play::space_held(ui.ctx(), s, host);
    let p = ui.painter();
    let fill = if held { RECORDING } else { FACE };
    p.rect_filled(response.rect.shrink(1.0), 3.0, fill);
    p.text(
        response.rect.center(),
        egui::Align2::CENTER_CENTER,
        "Rnd",
        egui::FontId::proportional(13.0 * side / PAD),
        egui::Color32::BLACK,
    );
    if response.clicked() {
        super::random(s);
    }
}

/// Position within the lap, and a short light on each beat (count-in included).
fn lap(ui: &mut egui::Ui, s: &Session, side: f32) {
    let r = &s.recorder;
    let Range::Loop { measures } = r.settings().range else {
        return;
    };
    let width = (side * 14.0).min(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, LAP), egui::Sense::hover());
    let Some(origin) = r.origin() else {
        ui.painter()
            .rect_filled(rect, 2.0, egui::Color32::from_gray(60));
        return;
    };
    let beat = Duration::from_micros(u64::from(r.settings().tempo));
    let now = s.clock.elapsed();
    let from_count_in = (now + beat * 4).saturating_sub(origin);
    let on_beat = from_count_in.as_nanos() % beat.as_nanos() < 80_000_000;
    let lap = beat.as_nanos() * 4 * u128::from(measures);
    let position = now
        .checked_sub(origin)
        .map_or(0.0, |d| (d.as_nanos() % lap) as f32 / lap as f32);
    let p = ui.painter();
    p.rect_filled(
        rect,
        2.0,
        if on_beat {
            egui::Color32::from_gray(140)
        } else {
            egui::Color32::from_gray(60)
        },
    );
    p.rect_filled(
        egui::Rect::from_min_size(rect.min, egui::vec2(width * position, rect.height())),
        2.0,
        RECORDING,
    );
}

/// Rec lights while recording; Stop is dim until then. Returns the button clicked, `true`
/// for Rec.
fn transport(ui: &mut egui::Ui, s: &Session) -> Option<bool> {
    let armed = s.armed();
    let mut clicked = None;
    for rec in [true, false] {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(BUTTON, BUTTON), egui::Sense::click());
        let enabled = rec != armed;
        let tip = if rec {
            "Rec  Space"
        } else {
            "Stop  Esc / Shift+Space"
        };
        let response = response.on_hover_text(tip).on_disabled_hover_text(tip);
        if enabled && response.clicked() {
            clicked = Some(rec);
        }
        if enabled {
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        let p = ui.painter();
        let face = rect.shrink(1.0);
        let center = rect.center();
        if rec {
            p.rect_filled(face, 3.0, egui::Color32::from_gray(210));
            if armed {
                p.circle_filled(center, BUTTON * 0.42, RECORDING.gamma_multiply(0.4));
            }
            let fill = if armed { RECORDING } else { REC_IDLE };
            p.circle_filled(center, BUTTON * 0.3, fill);
        } else {
            let (back, fill) = if armed {
                (egui::Color32::from_gray(210), egui::Color32::BLACK)
            } else {
                (egui::Color32::from_gray(75), egui::Color32::from_gray(105))
            };
            p.rect_filled(face, 3.0, back);
            let square = egui::Rect::from_center_size(center, egui::Vec2::splat(BUTTON * 0.46));
            p.rect_filled(square, 1.0, fill);
        }
    }
    clicked
}

/// The other panes, with the keys that also toggle them.
fn menu(ui: &mut egui::Ui, s: &mut Session) {
    ui.menu_button("☰", |ui| {
        // Wide enough for the keys; the popup shifts left inside the window.
        ui.set_min_width(150.0);
        for (label, key, pane, focus) in [
            ("設定", "Ctrl+,", Pane::Settings, false),
            ("Piano", "Ctrl+.", Pane::Piano, false),
            ("History", "Ctrl+J", Pane::History, true),
        ] {
            // egui paints shortcuts in the weak color, unreadable on the hovered row.
            let key = egui::RichText::new(key).color(ui.visuals().text_color());
            let open = s.dock.has(pane);
            let button = egui::Button::new(label).shortcut_text(key).selected(open);
            if ui.add(button).clicked() {
                dock::toggle(s, pane, focus);
                ui.close();
            }
        }
        ui.separator();
        let full = s.full();
        if ui.add(egui::Button::new(FULL).selected(full)).clicked() {
            let view = if full { View::Simple } else { View::Full };
            view::set(s, view);
            ui.close();
        }
    });
}

/// The mode the pads play, with the key that steps it.
fn mode(ui: &mut egui::Ui, s: &Session) {
    ui.label(format!("{}  Tab", s.settings().mode.label()))
        .on_hover_text(setup::tip(Item::Mode));
}

fn playing(ui: &mut egui::Ui, s: &mut Session, host: Host) {
    ui.horizontal(|ui| {
        if s.full() {
            let at = s.clock.elapsed();
            match transport(ui, s) {
                Some(true) => play::arm(s, at),
                Some(false) => play::end(s, at),
                None => {}
            }
            panel::switch(ui, s);
            panel::to_song(ui, s);
            choices::container(ui, s);
        }
        mode(ui, s);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            menu(ui, s);
            choices::expression(ui, s);
        });
    });
    panel::sound(ui, s);
    macros::show(ui, s);
    let side = side(ui, s, ui.available_size());
    lap(ui, s, side);
    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    let mut keys = vec![];
    match s.settings().mode {
        Mode::Letters => {
            ui.horizontal(|ui| {
                for (i, label) in pads::LETTER_LABELS.iter().enumerate() {
                    let at = Pad::Letter(i as u8);
                    keys.push((at, pad(ui, s, side, at, label)));
                }
            });
        }
        _ => {
            for row in (0..4u8).rev() {
                ui.horizontal(|ui| {
                    ui.add_space(side * STAGGER[usize::from(row)]);
                    for column in 0..ROW_KEYS[usize::from(row)] {
                        let label = pads::ROW_LABELS[usize::from(row)][usize::from(column)];
                        let at = Pad::Row { row, column };
                        keys.push((at, pad(ui, s, side, at, label)));
                    }
                });
            }
        }
    }
    s.pads = keys.iter().map(|(p, r)| (*p, r.rect)).collect();
    let target = pointed(ui, &keys);
    play::point(s, Pointer::Pads, target);
    if !s.full() {
        space_bar(ui, s, host, side);
    }
}

/// The frame lights while recording.
pub(super) fn frame(style: &egui::Style, s: &Session) -> egui::Frame {
    let color = if s.recorder.started() {
        RECORDING
    } else {
        egui::Color32::from_gray(90)
    };
    egui::Frame::central_panel(style).stroke(egui::Stroke::new(2.0_f32, color))
}

/// The pane's contents, inside its `frame`.
pub(super) fn pane(ui: &mut egui::Ui, s: &mut Session, host: Host) {
    playing(ui, s, host);
    let layout = s.layout_file.as_ref().map(|f| &f.error);
    for error in s.error.iter().chain(layout.filter(|e| !e.is_empty())) {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
}
