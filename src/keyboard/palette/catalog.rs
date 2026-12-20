//! The candidates of each pane: the keys that run them and when they cannot run.
use super::super::{
    Session,
    dock::{Host, Pane},
    history_window, play,
    setup::{self, Item},
};
use crate::command_palette::Command;
use eframe::egui::{Key, Modifiers};

mod history;
mod settings;
mod shared;

pub(super) const NONE: Modifiers = Modifiers::NONE;
pub(super) const CTRL: Modifiers = Modifiers::CTRL;
pub(super) const SHIFT: Modifiers = Modifiers::SHIFT;

pub(super) fn ctrl_shift() -> Modifiers {
    Modifiers::CTRL | Modifiers::SHIFT
}

/// One candidate with one key.
pub(super) fn one(
    id: &'static str,
    label: &'static str,
    japanese: &'static str,
    words: &'static str,
    shortcut: &'static str,
    key: (Key, Modifiers),
    enabled: bool,
) -> Command {
    Command::new(id, label, japanese, words, shortcut, &[key], enabled)
}

/// The keyboard's and the piano's own keys: recording, the octave or kit rows, the container.
fn pads(s: &Session) -> Vec<Command> {
    let armed = s.armed();
    let kit = s.sound().kit.is_some();
    vec![
        one(
            "record",
            "Record",
            "録音開始",
            "録音 rec",
            "Space",
            (Key::Space, NONE),
            !armed && s.full(),
        ),
        one(
            "stop-recording",
            "Stop recording",
            "録音停止・確定",
            "録音 停止 確定 stop",
            "Shift+Space / Esc",
            (Key::Space, SHIFT),
            armed,
        ),
        one(
            "discard-take",
            "Discard take",
            "録音破棄",
            "録音 破棄 取り消し",
            "Shift+Esc",
            (Key::Escape, SHIFT),
            armed,
        ),
        one(
            "octave-up",
            "Octave up",
            "音域を上げる",
            "音域 オクターブ octave",
            "↑",
            (Key::ArrowUp, NONE),
            !kit && play::octave_moves(s, true),
        ),
        one(
            "octave-down",
            "Octave down",
            "音域を下げる",
            "音域 オクターブ octave",
            "↓",
            (Key::ArrowDown, NONE),
            !kit && play::octave_moves(s, false),
        ),
        one(
            "kit-page-up",
            "Next kit rows",
            "kit の次の行へ",
            "kit ページ 行",
            "↑",
            (Key::ArrowUp, NONE),
            kit,
        ),
        one(
            "kit-page-down",
            "Previous kit rows",
            "kit の前の行へ",
            "kit ページ 行",
            "↓",
            (Key::ArrowDown, NONE),
            kit,
        ),
        one(
            "previous-container",
            "Previous container",
            "前の container へ",
            "container 切り替え",
            "←",
            (Key::ArrowLeft, NONE),
            setup::enabled(s, Item::Sound),
        ),
    ]
}

/// The name a pane's candidates show.
pub(super) fn name(pane: Pane) -> &'static str {
    match pane {
        Pane::Keyboard => "Keyboard",
        Pane::Settings => "Settings",
        Pane::Piano => "Piano",
        Pane::History => "History",
        Pane::Oscilloscope => "Oscilloscope",
        Pane::Lissajous => "Lissajous",
        Pane::Spectrum => "Spectrum",
    }
}

/// What every candidate acts on: the selected container, among how many.
fn container(s: &Session) -> String {
    format!("container {} of {}", s.selected, s.sounds.len())
}

/// What the own candidates of `pane` act on: the container, and the selected setting or the
/// selected history row. A closed history pane has no row yet.
pub(super) fn target(s: &Session, pane: Pane) -> String {
    let container = container(s);
    match pane {
        Pane::Keyboard | Pane::Piano | Pane::Oscilloscope | Pane::Lissajous | Pane::Spectrum => {
            container
        }
        Pane::Settings => format!("{container}, {:?}", s.item),
        Pane::History => match history_window::selected_row(s) {
            Some((date, number)) => format!("{container}, {date} #{number}"),
            None => container,
        },
    }
}

/// What the own candidates of `pane` act on while it is closed: what a candidate chosen then
/// was chosen for, once opening the pane read its rows.
pub(super) fn unopened_target(s: &Session, pane: Pane) -> String {
    match pane {
        Pane::History => container(s),
        _ => target(s, pane),
    }
}

/// The candidates of `pane` in the window `host`, named after it: the window keys every pane
/// shares, then the pane's own.
pub(super) fn of(s: &Session, host: Host, pane: Pane) -> (Vec<Command>, Vec<Command>) {
    let own = match pane {
        Pane::Keyboard | Pane::Piano | Pane::Oscilloscope | Pane::Lissajous | Pane::Spectrum => {
            pads(s)
        }
        Pane::Settings => settings::commands(s),
        Pane::History => history::commands(s),
    };
    let named = |commands: Vec<Command>, target: String| -> Vec<Command> {
        let screen = name(pane);
        let named = commands.into_iter().map(|c| c.in_pane(screen));
        named.map(|c| c.on(target.clone())).collect()
    };
    (
        named(shared::commands(s, host), container(s)),
        named(own, target(s, pane)),
    )
}
