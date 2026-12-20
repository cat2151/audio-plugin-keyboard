//! Containers: the new container dialog, and choosing another container with its own pads.
use super::*;
use crate::recording::drums;

fn new_container() -> Vec<egui::Event> {
    tap(Key::N, Modifiers::CTRL | Modifiers::SHIFT).to_vec()
}

/// Each word with the container it was played on.
fn sent(s: &mut Session) -> Vec<(usize, u32)> {
    s.take_words()
}

/// Ctrl+Shift+N, then `down` presses of ↓ and Enter.
fn create(ctx: &egui::Context, s: &mut Session, down: usize) {
    run(ctx, s, new_container(), true);
    for _ in 0..down {
        run(ctx, s, tap(Key::ArrowDown, Modifiers::NONE).to_vec(), true);
    }
    run(ctx, s, tap(Key::Enter, Modifiers::NONE).to_vec(), true);
}

#[test]
fn ctrl_shift_n_down_enter_creates_a_drum_container_whose_z_plays_the_kick() {
    let (ctx, mut s) = open();
    create(&ctx, &mut s, 1);
    assert_eq!(s.containers(), 2);
    assert_eq!(s.selected, 1);
    assert_eq!(s.sound().name, "Drums");
    assert!(s.settings().drums);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(sent(&mut s), [(1, word(drums::NOTES[0], 80))]);
    assert_eq!(drums::NOTES[0], 36);
    // The pads show the lanes.
    let output = run(&ctx, &mut s, vec![], true);
    let z = s.pad_rect(Z).unwrap();
    assert!(
        texts(&output)
            .iter()
            .any(|(t, at)| t == "Kick" && z.contains(at.center()))
    );
}

#[test]
fn enter_alone_creates_an_init_saw_numbered_after_the_first() {
    let (ctx, mut s) = open();
    create(&ctx, &mut s, 0);
    create(&ctx, &mut s, 1);
    create(&ctx, &mut s, 1);
    let names: Vec<_> = s.sounds.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Init Saw", "Init Saw 2", "Drums", "Drums 2"]);
    assert_eq!(s.selected, 3);
}

#[test]
fn arrows_switch_containers_and_each_gets_its_mode_and_base_back() {
    let (ctx, mut s) = open();
    // Container 0: triads an octave up.
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowUp, Modifiers::NONE).to_vec(),
        true,
    );
    let first = s.settings().voicing();
    assert_eq!((first.mode, first.chord_base), (Mode::Triad, 60));
    // Container 1 starts from what the pads played, then gets notes an octave down.
    create(&ctx, &mut s, 0);
    assert_eq!(s.settings().voicing(), first);
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::SHIFT).to_vec(), true);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowDown, Modifiers::NONE).to_vec(),
        true,
    );
    let second = s.settings().voicing();
    assert_eq!((second.mode, second.note_base), (Mode::Note, 48));
    sent(&mut s);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowLeft, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(s.selected, 0);
    assert_eq!(s.settings().voicing(), first);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    let c4_triad = [60, 64, 67];
    let on: Vec<_> = c4_triad.iter().map(|&p| (0, word(p, 80))).collect();
    assert_eq!(sent(&mut s)[..3], on);
    // → wraps from the last container to the first, so the left one comes back by →.
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowRight, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(s.selected, 1);
    assert_eq!(s.settings().voicing(), second);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowRight, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(s.selected, 0);
    // Ctrl+P steps forward, as → does; Ctrl+Shift+P opens the palette instead of stepping back.
    run(&ctx, &mut s, tap(Key::P, Modifiers::CTRL).to_vec(), true);
    assert_eq!(s.selected, 1);
    run(
        &ctx,
        &mut s,
        tap(Key::P, Modifiers::CTRL | Modifiers::SHIFT).to_vec(),
        true,
    );
    assert!(crate::command_palette::is_open(&ctx));
    assert_eq!(s.selected, 1);
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(!crate::command_palette::is_open(&ctx));
    assert_eq!(s.selected, 1);
}

#[test]
fn a_drum_container_plays_lanes_and_gives_the_melody_its_pads_back() {
    let (ctx, mut s) = open();
    create(&ctx, &mut s, 1);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowLeft, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(!s.settings().drums);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(sent(&mut s), [(0, word(60, 80))]);
}

#[test]
fn leaving_a_container_releases_its_held_keys_on_its_own_lane() {
    let (ctx, mut s) = open();
    create(&ctx, &mut s, 0);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    sent(&mut s);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowLeft, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(sent(&mut s), [(1, word(60, 0))]);
    assert_eq!(s.recorder.held_pads().count(), 0);
}

#[test]
fn one_container_does_not_switch() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowRight, Modifiers::NONE).to_vec(),
        true,
    );
    run(&ctx, &mut s, tap(Key::P, Modifiers::CTRL).to_vec(), true);
    assert_eq!((s.containers(), s.selected), (1, 0));
}

#[test]
fn the_dialog_owns_the_keys_until_esc_and_lists_the_three_kinds() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    sent(&mut s);
    // Opening it releases the held key.
    run(&ctx, &mut s, new_container(), true);
    assert_eq!(sent(&mut s), [(0, word(60, 0))]);
    let output = run(&ctx, &mut s, vec![], true);
    let shown: Vec<_> = texts(&output).into_iter().map(|(t, _)| t).collect();
    for label in [
        "Init Saw",
        "Drum",
        "Drum Kit",
        "Enter: Create",
        "Esc: Cancel",
    ] {
        assert!(shown.iter().any(|t| t == label), "{label} in {shown:?}");
    }
    // Keys neither play nor change the settings while it is open.
    run(&ctx, &mut s, vec![press(Key::Z), release(Key::Z)], true);
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    assert!(sent(&mut s).is_empty());
    assert_eq!(s.settings().mode, Mode::Note);
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(s.new_sound.is_none());
    assert_eq!(s.containers(), 1);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    // The velocity sweep goes on from the first press.
    let on: Vec<_> = sent(&mut s).iter().map(|&(c, w)| (c, w & !0x7f)).collect();
    assert_eq!(on, [(0, word(60, 0) | 0x0010_0000)]);
}
