//! The history pane's own candidates: the rows, their audition, Loop and pins. While the pane
//! is closed its rows are not read yet, so those that act on a row are offered whenever there
//! is a history to read.
use super::super::super::{Session, history_window};
use super::{CTRL, NONE, one};
use crate::command_palette::Command;
use eframe::egui::Key;

pub(super) fn commands(s: &Session) -> Vec<Command> {
    let rows = s.history.is_some() || s.history_dir.is_some();
    let pinned = history_window::pinned_selected(s);
    let auditioning = history_window::auditioning(s);
    vec![
        one(
            "previous-phrase",
            "cmd_previous_phrase",
            "phrase 選択 履歴",
            "↑",
            (Key::ArrowUp, NONE),
            rows,
        ),
        one(
            "next-phrase",
            "cmd_next_phrase",
            "phrase 選択 履歴",
            "↓",
            (Key::ArrowDown, NONE),
            rows,
        ),
        one(
            "move-pin-up",
            "cmd_move_pin_up",
            "ピン 並べ替え",
            "Ctrl+↑",
            (Key::ArrowUp, CTRL),
            pinned,
        ),
        one(
            "move-pin-down",
            "cmd_move_pin_down",
            "ピン 並べ替え",
            "Ctrl+↓",
            (Key::ArrowDown, CTRL),
            pinned,
        ),
        one(
            "audition",
            "cmd_audition",
            "試聴 再生 listen",
            "Space",
            (Key::Space, NONE),
            rows && !auditioning,
        ),
        one(
            "stop-audition",
            "cmd_stop_audition",
            "試聴 停止",
            "Space",
            (Key::Space, NONE),
            auditioning,
        ),
        one(
            "make-loop",
            "cmd_make_loop",
            "loop ループ",
            "Enter",
            (Key::Enter, NONE),
            rows,
        ),
        one(
            "toggle-pin",
            "cmd_toggle_pin",
            "ピン 固定 pin",
            "P",
            (Key::P, NONE),
            rows,
        ),
        one(
            "close-history",
            "cmd_close_history",
            "履歴 閉じる",
            "Esc",
            (Key::Escape, NONE),
            true,
        ),
    ]
}
