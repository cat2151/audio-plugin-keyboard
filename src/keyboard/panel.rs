//! The phrase loop switch, `to song`, and the row of the LED that names what the pads sound.
use super::{
    Browse, Session, Sound,
    phrase::{self, Looper},
    window::BUTTON,
};
use eframe::egui;

const LED_ON: egui::Color32 = egui::Color32::from_rgb(0xff, 0x40, 0x20);
const LED_BACK: egui::Color32 = egui::Color32::from_rgb(0x1a, 0x06, 0x04);
const WAITING: egui::Color32 = egui::Color32::from_rgb(0xe6, 0xdb, 0x74);
const LOOPING: egui::Color32 = egui::Color32::from_rgb(0xa6, 0xe2, 0x2e);
pub(super) const LED_SIZE: egui::Vec2 = egui::vec2(320.0, 26.0);
const BROWSE: egui::Vec2 = egui::vec2(64.0, 26.0);
const TO_SONG: &str = "鳴っているLoopを履歴に保存してピン留め  Ctrl+Enter";

/// The arrow head on the ring at `angle` clockwise from the right, pointing clockwise.
fn arrow(center: egui::Pos2, radius: f32, angle: f32) -> Vec<egui::Pos2> {
    let out = egui::vec2(angle.cos(), angle.sin());
    let along = egui::vec2(-out.y, out.x);
    let tip = center + out * radius;
    vec![
        tip - out * 5.0 - along,
        tip + out * 5.0 - along,
        tip + along * 5.0,
    ]
}

/// A ring with an arrow head, lit while the mode is on; the head goes round once while the
/// measure is captured.
pub(super) fn switch(ui: &mut egui::Ui, s: &mut Session) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(BUTTON, BUTTON), egui::Sense::click());
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Phrase loop  Ctrl+E");
    let (back, fill) = match s.sound().looper {
        Looper::Off => (egui::Color32::from_gray(75), egui::Color32::from_gray(150)),
        Looper::Waiting | Looper::Capturing { .. } => (egui::Color32::from_gray(210), WAITING),
        Looper::Looping { .. } => (egui::Color32::from_gray(210), LOOPING),
    };
    let p = ui.painter();
    p.rect_filled(rect.shrink(1.0), 3.0, back);
    let center = rect.center();
    let radius = BUTTON * 0.28;
    if !matches!(s.sound().looper, Looper::Off) {
        p.circle_filled(center, radius + 2.5, egui::Color32::from_gray(40));
    }
    p.circle_stroke(center, radius, egui::Stroke::new(3.0_f32, fill));
    let angle = phrase::progress(s).unwrap_or(0.0) * std::f32::consts::TAU;
    p.add(egui::Shape::convex_polygon(
        arrow(center, radius, angle),
        fill,
        egui::Stroke::NONE,
    ));
    if response.clicked() {
        phrase::toggle(s);
    }
}

/// Keeps the repeating Loops; dim until a Loop repeats.
pub(super) fn to_song(ui: &mut egui::Ui, s: &mut Session) {
    let response = ui
        .add_enabled(phrase::any_looping(s), egui::Button::new("to song"))
        .on_hover_text(TO_SONG)
        .on_disabled_hover_text(TO_SONG);
    if response.clicked() {
        phrase::keep(s);
    }
}

/// The row under the top one: the LED with its buttons, and the Full view's `Rnd`.
pub(super) fn sound(ui: &mut egui::Ui, s: &mut Session) {
    ui.horizontal(|ui| {
        controls(ui, s);
        if s.full() {
            super::choices::random(ui, s);
        }
    });
}

/// What the selected container sounds: `plugin / patch`, the plugin alone when its patch has no
/// name, and `Drums` for the drum rows, whose patches are each row's own.
pub(super) fn name(sound: &Sound) -> String {
    if sound.drums {
        return "Drums".into();
    }
    match &sound.patch.instrument {
        None => sound.patch.label().into(),
        Some(slot) => match &slot.preset_name {
            Some(preset) => format!("{} / {}", slot.plugin.name, patch_name(preset)),
            None => slot.plugin.name.clone(),
        },
    }
}

/// The patch's own name in a catalog display such as `Patches/FX/Wide Winds.fxp:o` or
/// `Carts/rom1a.syx/10 E.PIANO 1`: the last component without the file's extension, or without
/// the program number in a cartridge. A name that is no path stays as it is.
pub(super) fn patch_name(preset: &str) -> &str {
    let path = cmrt_core::split_display(preset).0;
    let mut components = path.rsplit(['/', '\\']);
    let last = components.next().unwrap_or(path);
    let in_cartridge = components
        .next()
        .is_some_and(|c| c.to_ascii_lowercase().ends_with(".syx"));
    if in_cartridge {
        return last
            .split_once(' ')
            .filter(|(n, _)| n.bytes().all(|b| b.is_ascii_digit()))
            .map_or(last, |(_, name)| name);
    }
    last.rsplit_once('.')
        .filter(|(stem, ext)| {
            !stem.is_empty()
                && ext.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && ext.bytes().any(|b| b.is_ascii_alphabetic())
        })
        .map_or(last, |(stem, _)| stem)
}

/// The patch on the LED, `browse` and `Effects`.
pub(super) fn controls(ui: &mut egui::Ui, s: &mut Session) {
    led(ui, &name(s.sound()));
    for (label, key, browse) in [
        ("browse", "Ctrl+T", Browse::Patch),
        ("Effects", "Ctrl+X", Browse::Effect),
    ] {
        if ui
            .add_sized(BROWSE, egui::Button::new(label))
            .on_hover_text(key)
            .clicked()
        {
            super::browse(s, browse);
        }
    }
}

/// A name too long for the LED is whole in its tooltip.
fn led(ui: &mut egui::Ui, text: &str) {
    let (rect, response) = ui.allocate_exact_size(LED_SIZE, egui::Sense::hover());
    paint_led(ui.painter(), rect, text);
    response.on_hover_text(text);
}

/// `text` lit on an LED filling `rect`.
pub(super) fn paint_led(p: &egui::Painter, rect: egui::Rect, text: &str) {
    p.rect_filled(rect, 3.0, LED_BACK);
    p.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0_f32, egui::Color32::from_gray(20)),
        egui::StrokeKind::Inside,
    );
    let font = egui::FontId::monospace(16.0);
    let inner = rect.shrink2(egui::vec2(8.0, 2.0));
    let clip = p.with_clip_rect(inner);
    // A dim wider copy under the text glows like a lit segment.
    for offset in [-0.8, 0.8] {
        clip.text(
            inner.left_center() + egui::vec2(offset, 0.0),
            egui::Align2::LEFT_CENTER,
            text,
            font.clone(),
            LED_ON.gamma_multiply(0.35),
        );
    }
    clip.text(
        inner.left_center(),
        egui::Align2::LEFT_CENTER,
        text,
        font,
        LED_ON,
    );
}
