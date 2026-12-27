//! Ctrl+Shift+F6: picks the group to fold or unfold by the name of its pane.
use crate::i18n::{render, t};
use eframe::egui;
use egui_tiles::TileId;

#[derive(Default)]
pub(super) struct Finder {
    query: String,
    selected: usize,
}

pub(super) enum Action {
    Wait,
    Close,
    Toggle(TileId),
}

impl Finder {
    /// `entries` are each group with the name of its pane; the query keeps those whose name
    /// holds it, case aside.
    pub(super) fn show(&mut self, ctx: &egui::Context, entries: &[(TileId, String)]) -> Action {
        let response = egui::Modal::new(egui::Id::unique("pane-fold-finder")).show(ctx, |ui| {
            let (up, down, confirm) = ui.input_mut(|i| {
                if i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))) {
                    return (false, false, false);
                }
                let none = egui::Modifiers::NONE;
                (
                    i.consume_key(none, egui::Key::ArrowUp),
                    i.consume_key(none, egui::Key::ArrowDown),
                    i.consume_key(none, egui::Key::Enter),
                )
            });
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text(t("dock_find_hint"))
                    .desired_width(300.0),
            );
            field.request_focus();
            if field.changed() {
                self.selected = 0;
            }
            let query = self.query.trim().to_lowercase();
            let rows: Vec<_> = (entries.iter())
                .filter(|(_, name)| name.to_lowercase().contains(&query))
                .collect();
            self.selected = self.selected.saturating_sub(usize::from(up));
            self.selected = (self.selected + usize::from(down)).min(rows.len().saturating_sub(1));
            for (index, (tile, name)) in rows.into_iter().enumerate() {
                let selected = index == self.selected;
                let row = ui
                    .selectable_label(selected, render("dock_find_row", &[("name", name.clone())]));
                if row.clicked() || (selected && confirm) {
                    return Some(*tile);
                }
            }
            None
        });
        if let Some(tile) = response.inner {
            Action::Toggle(tile)
        } else if response.should_close() {
            Action::Close
        } else {
            Action::Wait
        }
    }
}
