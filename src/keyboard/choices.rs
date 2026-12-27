//! Menus of the keyboard window's top row: the container, velocity and modulation.
use super::{
    Session,
    setup::{self, Item},
    sounds,
};
use crate::{
    catalog::Choice,
    i18n::{render, t},
    recording::{Modulation, Velocity},
};
use eframe::egui;

/// A click on `text` lists `all` with `current` marked; returns another one clicked.
fn choose<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    text: egui::RichText,
    all: &[T],
    current: T,
    label: impl Fn(T) -> String,
    tip: &str,
) -> Option<T> {
    let mut chosen = None;
    ui.menu_button(text, |ui| {
        for &v in all {
            if ui.selectable_label(v == current, label(v)).clicked() {
                chosen = Some(v);
                ui.close();
            }
        }
    })
    .response
    .on_hover_text(tip);
    chosen.filter(|&v| v != current)
}

/// The playing container; until a take is armed, a click lists the others and a new one.
pub(super) fn container(ui: &mut egui::Ui, s: &mut Session) {
    let name = &s.sound().name;
    if s.armed() {
        ui.label(name);
        return;
    }
    let tip = format!(
        "{}  ← / → / {}",
        t("keyboard_container"),
        Item::Sound.keys()
    );
    // `Some(None)` asks for a new container.
    let mut clicked = None;
    ui.menu_button(name.as_str(), |ui| {
        for (i, sound) in s.sounds.iter().enumerate() {
            if ui.selectable_label(i == s.selected, &sound.name).clicked() {
                clicked = (i != s.selected).then_some(Some(i));
                ui.close();
            }
        }
        if ui
            .selectable_label(false, "+")
            .on_hover_text(format!("{}  Ctrl+Shift+N", t("keyboard_new_container")))
            .clicked()
        {
            clicked = Some(None);
            ui.close();
        }
    })
    .response
    .on_hover_text(tip);
    match clicked {
        Some(Some(i)) => sounds::select(s, i),
        Some(None) => sounds::ask(s),
        None => {}
    }
}

/// `Rnd` with the patches it chooses from.
pub(super) fn random_label(s: &Session) -> String {
    let choice = s.random_choice().label().into();
    render("keyboard_random", &[("choice", choice)])
}

/// The random patch's tooltip: its name, `keys` and the patches it chooses from.
pub(super) fn random_tip(ui: &mut egui::Ui, s: &Session, keys: &str) {
    let patches = t(match s.random_choice() {
        Choice::All => "keyboard_random_all_note",
        Choice::Chord => "keyboard_random_chord_note",
    });
    super::panel::noted_hint(ui, t("keyboard_random_tip"), keys, patches);
}

/// The Full view's `Rnd`: a random patch for the selected container.
pub(super) fn random(ui: &mut egui::Ui, s: &mut Session) {
    let button = ui.button(random_label(s));
    if button.on_hover_ui(|ui| random_tip(ui, s, "F2")).clicked() {
        super::random(s);
    }
}

/// The CC1 sent now and the velocity bar; a click lists the choices, the modulation's only
/// until a take is armed.
pub(super) fn expression(ui: &mut egui::Ui, s: &mut Session) {
    let shown = |v: Option<u8>| v.map_or("-".into(), |v| v.to_string());
    let t = *s.settings();
    // Right to left, so the modulation comes first; the Simple view has none.
    if s.full() {
        let cc1 = s.cc1(s.clock.elapsed());
        let value = format!("{:>3}", shown(cc1));
        let text = egui::RichText::new(render("keyboard_mod", &[("value", value)])).monospace();
        let tip = setup::tip(Item::Modulation);
        if !setup::enabled(s, Item::Modulation) {
            ui.label(text).on_hover_text(tip);
        } else if let Some(m) = choose(
            ui,
            text,
            &Modulation::ALL,
            t.modulation,
            Modulation::label,
            &tip,
        ) {
            setup::modulate(s, m);
        }
    }
    velocity(ui, s);
}

/// The velocity bar's size; its left edge is velocity 1 and its right edge 127.
const VELOCITY_BAR: egui::Vec2 = egui::vec2(120.0, 18.0);
/// The width of the line that marks the last velocity played.
const PLAYED_LINE: f32 = 2.0;

/// The x of velocity `v` on the bar `rect`.
fn velocity_x(rect: egui::Rect, v: u8) -> f32 {
    rect.min.x + rect.width() * f32::from(v.clamp(1, 127) - 1) / 126.0
}

/// The velocity under `x` on the bar `rect`; past either end, that end's.
fn velocity_at(rect: egui::Rect, x: f32) -> u8 {
    (1.0 + (x - rect.min.x) / rect.width() * 126.0)
        .round()
        .clamp(1.0, 127.0) as u8
}

/// The chosen velocity as a bar: a drag sets the velocity under the pointer, a click lists the
/// choices. A line marks the velocity last played, the repeating Loop's while one plays.
fn velocity(ui: &mut egui::Ui, s: &mut Session) {
    let (rect, response) = ui.allocate_exact_size(VELOCITY_BAR, egui::Sense::click_and_drag());
    let response = response
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
        .on_hover_text(setup::tip(Item::Velocity));
    if response.dragged()
        && let Some(at) = response.interact_pointer_pos()
    {
        s.settings_mut().velocity = Velocity::Fixed(velocity_at(rect, at.x));
    }
    let current = s.settings().velocity;
    let mut chosen = None;
    egui::Popup::menu(&response).show(|ui| {
        for v in Velocity::ALL {
            if ui.selectable_label(v == current, v.label()).clicked() {
                chosen = Some(v);
                ui.close();
            }
        }
    });
    if let Some(v) = chosen {
        s.settings_mut().velocity = v;
    }
    let velocity = s.settings().velocity;
    let played = super::phrase::replayed(s, s.clock.elapsed())
        .or_else(|| Some(s.recorder.velocity()).filter(|&v| v > 0));
    let p = ui.painter();
    let visuals = ui.visuals();
    p.rect_filled(rect, 2.0, visuals.extreme_bg_color);
    let (low, high) = velocity.span();
    let mut fill = rect;
    fill.min.x = match velocity {
        Velocity::Fixed(_) => rect.min.x,
        _ => velocity_x(rect, low),
    };
    fill.max.x = velocity_x(rect, high);
    p.rect_filled(fill, 2.0, visuals.selection.bg_fill);
    if let Some(v) = played {
        let stroke = egui::Stroke::new(PLAYED_LINE, visuals.text_color());
        p.vline(velocity_x(rect, v), rect.y_range(), stroke);
    }
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        render("keyboard_vel", &[("value", velocity.label())]),
        egui::FontId::monospace(12.0),
        visuals.text_color(),
    );
}
