//! Help: the keys the pads and the settings rows do not show, in a window of its own.
use super::Session;
use super::view::View;
use eframe::egui::{self, Color32, RichText};
use std::time::{Duration, Instant};

pub const TITLE: &str = "ヘルプ";
const SIZE: egui::Vec2 = egui::vec2(620.0, 680.0);
/// How long a summoned window blinks its frame.
const FLASH: Duration = Duration::from_secs(2);

const EDIT: Color32 = Color32::from_rgb(0xe6, 0xdb, 0x74);
const MOVE: Color32 = Color32::from_rgb(0x66, 0xd9, 0xef);
const PLAY: Color32 = Color32::from_rgb(0xa6, 0xe2, 0x2e);
const SOUND: Color32 = Color32::from_rgb(0xf9, 0x26, 0x72);

type Group = (Color32, &'static [(&'static str, &'static str)]);

const KEYBOARD: [Group; 4] = [
    (
        PLAY,
        &[
            ("Space", "録音開始"),
            ("Shift+Space", "録音停止"),
            ("↑ ↓", "音域"),
            ("Ctrl+E", "Phrase loop"),
            ("Ctrl+Enter", "to song"),
        ],
    ),
    (
        SOUND,
        &[
            ("← → / Ctrl+P", "Container"),
            ("Ctrl+Shift+N", "New container"),
            ("Ctrl+T", "音色選択"),
            ("Ctrl+X", "Effects"),
            ("F2", "Random patch"),
            ("Space / F2", "Random patch"),
            ("F3", "Macro sweep"),
            ("Ctrl+V", "Velocity"),
            ("Ctrl+W", "Modulation"),
        ],
    ),
    (
        EDIT,
        &[
            ("Ctrl+,", "設定"),
            ("Ctrl+.", "Piano"),
            ("Ctrl+J", "History"),
            ("Esc", "録音確定"),
            ("Shift+Esc", "録音破棄"),
            ("Ctrl+Shift+P", "コマンドパレット"),
        ],
    ),
    (
        MOVE,
        &[
            ("F6 / Shift+F6", "Pane移動"),
            ("Ctrl+F6", "Pane折りたたみ"),
            ("Ctrl+Shift+F6", "折りたたみ検索"),
        ],
    ),
];

/// Rows the Simple view leaves out: their keys do nothing there, or it has a row of its own.
const FULL_ONLY: [&str; 10] = [
    "Space",
    "Shift+Space",
    "Ctrl+E",
    "Ctrl+Enter",
    "← → / Ctrl+P",
    "Ctrl+Shift+N",
    "F2",
    "Ctrl+W",
    "Esc",
    "Shift+Esc",
];
/// Rows the Full view leaves out, for the same reasons.
const SIMPLE_ONLY: [&str; 2] = ["Space / F2", "F3"];

fn listed(view: View, key: &str) -> bool {
    match view {
        View::Simple => !FULL_ONLY.contains(&key),
        View::Full => !SIMPLE_ONLY.contains(&key),
    }
}

const SETTINGS: [Group; 2] = [
    (MOVE, &[("↑ ↓", "項目選択")]),
    (
        EDIT,
        &[
            ("← →", "値変更"),
            ("Shift+← →", "大きく変更"),
            ("Esc", "閉じる"),
        ],
    ),
];

const HISTORY: [Group; 3] = [
    (MOVE, &[("↑ ↓", "phrase選択")]),
    (PLAY, &[("Space", "試聴")]),
    (
        EDIT,
        &[
            ("Enter", "loop"),
            ("P", "ピン留め"),
            ("Ctrl+↑ ↓", "ピンの並べ替え"),
            ("Esc", "閉じる"),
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

fn key_groups(ui: &mut egui::Ui, groups: &[Group], shown: impl Fn(&str) -> bool) {
    for (i, (color, keys)) in groups.iter().enumerate() {
        if i > 0 {
            ui.end_row();
        }
        for (key, word) in keys.iter().filter(|(key, _)| shown(key)) {
            ui.label(RichText::new(*key).monospace().color(*color));
            ui.label(*word);
            ui.end_row();
        }
    }
}

/// Pads show their keys and the settings window the shortcuts of its rows, so only the rest is
/// listed, and of the keyboard's keys only those that work in `view`.
pub(super) fn body(ui: &mut egui::Ui, view: View) {
    ui.heading("Virtual MIDI keyboard");
    egui::Grid::new("keyboard-help").show(ui, |ui| {
        key_groups(ui, &KEYBOARD, |key| listed(view, key));
    });
    for (heading, id, groups) in [
        ("設定", "settings-help", &SETTINGS[..]),
        ("History", "history-help", &HISTORY[..]),
    ] {
        ui.heading(heading);
        egui::Grid::new(id).show(ui, |ui| key_groups(ui, groups, |_| true));
    }
    ui.separator();
    ui.weak("Esc: 閉じる");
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
                .with_title(TITLE)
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
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::both().show(ui, |ui| body(ui, view));
        });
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
    fn every_view_only_key_is_a_keyboard_row() {
        let keys: Vec<&str> = (super::KEYBOARD.iter())
            .flat_map(|(_, rows)| rows.iter().map(|(key, _)| *key))
            .collect();
        for key in super::FULL_ONLY.iter().chain(&super::SIMPLE_ONLY) {
            assert!(keys.contains(key), "{key} in {keys:?}");
        }
    }

    #[test]
    fn f3_names_the_macro_sweep_and_no_row_a_step_sequencer() {
        let groups = super::KEYBOARD
            .iter()
            .chain(&super::SETTINGS)
            .chain(&super::HISTORY);
        for (key, word) in groups.flat_map(|(_, rows)| rows.iter()) {
            assert!(
                !key.contains("F3") || *word == "Macro sweep",
                "{key} {word}"
            );
            let word = word.to_lowercase();
            for gone in ["step", "sequencer", "grid", "drum", "ステップ"] {
                assert!(!word.contains(gone), "{key} {word}");
            }
        }
    }
}
