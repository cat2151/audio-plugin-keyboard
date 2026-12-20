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
            "Previous phrase",
            "前の phrase へ",
            "phrase 選択 履歴",
            "↑",
            (Key::ArrowUp, NONE),
            rows,
        ),
        one(
            "next-phrase",
            "Next phrase",
            "次の phrase へ",
            "phrase 選択 履歴",
            "↓",
            (Key::ArrowDown, NONE),
            rows,
        ),
        one(
            "move-pin-up",
            "Move pin up",
            "ピンを上へ",
            "ピン 並べ替え",
            "Ctrl+↑",
            (Key::ArrowUp, CTRL),
            pinned,
        ),
        one(
            "move-pin-down",
            "Move pin down",
            "ピンを下へ",
            "ピン 並べ替え",
            "Ctrl+↓",
            (Key::ArrowDown, CTRL),
            pinned,
        ),
        one(
            "audition",
            "Audition",
            "試聴",
            "試聴 再生 listen",
            "Space",
            (Key::Space, NONE),
            rows && !auditioning,
        ),
        one(
            "stop-audition",
            "Stop audition",
            "試聴停止",
            "試聴 停止",
            "Space",
            (Key::Space, NONE),
            auditioning,
        ),
        one(
            "make-loop",
            "Make loop",
            "Loop にする",
            "loop ループ",
            "Enter",
            (Key::Enter, NONE),
            rows,
        ),
        one(
            "toggle-pin",
            "Pin / unpin",
            "ピン留め・解除",
            "ピン 固定 pin",
            "P",
            (Key::P, NONE),
            rows,
        ),
        one(
            "close-history",
            "Close history",
            "History を閉じる",
            "履歴 閉じる",
            "Esc",
            (Key::Escape, NONE),
            true,
        ),
    ]
}
