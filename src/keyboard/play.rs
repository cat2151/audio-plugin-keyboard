//! Playing: keys and the mouse sound pads; arrows move the range, Tab the mode; Rec records
//! takes until Stop or Esc commits them.
use super::{
    DIVISION, Sent, Session, capture,
    dock::{self, Host, Pane},
    history_window, phrase, settings_window, setup, sounds,
    window::Pointer,
};
use crate::{
    command_palette,
    engine::keys,
    pads,
    recording::{Pad, Range, Recorder},
};
use eframe::egui::{self, Key, Modifiers};
use std::time::Duration;

/// Only these modifiers, ignoring the platform's command key.
pub(super) fn matches(actual: Modifiers, expected: Modifiers) -> bool {
    actual.ctrl == expected.ctrl
        && actual.alt == expected.alt
        && actual.shift == expected.shift
        && actual.mac_cmd == expected.mac_cmd
}

/// Pitches that started at `velocity`, or stopped for 0, at `at`.
fn send(s: &mut Session, result: Result<Vec<u8>, String>, velocity: u8, at: Duration) {
    match result {
        Ok(pitches) => {
            // Before the keys, so a replaced Loop's Note Off cannot cut a key of its pitch.
            phrase::heard(s, &pitches, velocity, at);
            capture::record(s, &pitches, velocity, at);
            let sound = s.selected;
            s.words.extend(
                pitches
                    .into_iter()
                    .map(|p| (sound, Sent::Word(keys::word(p, velocity)))),
            );
        }
        Err(error) => s.error = Some(error),
    }
}

/// Sounds or stops a pad.
fn sound(s: &mut Session, pad: Pad, pressed: bool, at: Duration) {
    if pressed {
        let stopped = s.recorder.release_replaced(pad, at);
        send(s, stopped, 0, at);
    }
    let r = &mut s.recorder;
    let (result, velocity) = if pressed {
        let result = r.press(pad, at);
        (result, r.velocity())
    } else {
        (r.release(pad, at), 0)
    };
    send(s, result, velocity, at);
}

/// Moves the mouse of one window onto `target`, releasing the pad it left.
pub(super) fn point(s: &mut Session, from: Pointer, target: Option<Pad>) {
    let target = target.filter(|_| s.new_sound.is_none());
    let previous = std::mem::replace(&mut s.mouse[from as usize], target);
    if previous == target {
        return;
    }
    let at = s.clock.elapsed();
    if let Some(pad) = previous {
        sound(s, pad, false, at);
    }
    if let Some(pad) = target {
        sound(s, pad, true, at);
    }
}

/// The base the arrows move, the chords' in a chord mode, an octave up or down while it stays
/// a MIDI pitch.
fn octave_moved(s: &Session, up: bool) -> Option<u8> {
    let t = s.settings();
    let base = if t.mode.chord_notes().is_some() {
        t.chord_base
    } else {
        t.note_base
    };
    if up {
        base.checked_add(12).filter(|&p| p < 128)
    } else {
        base.checked_sub(12)
    }
}

/// ↑ / ↓ would move the pads an octave.
pub(super) fn octave_moves(s: &Session, up: bool) -> bool {
    octave_moved(s, up).is_some()
}

fn octave(s: &mut Session, up: bool) {
    let Some(moved) = octave_moved(s, up) else {
        return;
    };
    let t = s.settings_mut();
    if t.mode.chord_notes().is_some() {
        t.chord_base = moved;
    } else {
        t.note_base = moved;
    }
}

/// Leaves the playing container with its keys released; its instrument goes on.
pub(super) fn leave(s: &mut Session) {
    let at = s.clock.elapsed();
    let released = s.recorder.release_all(at);
    send(s, released, 0, at);
    s.mouse = [None; 2];
}

/// Free starts the clock now. Loop asks the audio thread's first click for one measure of
/// count-in, then the loop's first lap.
pub(super) fn arm(s: &mut Session, at: Duration) {
    if s.armed() {
        return;
    }
    match s.settings().range {
        Range::Free => s.recorder.start(at),
        Range::Loop { .. } => s.click.request(s.settings().tempo),
    }
}

/// Takes the loop origin from the metronome once it has started.
fn follow_click(s: &mut Session) {
    if let Some(origin) = s.click.origin()
        && !s.recorder.started()
    {
        s.recorder.start(origin.saturating_duration_since(s.clock));
    }
}

