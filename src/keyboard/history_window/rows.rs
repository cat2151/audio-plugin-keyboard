//! The history list: a heading per section, then one row per entry with its number, length,
//! notes and container; a click auditions the row and its button makes it the Loop.
use super::{
    Session,
    playback::{duration, position},
};
use crate::{history::Entry, recording};
use eframe::egui;

const ROLL: egui::Vec2 = egui::vec2(260.0, 30.0);
const NOTE: egui::Color32 = egui::Color32::from_rgb(0x66, 0xd9, 0xef);
const SOUNDING: egui::Color32 = egui::Color32::from_rgb(0xa6, 0xe2, 0x2e);
const PLAYHEAD: egui::Color32 = egui::Color32::from_rgb(0xfd, 0x97, 0x1f);
const LOOP: &str = "loop";
pub(super) const PINNED: &str = "Pinned";
const ALL: &str = "全container";

/// What a click in the list asks for; rows by their index in the list.
pub(super) enum Click {
    Listen(usize),
    Loop(usize),
    Filter(Option<String>),
}

/// The notes of `entry` as (start, length, pitch) ticks.
fn spans(entry: &Entry) -> Vec<(u64, u64, u8)> {
    let mut started = [None; 128];
    let mut spans = vec![];
    for e in &entry.events {
        let pitch = e.data[0] & 0x7f;
        let slot = &mut started[usize::from(pitch)];
        if recording::note_on(e) {
            *slot = Some(e.tick);
        } else if recording::note_off(e)
            && let Some(start) = slot.take()
        {
            spans.push((start, e.tick - start, pitch));
        }
    }
    let end = entry.length;
    spans.extend((0..128u8).filter_map(|p| started[usize::from(p)].map(|s| (s, end - s, p))));
    spans
}

/// The notes of `entry` across `rect`, lowest pitch at the bottom.
fn roll(painter: &egui::Painter, rect: egui::Rect, entry: &Entry, color: egui::Color32) {
    painter.rect_filled(rect, 2.0, egui::Color32::from_gray(30));
    let spans = spans(entry);
    let low = spans.iter().map(|n| n.2).min().unwrap_or(60);
    let high = spans.iter().map(|n| n.2).max().unwrap_or(60);
    let rows = f32::from(high - low + 1).max(12.0);
    let length = entry.length.max(1) as f32;
    let row = rect.height() / rows;
    for (start, ticks, pitch) in spans {
        let x = rect.left() + rect.width() * start as f32 / length;
        let width = (rect.width() * ticks as f32 / length).max(2.0);
        let y = rect.bottom() - row * f32::from(pitch - low + 1);
        let note = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, row.max(2.0)));
        painter.rect_filled(note.intersect(rect), 0.0, color);
    }
}

/// The container dropdown has the keys while it is open or focused.
pub(super) fn owns_keys(ctx: &egui::Context) -> bool {
    let combo = ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::unique("history-filter-focus")));
    egui::Popup::is_any_open(ctx) || ctx.memory(|m| combo.is_some_and(|id| m.has_focus(id)))
}

fn dropdown(ui: &mut egui::Ui, s: &Session) -> Option<Click> {
    let b = s.history.as_ref()?;
    let mut selected = b.container.clone();
    let mut containers: Vec<&str> = b.rows.iter().map(|r| r.entry.container.as_str()).collect();
    containers.extend(b.container.as_deref());
    containers.sort_unstable();
    containers.dedup();
    let combo = egui::ComboBox::from_id_salt("history-container")
        .selected_text(selected.clone().unwrap_or_else(|| ALL.into()))
        .width(160.0)
        .show_ui(ui, |ui| {
            let _all = ui.selectable_value(&mut selected, None, ALL);
            #[cfg(test)]
            test_rect(ui, ("history-filter-option", ALL.to_owned()), _all.rect);
            for c in containers {
                let _option = ui.selectable_value(&mut selected, Some(c.to_owned()), c);
                #[cfg(test)]
                test_rect(ui, ("history-filter-option", c.to_owned()), _option.rect);
            }
        });
    let id = combo.response.id;
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique("history-filter-focus"), id));
    #[cfg(test)]
    test_rect(ui, "history-filter", combo.response.rect);
    (selected != b.container).then_some(Click::Filter(selected))
}

