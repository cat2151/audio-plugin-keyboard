//! Help: the keys the pads and the settings rows do not show, in a window of its own.
use super::Session;
use super::view::View;
use crate::i18n::t;
use eframe::egui::{self, Color32, RichText};
use std::time::{Duration, Instant};

pub fn title() -> &'static str {
    t("help_title")
}
const SIZE: egui::Vec2 = egui::vec2(620.0, 680.0);
/// How long a summoned window blinks its frame.
const FLASH: Duration = Duration::from_secs(2);

const EDIT: Color32 = Color32::from_rgb(0xe6, 0xdb, 0x74);
const MOVE: Color32 = Color32::from_rgb(0x66, 0xd9, 0xef);
const PLAY: Color32 = Color32::from_rgb(0xa6, 0xe2, 0x2e);
const SOUND: Color32 = Color32::from_rgb(0xf9, 0x26, 0x72);

/// A row is the keys and the catalog key of what they do.
type Row = (&'static str, &'static str);
type Group = (Color32, &'static [Row]);

const KEYBOARD: [Group; 4] = [
    (
        PLAY,
        &[
            ("Space", "help_rec_start"),
            ("Shift+Space", "help_rec_stop"),
            ("↑ ↓", "help_octave"),
            ("Ctrl+E", "help_phrase_loop"),
            ("Ctrl+E", "help_repeat"),
            ("Ctrl+A", "pane_arpeggio"),
            ("Esc", "help_arpeggio_stop"),
            ("Ctrl+Enter", "help_to_song"),
        ],
    ),
    (
        SOUND,
        &[
            ("← → / Ctrl+P", "help_container"),
            ("Ctrl+Shift+N", "help_new_container"),
            ("Ctrl+T", "help_browse_patches"),
            ("Ctrl+X", "help_effects"),
            ("F2", "help_random_patch"),
            ("Space / F2", "help_random_patch"),
            ("F3", "help_macro_sweep"),
            ("Ctrl+V", "help_velocity"),
            ("Ctrl+W", "help_modulation"),
        ],
    ),
    (
        EDIT,
        &[
            ("Ctrl+,", "pane_settings"),
            ("Ctrl+.", "pane_piano"),
            ("Ctrl+J", "pane_history"),
            ("Esc", "help_commit"),
            ("Shift+Esc", "help_discard"),
            ("Ctrl+Shift+P", "help_palette"),
        ],
    ),
    (
        MOVE,
        &[
            ("F6 / Shift+F6", "help_next_pane"),
            ("Ctrl+F6", "help_collapse_pane"),
            ("Ctrl+Shift+F6", "help_find_collapsed"),
        ],
    ),
];

/// Rows the Simple view leaves out: their keys do nothing there, or it has a row of its own.
const FULL_ONLY: [Row; 10] = [
    ("Space", "help_rec_start"),
    ("Shift+Space", "help_rec_stop"),
    ("Ctrl+E", "help_phrase_loop"),
    ("Ctrl+Enter", "help_to_song"),
    ("← → / Ctrl+P", "help_container"),
    ("Ctrl+Shift+N", "help_new_container"),
    ("F2", "help_random_patch"),
    ("Ctrl+W", "help_modulation"),
    ("Esc", "help_commit"),
    ("Shift+Esc", "help_discard"),
];
/// Rows the Full view leaves out, for the same reasons.
const SIMPLE_ONLY: [Row; 5] = [
    ("Space / F2", "help_random_patch"),
    ("F3", "help_macro_sweep"),
    ("Ctrl+E", "help_repeat"),
    ("Ctrl+A", "pane_arpeggio"),
    ("Esc", "help_arpeggio_stop"),
];

fn listed(view: View, row: &Row) -> bool {
    match view {
        View::Simple => !FULL_ONLY.contains(row),
        View::Full => !SIMPLE_ONLY.contains(row),
    }
}

/// While the row of effects has the keys.
const EFFECTS: [Group; 2] = [
    (
        MOVE,
        &[
            ("← → / K J", "help_effect_select"),
            ("Shift+← → / Shift+K J", "help_effect_move"),
        ],
    ),
    (
        EDIT,
        &[
            ("A", "help_effect_add"),
            ("X", "help_effect_replace"),
            ("B", "keyboard_effect_bypass"),
            ("Delete", "help_effect_remove"),
            ("Enter / Esc", "help_close"),
        ],
    ),
];

const SETTINGS: [Group; 2] = [
    (MOVE, &[("↑ ↓", "help_select_row")]),
    (
        EDIT,
        &[
            ("← →", "help_change_value"),
            ("Shift+← →", "help_change_more"),
            ("Esc", "help_close"),
        ],
    ),
];

const HISTORY: [Group; 3] = [
    (MOVE, &[("↑ ↓", "help_select_phrase")]),
    (PLAY, &[("Space", "help_preview")]),
    (
        EDIT,
        &[
            ("Enter", "help_loop"),
            ("P", "help_pin"),
            ("Ctrl+↑ ↓", "help_reorder_pins"),
            ("Esc", "help_close"),
        ],
    ),
];

const LAYOUT_HISTORY: [Group; 2] = [
    (MOVE, &[("↑ ↓", "help_select_layout")]),
    (
        EDIT,
        &[
            ("Enter", "help_apply"),
            ("F2", "help_rename"),
            ("Esc", "help_revert"),
        ],
    ),
];

#[derive(Default)]
pub(super) struct Help {
    pub(super) open: bool,
    /// Lifted above the other windows on its next frame.
    raise: bool,
    flash: Option<Instant>,
    /// Kept while the window is open, so moving it is not undone.
    builder: Option<egui::ViewportBuilder>,
    /// Where the window was last, as outer position and inner size; it reopens there.
    pub(super) place: Option<[f32; 4]>,
}

fn viewport() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("virtual-midi-keyboard-help")
}