/// Moves what goes on with time alone: the count-in, the ended phrases and the CC1 sweep.
pub(super) fn advance(s: &mut Session) {
    follow_click(s);
    phrase::follow(s);
    // An ended phrase takes the sweep it was played under.
    capture::flush(s, false);
    super::sweep::follow(s, s.clock.elapsed());
}

/// Records anew with the same settings, the metronome silent.
fn renew(s: &mut Session) {
    s.click.stop();
    s.mouse = [None; 2];
    match Recorder::new(DIVISION, *s.settings()) {
        Ok(r) => s.recorder = r,
        Err(error) => s.error = Some(error),
    }
    super::kit::sync(s);
}

/// Releases the keys and hands what was played to the history: the phrases, and the takes
/// when something was recorded. `false` when the takes could not be committed.
pub(super) fn close(s: &mut Session, at: Duration) -> bool {
    let released = s.recorder.release_all(at);
    let recorded = s.recorder.recorded();
    send(s, released, 0, at);
    capture::flush(s, true);
    if !recorded {
        return true;
    }
    match capture::takes(s) {
        Ok(()) => true,
        Err(error) => {
            s.error = Some(error);
            false
        }
    }
}

/// Stop: commits what was recorded, then records anew.
pub(super) fn end(s: &mut Session, at: Duration) {
    if close(s, at) {
        renew(s);
    }
}

/// Drops the take and records anew; the keys played so far stay in the history.
fn discard(s: &mut Session, at: Duration) {
    let released = s.recorder.release_all(at);
    send(s, released, 0, at);
    capture::flush(s, true);
    renew(s);
}

/// Releases every held pad, the mouse's too.
pub(super) fn suspend(s: &mut Session) {
    let at = s.clock.elapsed();
    let held: Vec<Pad> = s.recorder.held_pads().collect();
    for pad in held {
        sound(s, pad, false, at);
    }
    s.mouse = [None; 2];
}

/// Window keys shared by every pane; `false` when the key is not one.
pub(super) fn window_key(s: &mut Session, key: Key, modifiers: Modifiers) -> bool {
    let ctrl = matches(modifiers, Modifiers::CTRL);
    let ctrl_shift = matches(modifiers, Modifiers::CTRL | Modifiers::SHIFT);
    // Simple reaches no other container and no Loop.
    if !s.full()
        && matches!(
            (key, ctrl, ctrl_shift),
            (Key::N, _, true) | (Key::E | Key::Enter, true, _)
        )
    {
        return false;
    }
    match key {
        Key::N if ctrl_shift => sounds::ask(s),
        Key::F1 | Key::Questionmark => super::help::summon(s),
        Key::F2 => super::random(s),
        // The Full view has no Macro rows.
        Key::F3 if !super::macros::toggle_all(s) => return false,
        Key::F3 => {}
        Key::Comma if ctrl => dock::toggle(s, Pane::Settings, false),
        Key::E if ctrl => phrase::toggle(s),
        Key::Enter if ctrl => phrase::keep(s),
        Key::Period if ctrl => dock::toggle(s, Pane::Piano, false),
        Key::J if ctrl => dock::toggle(s, Pane::History, true),
        Key::T if ctrl => super::browse(s, super::Browse::Patch),
        Key::X if ctrl => super::browse(s, super::Browse::Effect),
        Key::F6 if matches(modifiers, Modifiers::NONE) => s.dock.step(false),
        Key::F6 if matches(modifiers, Modifiers::SHIFT) => s.dock.step(true),
        Key::F6 if ctrl => s.dock.fold_focused(),
        Key::F6 if ctrl_shift => s.dock.find(),
        _ => {
            let hit = setup::shortcut(s, key, modifiers);
            s.handled |= hit;
            return hit;
        }
    }
    s.handled = true;
    true
}

/// The window keys alone, while every group is folded.
fn window_keys(s: &mut Session, events: &[egui::Event]) {
    for event in events {
        if let &egui::Event::Key {
            key,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } = event
        {
            window_key(s, key, modifiers);
        }
    }
}

/// Releases the pads the keys hold; a pad held by the mouse follows the mouse.
fn release_keys(s: &mut Session, at: Duration) {
    let keys: Vec<Pad> = s
        .recorder
        .held_pads()
        .filter(|p| !s.mouse.contains(&Some(*p)))
        .collect();
    for pad in keys {
        sound(s, pad, false, at);
    }
}

