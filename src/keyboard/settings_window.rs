//! The settings pane: one row per item, chosen with ↑↓ and changed with ←→.
use super::{
    Session,
    dock::{self, Pane},
    play::{matches, window_key},
    setup::{self, Group},
};
use eframe::egui::{self, Key, Modifiers};

/// The central panel's margin around the rows.
const MARGIN: f32 = 8.0;

/// Keys of the focused settings pane: rows and values by arrows, plus every window key.
pub(super) fn keys(s: &mut Session, events: &[egui::Event]) {
    for event in events {
        let &egui::Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } = event
        else {
            continue;
        };
        let shift = matches(modifiers, Modifiers::SHIFT);
        let plain = matches(modifiers, Modifiers::NONE);
        match key {
            Key::Escape if plain && !repeat => dock::close(s, Pane::Settings),
            Key::ArrowUp | Key::ArrowDown if plain => {
                s.item = setup::step_item(s, key == Key::ArrowDown)
            }
            Key::ArrowLeft | Key::ArrowRight if plain || shift => {
                let step = if key == Key::ArrowLeft { -1 } else { 1 };
                setup::change(s, s.item, step, shift);
            }
            Key::Enter if plain && !repeat && s.item.group() == Group::Window => {
                setup::change(s, s.item, 1, false);
            }
            _ if !repeat => {
                // Sets `handled` itself.
                window_key(s, key, modifiers);
                continue;
            }
            _ => continue,
        }
        s.handled = true;
    }
}

/// The tint behind each group of rows.
fn group_color(group: Group) -> egui::Color32 {
    match group {
        Group::Take => egui::Color32::from_rgb(0xf9, 0x26, 0x72),
        Group::Pitch => egui::Color32::from_rgb(0xa6, 0xe2, 0x2e),
        Group::Window => egui::Color32::from_gray(160),
    }
}

/// The shown rows, each group on its own tint; returns the size they take.
pub(super) fn rows(ui: &mut egui::Ui, s: &mut Session) -> egui::Vec2 {
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    let visuals = ui.visuals().clone();
    let rows: Vec<_> = setup::ITEMS
        .into_iter()
        .filter(|&i| setup::shown(s, i))
        .collect();
    // Painted under the rows once the group extents are known.
    let backs: Vec<_> = rows
        .iter()
        .map(|_| ui.painter().add(egui::Shape::Noop))
        .collect();
    let mut spans: Vec<(Group, egui::Rect)> = vec![];
    // Another row was chosen: it comes into view.
    let seen = egui::Id::unique("settings-row-seen");
    let moved = ui.data(|d| d.get_temp(seen)) != Some(s.item);
    ui.data_mut(|d| d.insert_temp(seen, s.item));
    let grid = egui::Grid::new("recording-setup").show(ui, |ui| {
        for (n, &item) in rows.iter().enumerate() {
            if n > 0 && rows[n - 1].group() != item.group() {
                ui.allocate_space(egui::vec2(0.0, 6.0));
                ui.end_row();
            }
            let enabled = setup::enabled(s, item);
            let color = if enabled {
                visuals.text_color()
            } else {
                visuals.weak_text_color()
            };
            let label = egui::RichText::new(item.label()).color(color);
            let name = ui.selectable_label(item == s.item, label);
            if moved && item == s.item {
                name.scroll_to_me(None);
            }
            if name.clicked() && enabled {
                s.item = item;
                if item.group() == Group::Window {
                    setup::change(s, item, 1, false);
                }
            }
            let value = match setup::choices(s, item) {
                Some((values, chosen)) => {
                    ui.horizontal(|ui| {
                        for (i, v) in values.into_iter().enumerate() {
                            let color = match (i == chosen, enabled) {
                                (true, true) => visuals.strong_text_color(),
                                (true, false) | (false, true) => visuals.weak_text_color(),
                                (false, false) => visuals.weak_text_color().gamma_multiply(0.5),
                            };
                            ui.colored_label(color, v);
                        }
                    })
                    .response
                }
                None => ui.colored_label(color, setup::value(s, item)),
            };
            let keys = ui.label(
                egui::RichText::new(item.keys())
                    .monospace()
                    .color(visuals.weak_text_color()),
            );
            let row = name.rect.union(value.rect).union(keys.rect);
            match spans.last_mut() {
                Some((group, rect)) if *group == item.group() => *rect = rect.union(row),
                _ => spans.push((item.group(), row)),
            }
            ui.end_row();
        }
    });
    let width = grid.response.rect.x_range();
    for ((group, rect), back) in spans.into_iter().zip(backs) {
        let rect = egui::Rect::from_x_y_ranges(width, rect.y_range()).expand2(egui::vec2(4.0, 2.0));
        let color = group_color(group);
        let bar = egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height()));
        ui.painter().set(
            back,
            egui::Shape::Vec(vec![
                egui::Shape::rect_filled(rect, 3.0, color.gamma_multiply(0.12)),
                egui::Shape::rect_filled(bar, 1.0, color),
            ]),
        );
    }
    // The panel itself fills the window, so only the rows tell what they need.
    (grid.response.rect.max.to_vec2() + egui::Vec2::splat(MARGIN)).ceil()
}
