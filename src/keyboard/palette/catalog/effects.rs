//! The candidates that change the effects: the one the row's keys are on, or the last one while
//! the pads have the keys, which get them back.
use super::super::super::{Session, effects};
use super::{CTRL, NONE, SHIFT, one};
use crate::command_palette::Command;
use eframe::egui::Key;

/// Below the changes, so that `effect` and Enter does not close the pane.
pub(super) fn close() -> Command {
    Command::new(
        effects::CLOSE,
        "cmd_close_chain",
        "音源 エフェクト 画像 instrument effects 閉じる",
        "",
        &[],
        true,
    )
}

pub(super) fn commands(s: &Session) -> Vec<Command> {
    let sound = s.sound();
    let held = s.effect_keys.held();
    let count = sound.patch.effects.len();
    let at = s
        .effect_keys
        .chosen(count)
        .unwrap_or(count.saturating_sub(1));
    let plays = !sound.drums && sound.patch.instrument.is_some();
    let some = !sound.drums && count > 0;
    let start = (Key::X, CTRL);
    let change = |id, name, words, shortcut, key, enabled| {
        let end = (Key::Escape, NONE);
        let keys = [start, key, end];
        let keys = if held { &keys[1..2] } else { &keys[..] };
        Command::new(id, name, words, shortcut, keys, enabled)
    };
    vec![
        one(
            "edit-effects",
            "cmd_edit_effects",
            "エフェクト effect",
            "Ctrl+X",
            start,
            !sound.drums && !held,
        ),
        change(
            "add-effect",
            "cmd_add_effect",
            "エフェクト effect 追加",
            "Ctrl+X A",
            (Key::A, NONE),
            plays,
        ),
        change(
            "replace-effect",
            "cmd_replace_effect",
            "エフェクト effect 変更 一覧",
            "Ctrl+X X",
            (Key::X, NONE),
            some,
        ),
        change(
            "bypass-effect",
            "cmd_bypass_effect",
            "エフェクト effect バイパス",
            "Ctrl+X B",
            (Key::B, NONE),
            some,
        ),
        change(
            "remove-effect",
            "cmd_remove_effect",
            "エフェクト effect 削除",
            "Ctrl+X Delete",
            (Key::Delete, NONE),
            some,
        ),
        change(
            "effect-earlier",
            "cmd_effect_earlier",
            "エフェクト effect 順番 並べ替え",
            "Ctrl+X Shift+←",
            (Key::ArrowLeft, SHIFT),
            some && at > 0,
        ),
        change(
            "effect-later",
            "cmd_effect_later",
            "エフェクト effect 順番 並べ替え",
            "Ctrl+X Shift+→",
            (Key::ArrowRight, SHIFT),
            some && at + 1 < count,
        ),
    ]
}