/// Takes egui's focus off every widget and keeps this frame's Tab from moving it: a focused
/// button is clicked by Space, which is the pads' key.
fn unfocus_widgets(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        m.move_focus(egui::FocusDirection::None);
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
}

/// Space is held for the pads of the window `host`: not for an open menu or the finder.
/// The open palette hides it from the panes by itself.
pub(super) fn space_held(ctx: &egui::Context, s: &Session, host: Host) -> bool {
    s.key_window == Some(host)
        && !egui::Popup::is_any_open(ctx)
        && !s.dock.finding()
        && ctx.input(|i| i.key_down(Key::Space) && matches(i.modifiers, Modifiers::NONE))
}

/// Reads this frame's keys of the window `host` into its focused pane. The pads the keys hold
/// are released when the window that holds them loses the focus, or its keys go to no pads.
pub(super) fn process(ctx: &egui::Context, s: &mut Session, host: Host) {
    // An open menu or the finder owns the keys.
    if egui::Popup::is_any_open(ctx) || s.dock.finding() {
        suspend(s);
        return;
    }
    let at = s.clock.elapsed();
    let focused = ctx.input(|i| {
        i.focused
            && !i
                .events
                .iter()
                .any(|e| matches!(e, egui::Event::WindowFocused(false)))
    });
    if !focused {
        if s.key_window == Some(host) {
            release_keys(s, at);
            s.key_window = None;
        }
        return;
    }
    s.dock.enter(host);
    let pane = s.dock.focused_in(host);
    let pads = matches!(
        pane,
        Some(Pane::Keyboard | Pane::Piano | Pane::Oscilloscope | Pane::Lissajous | Pane::Spectrum)
    )
    .then_some(host);
    // A key release goes to the focused pane, so keys held elsewhere would never be released.
    if s.key_window != pads {
        release_keys(s, at);
        s.key_window = pads;
    }
    if sounds::creation_keys(ctx, s) {
        return;
    }
    let events = ctx.input(|i| i.events.clone());
    match pane {
        Some(Pane::Settings) => return settings_window::keys(s, &events),
        Some(Pane::History) => return history_window::keys(ctx, s, &events),
        Some(
            Pane::Keyboard | Pane::Piano | Pane::Oscilloscope | Pane::Lissajous | Pane::Spectrum,
        ) => {}
        None => return window_keys(s, &events),
    }
    // The open palette's search field keeps its focus.
    if !command_palette::is_open(ctx) {
        unfocus_widgets(ctx);
    }
    'events: for event in events {
        if s.new_sound.is_some() {
            break;
        }
        let egui::Event::Key {
            key,
            physical_key,
            pressed,
            repeat,
            modifiers,
        } = event
        else {
            continue;
        };
        let plain = matches(modifiers, Modifiers::NONE);
        // Simple records no take.
        let full = s.full();
        'arm: {
            if !pressed || repeat {
                break 'arm;
            }
            match key {
                Key::Escape if matches(modifiers, Modifiers::SHIFT) && full => discard(s, at),
                // Unlike the editor's keyboard, Esc never closes: this window is the app.
                Key::Escape if s.armed() => end(s, at),
                Key::Space if plain && full => arm(s, at),
                Key::Space if plain => super::random(s),
                Key::Space if matches(modifiers, Modifiers::SHIFT) && s.armed() => end(s, at),
                Key::ArrowUp | Key::ArrowDown if plain && s.sound().kit.is_some() => {
                    super::kit::page(s, key == Key::ArrowUp)
                }
                Key::ArrowUp | Key::ArrowDown if plain => octave(s, key == Key::ArrowUp),
                Key::ArrowLeft | Key::ArrowRight if plain && full => {
                    let step = if key == Key::ArrowLeft { -1 } else { 1 };
                    setup::change(s, setup::Item::Sound, step, false);
                }
                _ if window_key(s, key, modifiers) => continue 'events,
                _ => break 'arm,
            }
            s.handled = true;
        }
        let r = &s.recorder;
        let Some(pad) = pads::pad(
            r.settings().mode,
            key,
            physical_key,
            pressed,
            |p| r.held(p),
            s.down,
        ) else {
            continue;
        };
        if pressed && (repeat || !plain) {
            continue;
        }
        sound(s, pad, pressed, at);
    }
}
