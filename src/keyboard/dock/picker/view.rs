use super::{
    Action, Browse, CANCEL_NAME, EDIT_NAME, FIRST_ENTRY, INITIAL, INITIAL_ROW, Input, NAME_HINT,
    NameEdit, ORIGINAL, ORIGINAL_ROW, PIN, SAVE_NAME, UNPIN,
};
use crate::i18n::t;
use crate::keyboard::dock::layout_history::Entry;
use eframe::egui;

impl Browse {
    /// The rows and the keys that move through them; `native` when the list is a window of
    /// its own, which can be closed.
    pub(super) fn list(&mut self, ui: &mut egui::Ui, native: bool) -> Action {
        if native && ui.input(|i| i.viewport().close_requested()) {
            return Action::Close;
        }
        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
        if let Some(edit) = &mut self.name_edit {
            let action = edit.show(ui);
            let mut selected = self.selected;
            ui.add_enabled_ui(false, |ui| self.rows(ui, &mut selected));
            return action;
        }
        if self.presets.is_none() && self.name_button(ui) {
            return Action::EditName;
        }
        let last = match &self.presets {
            Some(presets) => ORIGINAL_ROW + presets.len(),
            None => INITIAL_ROW + self.entries.len(),
        };
        let mut input = ui.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            let mut selected = self.selected;
            if i.consume_key(none, egui::Key::ArrowUp) {
                selected = selected.saturating_sub(1);
            }
            if i.consume_key(none, egui::Key::ArrowDown) {
                selected = (selected + 1).min(last);
            }
            Input {
                selected,
                confirm: i.consume_key(none, egui::Key::Enter),
                cancel: i.consume_key(none, egui::Key::Escape),
            }
        });
        match self.rows(ui, &mut input.selected) {
            Some(index) if !input.cancel => Action::TogglePin(index),
            _ => Action::Browse(input),
        }
    }

    /// The button that names the selected layout, and its key F2.
    fn name_button(&self, ui: &mut egui::Ui) -> bool {
        let can = self.can_name();
        let button = ui
            .add_enabled(can, egui::Button::new(t(EDIT_NAME)))
            .on_hover_ui(|ui| crate::command_palette::shortcut_hint(ui, t(EDIT_NAME), "F2"));
        let f2 = || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2));
        can && (button.clicked() || f2())
    }

    /// The rows; the entry whose pin was clicked.
    fn rows(&self, ui: &mut egui::Ui, selected_row: &mut usize) -> Option<usize> {
        egui::ScrollArea::vertical()
            .show(ui, |ui| {
                if let Some(presets) = &self.presets {
                    self.row(ui, selected_row, ORIGINAL_ROW, t(ORIGINAL));
                    for (index, preset) in presets.iter().enumerate() {
                        self.row(ui, selected_row, ORIGINAL_ROW + 1 + index, &preset.name);
                    }
                    return None;
                }
                let original = match self.original_name() {
                    Some(name) => format!("{name}  ·  {}", t(ORIGINAL)),
                    None => t(ORIGINAL).into(),
                };
                self.row(ui, selected_row, ORIGINAL_ROW, &original);
                self.row(ui, selected_row, INITIAL_ROW, t(INITIAL));
                let mut pin = None;
                for (index, entry) in self.entries.iter().enumerate() {
                    let label = entry.name().unwrap_or(&entry.timestamp);
                    let clicked = ui
                        .push_id(&entry.timestamp, |ui| {
                            ui.horizontal(|ui| {
                                let clicked = pin_button(ui, entry);
                                self.row(ui, selected_row, index + FIRST_ENTRY, label);
                                clicked
                            })
                            .inner
                        })
                        .inner;
                    if clicked {
                        pin = Some(index);
                    }
                }
                pin
            })
            .inner
    }

    fn row(&self, ui: &mut egui::Ui, selected_row: &mut usize, index: usize, label: &str) {
        let selected = *selected_row == index;
        let response = ui.selectable_label(selected, label);
        if selected && self.selected != index {
            response.scroll_to_me(None);
        }
        if response.clicked() {
            *selected_row = index;
        }
    }
}

/// A pin drawn as an outline, filled in look while pinned; true when clicked.
fn pin_button(ui: &mut egui::Ui, entry: &Entry) -> bool {
    let pinned = entry.pinned();
    let label = if pinned { t(UNPIN) } else { t(PIN) };
    let button = egui::Button::selectable(pinned, "").min_size(egui::vec2(24.0, 18.0));
    let response = ui.add_enabled(entry.snapshot.is_ok(), button);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, response.enabled(), pinned, label)
    });
    let center = response.rect.center();
    let stroke = ui.style().interact_selectable(&response, pinned).fg_stroke;
    let outline = [
        (-4.0, -5.0),
        (4.0, -5.0),
        (3.0, -3.0),
        (3.0, -1.0),
        (5.0, 1.0),
        (-5.0, 1.0),
        (-3.0, -1.0),
        (-3.0, -3.0),
    ];
    ui.painter().add(egui::Shape::closed_line(
        (outline.into_iter())
            .map(|(x, y)| center + egui::vec2(x, y))
            .collect(),
        stroke,
    ));
    ui.painter().line_segment(
        [center + egui::vec2(0.0, 1.0), center + egui::vec2(0.0, 5.0)],
        stroke,
    );
    response.on_hover_text(label).clicked()
}

impl NameEdit {
    fn show(&mut self, ui: &mut egui::Ui) -> Action {
        if let Some(timestamp) = &self.timestamp {
            ui.small(timestamp);
        }
        let field = ui.add(egui::TextEdit::singleline(&mut self.draft).hint_text(t(NAME_HINT)));
        if std::mem::take(&mut self.focus) {
            field.request_focus();
        }
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let escaped = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        ui.horizontal(|ui| {
            let save = ui.button(t(SAVE_NAME)).clicked();
            let cancel = ui.button(t(CANCEL_NAME)).clicked();
            if escaped || cancel {
                Action::CancelName
            } else if entered || save {
                Action::SaveName
            } else {
                Action::None
            }
        })
        .inner
    }
}
