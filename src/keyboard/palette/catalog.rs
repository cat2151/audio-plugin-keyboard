//! The candidates of each pane: the keys that run them and when they cannot run.
use super::super::{
    Session, arpeggio,
    dock::{Host, Pane},
    history_window, play,
    setup::{self, Item},
};
use crate::command_palette::Command;
use eframe::egui::{Key, Modifiers};

mod effects;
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
    name: &'static str,
    words: &'static str,
    shortcut: &'static str,
    key: (Key, Modifiers),
    enabled: bool,
) -> Command {
    Command::new(id, name, words, shortcut, &[key], enabled)
}

/// The keyboard's and the piano's own keys: recording, the octave or kit rows, the container,
/// and those of the effects.
fn pads(s: &Session) -> Vec<Command> {
    let armed = s.armed();
    let kit = s.sound().kit.is_some();
    let playing = vec![
        one(
            "record",
            "cmd_record",
            "録音 rec",
            "Space",
            (Key::Space, NONE),
            !armed && s.full(),
        ),
        one(
            "stop-recording",
            "cmd_stop_recording",
            "録音 停止 確定 stop",
            "Shift+Space / Esc",
            (Key::Space, SHIFT),
            armed,
        ),
        one(
            "discard-take",
            "cmd_discard_take",
            "録音 破棄 取り消し",
            "Shift+Esc",
            (Key::Escape, SHIFT),
            armed,
        ),
        one(
            "stop-arpeggio",
            "cmd_stop_arpeggio",
            "アルペジオ 停止 arpeggio hold",
            "Esc",
            (Key::Escape, NONE),
            arpeggio::holds(s),
        ),
        one(
            "octave-up",
            "cmd_octave_up",
            "音域 オクターブ octave",
            "↑",
            (Key::ArrowUp, NONE),
            !kit && play::octave_moves(s, true),
        ),
        one(
            "octave-down",
            "cmd_octave_down",
            "音域 オクターブ octave",
            "↓",
            (Key::ArrowDown, NONE),
            !kit && play::octave_moves(s, false),
        ),
        one(
            "kit-page-up",
            "cmd_kit_page_up",
            "kit ページ 行",
            "↑",
            (Key::ArrowUp, NONE),
            kit,
        ),
        one(
            "kit-page-down",
            "cmd_kit_page_down",
            "kit ページ 行",
            "↓",
            (Key::ArrowDown, NONE),
            kit,
        ),
        one(
            "previous-container",
            "cmd_previous_container",
            "container 切り替え",
            "←",
            (Key::ArrowLeft, NONE),
            setup::enabled(s, Item::Sound),
        ),
    ];
    let playing = playing.into_iter().map(|c| {
        if s.effect_keys.held() {
            // The row of effects would take the key.
            c.after((Key::Escape, NONE))
        } else {
            c
        }
    });
    playing.chain(effects::commands(s)).collect()
}

/// The catalog key of the name a pane's candidates show.
pub(super) fn name(pane: Pane) -> &'static str {
    match pane {
        Pane::Keyboard => crate::command_palette::KEYBOARD,
        Pane::Settings => "palette_settings",
        Pane::Piano => "palette_piano",
        Pane::History => "palette_history",
        Pane::Oscilloscope => "palette_oscilloscope",
        Pane::Lissajous => "palette_lissajous",
        Pane::Spectrum => "palette_spectrum",
        Pane::Chain => "palette_chain",
        Pane::Arpeggio => "palette_arpeggio",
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
        Pane::Keyboard
        | Pane::Piano
        | Pane::Oscilloscope
        | Pane::Lissajous
        | Pane::Spectrum
        | Pane::Chain
        | Pane::Arpeggio => container,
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
        Pane::Keyboard
        | Pane::Piano
        | Pane::Oscilloscope
        | Pane::Lissajous
        | Pane::Spectrum
        | Pane::Arpeggio => pads(s),
        Pane::Chain => pads(s).into_iter().chain([effects::close()]).collect(),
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