/// Opens help above every other window, leaving the keyboard focus where it is.
pub(super) fn summon(s: &mut Session) {
    let help = &mut s.help;
    help.open = true;
    help.raise = true;
    help.flash = Some(Instant::now());
}

fn key_groups(ui: &mut egui::Ui, groups: &[Group], shown: impl Fn(&Row) -> bool) {
    for (i, (color, keys)) in groups.iter().enumerate() {
        if i > 0 {
            ui.end_row();
        }
        for (key, word) in keys.iter().filter(|row| shown(row)) {
            ui.label(RichText::new(*key).monospace().color(*color));
            ui.label(t(word));
            ui.end_row();
        }
    }
}

/// What the help window shows for the view `s` is in.
pub fn contents(ui: &mut egui::Ui, s: &Session) {
    scrolled(ui, s.view);
}

fn scrolled(ui: &mut egui::Ui, view: View) {
    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::both().show(ui, |ui| body(ui, view));
    });
}

/// Pads show their keys and the settings window the shortcuts of its rows, so only the rest is
/// listed, and of the keyboard's keys only those that work in `view`.
pub(super) fn body(ui: &mut egui::Ui, view: View) {
    ui.heading("Virtual MIDI keyboard");
    egui::Grid::new("keyboard-help").show(ui, |ui| {
        key_groups(ui, &KEYBOARD, |row| listed(view, row));
    });
    for (heading, id, groups) in SECTIONS {
        ui.heading(t(heading));
        egui::Grid::new(id).show(ui, |ui| key_groups(ui, groups, |_| true));
    }
    ui.separator();
    ui.weak(format!("Esc: {}", t("help_close")));
}

/// The sections after the keyboard's: the catalog key of the heading, the grid id and the rows.
const SECTIONS: [(&str, &str, &[Group]); 4] = [
    ("help_effects", "effects-help", &EFFECTS),
    ("pane_settings", "settings-help", &SETTINGS),
    ("pane_history", "history-help", &HISTORY),
    (
        "help_layout_history",
        "layout-history-help",
        &LAYOUT_HISTORY,
    ),
];

/// The catalog key of every heading and row the help can draw, in either view.
#[cfg(test)]
pub(super) fn words() -> Vec<&'static str> {
    let rows = (KEYBOARD.iter().chain(SECTIONS.iter().flat_map(|s| s.2)))
        .flat_map(|(_, rows)| rows.iter().map(|(_, word)| *word));
    let mut words: Vec<_> = rows.chain(SECTIONS.map(|s| s.0)).collect();
    words.sort();
    words.dedup();
    words
}

