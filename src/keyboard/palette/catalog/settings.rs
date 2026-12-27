//! The settings pane's own candidates: the rows and their values.
use super::super::super::{
    Session,
    setup::{self, Item},
};
use super::{NONE, SHIFT, one};
use crate::command_palette::Command;
use eframe::egui::Key;

pub(super) fn commands(s: &Session) -> Vec<Command> {
    let changes = setup::enabled(s, s.item);
    vec![
        one(
            "previous-setting",
            "cmd_previous_setting",
            "項目 選択 設定",
            "↑",
            (Key::ArrowUp, NONE),
            true,
        ),
        one(
            "next-setting",
            "cmd_next_setting",
            "項目 選択 設定",
            "↓",
            (Key::ArrowDown, NONE),
            true,
        ),
        one(
            "decrease-value",
            "cmd_decrease_value",
            "値 変更 設定",
            "←",
            (Key::ArrowLeft, NONE),
            changes,
        ),
        one(
            "increase-value",
            "cmd_increase_value",
            "値 変更 設定",
            "→",
            (Key::ArrowRight, NONE),
            changes,
        ),
        one(
            "decrease-value-more",
            "cmd_decrease_value_more",
            "値 変更 大きく 設定",
            "Shift+←",
            (Key::ArrowLeft, SHIFT),
            changes,
        ),
        one(
            "increase-value-more",
            "cmd_increase_value_more",
            "値 変更 大きく 設定",
            "Shift+→",
            (Key::ArrowRight, SHIFT),
            changes,
        ),
        one(
            "toggle-pane",
            "cmd_toggle_pane",
            "開く 閉じる 表示 pane オシロスコープ リサジュー スペクトラム oscilloscope lissajous spectrum",
            "Enter",
            (Key::Enter, NONE),
            s.item.pane().is_some(),
        ),
        one(
            "reset-layout",
            "cmd_reset_layout",
            "配置 リセット layout",
            "Enter",
            (Key::Enter, NONE),
            s.item == Item::ResetPlaces,
        ),
        one(
            "close-settings",
            "cmd_close_settings",
            "設定 閉じる",
            "Esc",
            (Key::Escape, NONE),
            true,
        ),
    ]
}
