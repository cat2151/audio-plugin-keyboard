//! Menus of the keyboard window's top row: the container, velocity and modulation.
use super::{
    Session,
    setup::{self, Item},
    sounds,
};
use crate::recording::{Modulation, Velocity};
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
    let tip = format!("Container  ← / → / {}", Item::Sound.keys());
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
            .on_hover_text("New container  Ctrl+Shift+N")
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

/// The Full view's `Rnd`: a random patch for the selected container.
pub(super) fn random(ui: &mut egui::Ui, s: &mut Session) {
    if ui.button("Rnd").on_hover_text("Random patch  F2").clicked() {
        super::random(s);
    }
}

/// The last press's velocity and the CC1 sent now; a click lists the choices, the modulation's
/// only until a take is armed.
pub(super) fn expression(ui: &mut egui::Ui, s: &mut Session) {
    let velocity = super::phrase::replayed(s, s.clock.elapsed())
        .or_else(|| Some(s.recorder.velocity()).filter(|&v| v > 0));
    let shown = |v: Option<u8>| v.map_or("-".into(), |v| v.to_string());
    let t = *s.settings();
    // Right to left, so the modulation comes first; the Simple view has none.
    if s.full() {
        let cc1 = s.cc1(s.clock.elapsed());
        let text = egui::RichText::new(format!("mod {:>3}", shown(cc1))).monospace();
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
    let text = egui::RichText::new(format!("vel {:>3}", shown(velocity))).monospace();
    let tip = setup::tip(Item::Velocity);
    let label = |v: Velocity| v.label().to_owned();
    if let Some(v) = choose(ui, text, &Velocity::ALL, t.velocity, label, &tip) {
        s.settings_mut().velocity = v;
    }
}