/// Where a part was drawn, for the tests to click.
#[cfg(test)]
fn test_rect(ui: &egui::Ui, key: impl std::hash::Hash + std::fmt::Debug, rect: egui::Rect) {
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique(key), rect));
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(text).strong());
}

/// `m:ss` of an entry.
fn length(entry: &Entry) -> String {
    let seconds = duration(entry.length, entry.tempo).as_secs();
    format!("{:>2}:{:02}", seconds / 60, seconds % 60)
}

/// The rows; the audition lights its row, apart from the selection.
pub(super) fn list(ui: &mut egui::Ui, s: &mut Session) -> Option<Click> {
    let playing = position(s);
    let b = s.history.as_mut()?;
    let reveal = std::mem::take(&mut b.reveal);
    let b = s.history.as_ref()?;
    let mut clicked = None;
    egui::Panel::bottom("history-actions").show(ui, |ui| {
        ui.horizontal(|ui| clicked = dropdown(ui, s));
    });
    egui::ScrollArea::vertical().show(ui, |ui| {
        let mut date = None;
        for (k, &i) in b.shown.iter().enumerate() {
            let row = &b.rows[i];
            if k == 0 && b.pinned > 0 {
                heading(ui, PINNED);
            }
            if k >= b.pinned && date != Some(&row.date) {
                date = Some(&row.date);
                heading(ui, &row.date);
            }
            let egui::InnerResponse {
                inner: button,
                response,
            } = ui.horizontal(|ui| {
                // A pinned row is away from its day's heading.
                if k < b.pinned {
                    ui.label(egui::RichText::new(&row.date).monospace().weak());
                }
                ui.monospace(format!("#{}", row.number));
                ui.monospace(length(&row.entry));
                let (rect, _) = ui.allocate_exact_size(ROLL, egui::Sense::hover());
                let at = playing.filter(|&(r, _)| r == i);
                roll(
                    ui.painter(),
                    rect,
                    &row.entry,
                    if at.is_some() { SOUNDING } else { NOTE },
                );
                if let Some((_, done)) = at {
                    let x = rect.left() + rect.width() * done.min(1.0);
                    ui.painter()
                        .vline(x, rect.y_range(), egui::Stroke::new(2.0_f32, PLAYHEAD));
                }
                ui.label(&row.entry.container);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.button(LOOP).on_hover_text("Enter")
                })
                .inner
            });
            let rect = response.rect.expand2(egui::vec2(4.0, 1.0));
            if k == b.selected {
                ui.painter().rect_stroke(
                    rect,
                    2.0,
                    egui::Stroke::new(2.0_f32, ui.visuals().selection.stroke.color),
                    egui::StrokeKind::Inside,
                );
                if reveal {
                    ui.scroll_to_rect(rect, None);
                }
            }
            // Created after the button, so the row would take the button's clicks.
            let listen = egui::Rect::from_min_max(
                rect.min,
                egui::pos2(button.rect.left() - ui.spacing().item_spacing.x, rect.max.y),
            );
            let response = ui.interact(
                listen,
                ui.scope_id().with(("history", i)),
                egui::Sense::click(),
            );
            #[cfg(test)]
            test_rect(ui, ("history-row", k), listen);
            #[cfg(test)]
            test_rect(ui, ("history-loop", k), button.rect);
            if button.clicked() {
                clicked = Some(Click::Loop(k));
            } else if response.clicked() {
                clicked = Some(Click::Listen(k));
            }
        }
    });
    clicked
}
