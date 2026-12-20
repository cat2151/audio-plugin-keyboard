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
            "Previous setting",
            "前の項目へ",
            "項目 選択 設定",
            "↑",
            (Key::ArrowUp, NONE),
            true,
        ),
        one(
            "next-setting",
            "Next setting",
            "次の項目へ",
            "項目 選択 設定",
            "↓",
            (Key::ArrowDown, NONE),
            true,
        ),
        one(
            "decrease-value",
            "Decrease value",
            "値を下げる",
            "値 変更 設定",
            "←",
            (Key::ArrowLeft, NONE),
            changes,
        ),
        one(
            "increase-value",
            "Increase value",
            "値を上げる",
            "値 変更 設定",
            "→",
            (Key::ArrowRight, NONE),
            changes,
        ),
        one(
            "decrease-value-more",
            "Decrease value more",
            "値を大きく下げる",
            "値 変更 大きく 設定",
            "Shift+←",
            (Key::ArrowLeft, SHIFT),
            changes,
        ),
        one(
            "increase-value-more",
            "Increase value more",
            "値を大きく上げる",
            "値 変更 大きく 設定",
            "Shift+→",
            (Key::ArrowRight, SHIFT),
            changes,
        ),
        one(
            "toggle-pane",
            "Open or close the pane",
            "pane を開閉",
            "開く 閉じる 表示 pane オシロスコープ リサジュー スペクトラム oscilloscope lissajous spectrum",
            "Enter",
            (Key::Enter, NONE),
            s.item.pane().is_some(),
        ),
        one(
            "reset-layout",
            "Reset layout",
            "配置をリセット",
            "配置 リセット layout",
            "Enter",
            (Key::Enter, NONE),
            s.item == Item::ResetPlaces,
        ),
        one(
            "close-settings",
            "Close settings",
            "設定を閉じる",
            "設定 閉じる",
            "Esc",
            (Key::Escape, NONE),
            true,
        ),
    ]
}