/// Blinks the window frame in two Monokai colors until `FLASH` has passed.
fn flash(help: &mut Help, ctx: &egui::Context) {
    let Some(start) = help.flash else { return };
    let elapsed = start.elapsed();
    if elapsed >= FLASH {
        help.flash = None;
        return;
    }
    let color = if (elapsed.as_millis() / 125) % 2 == 0 {
        SOUND
    } else {
        EDIT
    };
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("help-flash"),
    ))
    .rect_stroke(
        ctx.content_rect().shrink(4.0),
        0.0_f32,
        egui::Stroke::new(8.0_f32, color),
        egui::StrokeKind::Middle,
    );
    ctx.request_repaint_after_for(Duration::from_millis(30), egui::ViewportId::ROOT);
}

/// Puts the current native window above every normal window without activating it.
fn lift(ctx: &egui::Context) {
    for level in [egui::WindowLevel::AlwaysOnTop, egui::WindowLevel::Normal] {
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
    }
}

/// The open help as a native window; without native windows it is not shown.
pub(super) fn show(ctx: &egui::Context, s: &mut Session) {
    let view = s.view;
    let help = &mut s.help;
    if !help.open || ctx.embed_viewports() {
        help.builder = None;
        return;
    }
    let place = help.place;
    let builder = help
        .builder
        .get_or_insert_with(|| {
            let builder = egui::ViewportBuilder::default()
                .with_title(title())
                .with_active(false)
                .with_inner_size(SIZE)
                .with_min_inner_size([240.0, 160.0]);
            match place {
                Some([x, y, w, h]) => builder.with_position([x, y]).with_inner_size([w, h]),
                None => builder,
            }
        })
        .clone();
    crate::startup::mark(crate::startup::Stage::HelpShown);
    ctx.show_viewport_immediate(viewport(), builder, |ui, _| {
        let ctx = ui.ctx().clone();
        let close = ctx.input(|i| {
            i.viewport().close_requested()
                || i.key_pressed(egui::Key::Escape)
                || i.key_pressed(egui::Key::F1)
        });
        if close {
            help.open = false;
            return;
        }
        if std::mem::take(&mut help.raise) {
            lift(&ctx);
        }
        ctx.input(|i| {
            if let (Some(outer), Some(inner)) = (i.viewport().outer_rect, i.viewport().inner_rect) {
                help.place = Some([outer.min.x, outer.min.y, inner.width(), inner.height()]);
            }
        });
        scrolled(ui, view);
        flash(help, &ctx);
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_keys_between_panes_and_the_palette_key_are_listed() {
        let keys: Vec<&str> = (super::KEYBOARD.iter())
            .flat_map(|(_, rows)| rows.iter().map(|(key, _)| *key))
            .collect();
        for key in ["F6 / Shift+F6", "Ctrl+F6", "Ctrl+Shift+F6", "Ctrl+Shift+P"] {
            assert!(keys.contains(&key), "{key} in {keys:?}");
        }
    }

    #[test]
    fn the_keys_of_the_layout_history_window_are_listed() {
        let keys: Vec<&str> = (super::LAYOUT_HISTORY.iter())
            .flat_map(|(_, rows)| rows.iter().map(|(key, _)| *key))
            .collect();
        for key in ["↑ ↓", "Enter", "F2", "Esc"] {
            assert!(keys.contains(&key), "{key} in {keys:?}");
        }
    }

    #[test]
    fn every_view_only_row_is_a_keyboard_row() {
        let rows: Vec<&super::Row> = (super::KEYBOARD.iter())
            .flat_map(|(_, rows)| rows.iter())
            .collect();
        for row in super::FULL_ONLY.iter().chain(&super::SIMPLE_ONLY) {
            assert!(rows.contains(&row), "{row:?} in {rows:?}");
        }
    }

    #[test]
    fn f3_names_the_macro_sweep_and_no_row_a_step_sequencer() {
        let groups = super::KEYBOARD
            .iter()
            .chain(&super::EFFECTS)
            .chain(&super::SETTINGS)
            .chain(&super::HISTORY)
            .chain(&super::LAYOUT_HISTORY);
        for (key, word) in groups.flat_map(|(_, rows)| rows.iter()) {
            assert!(
                !key.contains("F3") || *word == "help_macro_sweep",
                "{key} {word}"
            );
            for language in ["ja", "en"] {
                let word = crate::i18n::text_in(language, word).to_lowercase();
                for gone in ["step", "sequencer", "grid", "drum", "ステップ"] {
                    assert!(!word.contains(gone), "{key} {word}");
                }
            }
        }
    }
}
