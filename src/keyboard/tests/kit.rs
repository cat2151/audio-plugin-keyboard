//! Drum Kit containers: created from the player's default kit, played by their rows or
//! chromatically, and given another kit by the player's kit browser.
use super::*;
use crate::{
    drum_kit::Note,
    resident::tests::{applied, connected, plugin},
    resident_ipc::{Open, ToPlayer},
    workspace::tests::{instrument, kit},
};

/// Ctrl+Shift+N, ↓ ↓, Enter: asks for a Drum Kit container.
fn ask_for_a_kit(ctx: &egui::Context, s: &mut Session) {
    let new = tap(Key::N, Modifiers::CTRL | Modifiers::SHIFT).to_vec();
    run(ctx, s, new, true);
    for _ in 0..2 {
        run(ctx, s, tap(Key::ArrowDown, Modifiers::NONE).to_vec(), true);
    }
    run(ctx, s, tap(Key::Enter, Modifiers::NONE).to_vec(), true);
}

/// The pitches the words since the last call started, with their containers.
fn started(s: &mut Session) -> Vec<(usize, u8)> {
    (s.take_words().into_iter())
        .filter(|&(_, w)| w & 0xffff_0000 == 0x2090_0000 && w & 0x7f > 0)
        .map(|(c, w)| (c, ((w >> 8) & 0x7f) as u8))
        .collect()
}

/// Taps `k` and tells the pitches it started.
fn hit(ctx: &egui::Context, s: &mut Session, k: Key) -> Vec<(usize, u8)> {
    run(ctx, s, tap(k, Modifiers::NONE).to_vec(), true);
    started(s)
}

/// A kit of `notes`, each named after its number, with `rows` from the top.
fn numbered(notes: impl IntoIterator<Item = u8>, rows: Option<Vec<Option<u8>>>) -> Kit {
    Kit {
        layer: 1,
        muted: vec![],
        swing: Default::default(),
        notes: (notes.into_iter())
            .map(|note| Note {
                note,
                name: format!("Kit {note}"),
                velocity: 100,
            })
            .collect(),
        rows,
    }
}

/// The caption drawn on the `z` pad.
fn z_caption(ctx: &egui::Context, s: &mut Session) -> String {
    let output = run(ctx, s, vec![], true);
    let z = s.pad_rect(Z).unwrap();
    let below = |at: egui::Rect| z.contains(at.center()) && at.center().y > z.center().y;
    (texts(&output).into_iter())
        .find(|(_, at)| below(*at))
        .map(|(t, _)| t)
        .unwrap_or_default()
}

#[test]
fn drum_kit_asks_for_the_default_kit_and_its_container_waits_for_an_armed_take() {
    let (ctx, mut s) = open();
    ask_for_a_kit(&ctx, &mut s);
    assert!(s.new_sound.is_none());
    assert!(s.take_kit_request());
    assert!(!s.take_kit_request(), "asked once");
    assert_eq!(s.containers(), 1, "nothing until the kit is loaded");
    run(
        &ctx,
        &mut s,
        tap(Key::Space, Modifiers::NONE).to_vec(),
        true,
    );
    let mut loaded = Some((instrument(), kit()));
    s.add_kit(&mut loaded);
    assert!(loaded.is_some(), "kept for after the take");
    assert_eq!(s.containers(), 1);
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    s.add_kit(&mut loaded);
    assert!(loaded.is_none());
    assert_eq!((s.containers(), s.selected()), (2, 1));
    assert_eq!(s.sound().name, "Drum kit");
    assert!(s.settings().drums);
    // The rows from the bottom: 36, 38, 42 and an empty one.
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(1, 36)]);
    assert_eq!(hit(&ctx, &mut s, Key::C), [(1, 42)]);
    assert_eq!(hit(&ctx, &mut s, Key::V), []);
    assert_eq!(z_caption(&ctx, &mut s), "Kick");
    // The kit and its rows are saved and read back.
    let saved = s.saved_containers();
    let mut again = Session::new(|_| false);
    again.restore(Some(saved), Some(s.status()));
    assert_eq!(again.selected(), 1);
    run(&ctx, &mut again, vec![], true);
    assert_eq!(hit(&ctx, &mut again, Key::Z), [(1, 36)]);
}

#[test]
fn arrows_page_the_rows_and_tab_plays_the_kits_notes_chromatically() {
    let (ctx, mut s) = open();
    // Fifty rows from 30 at the bottom; the second page starts at 78.
    let rows = (30..80).rev().map(Some).collect();
    let notes = (30..80).filter(|n| n % 2 == 0);
    s.add_kit(&mut Some((instrument(), numbered(notes, Some(rows)))));
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(1, 30)]);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowUp, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(1, 78)]);
    assert_eq!(hit(&ctx, &mut s, Key::X), [(1, 79)]);
    assert_eq!(hit(&ctx, &mut s, Key::C), [], "past the last row");
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowUp, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(
        hit(&ctx, &mut s, Key::Z),
        [(1, 78)],
        "no page after the last"
    );
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowDown, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(1, 30)]);
    // Chromatic: from 36 up, the notes the kit lacks silent; ↑ moves an octave.
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    assert_eq!(s.settings().mode, Mode::Chromatic);
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(1, 36)]);
    assert_eq!(hit(&ctx, &mut s, Key::X), [], "37 is not in the kit");
    assert_eq!(z_caption(&ctx, &mut s), "Kit 36");
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowUp, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(1, 48)]);
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    assert_eq!(s.settings().mode, Mode::Note, "a kit has two modes");
    // Another container keeps no kit, nor its chromatic mode.
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowLeft, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(s.settings().mode, Mode::Note);
    assert!(!s.settings().drums);
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(0, 60)]);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowRight, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(s.settings().mode, Mode::Chromatic, "its mode comes back");
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(1, 48)], "and its octave");
}

#[test]
fn a_kit_chosen_in_the_players_kit_browser_plays_on_the_containers_rows() {
    let (ctx, mut s) = open();
    let rows = (30..80).rev().map(Some).collect();
    s.add_kit(&mut Some((instrument(), numbered(30..80, Some(rows)))));
    // F2 and Ctrl+T ask for no patch: a kit's instrument comes from the kit browser.
    run(&ctx, &mut s, tap(Key::F2, Modifiers::NONE).to_vec(), true);
    assert_eq!(s.take_random(), None);
    assert!(s.error.take().is_some());
    run(&ctx, &mut s, tap(Key::T, Modifiers::CTRL).to_vec(), true);
    let target = s.take_browse().unwrap();
    assert_eq!(
        target,
        Open::Kit {
            track: 1,
            layer: Some(1),
            song: 0,
            request: 1
        }
    );
    let (mut link, mut player) = connected(target);
    let mut other = numbered([30, 78, 79], None);
    other.notes[0].name = "Other kick".into();
    let _shared = player.select_kit(target, plugin(), b"other kit", Some(other));
    applied(&mut link, |target, slot, kit| {
        // As the app applies it, without the engine.
        let (container, patch, kit) = s.chosen_kit(target, slot, kit.unwrap())?;
        s.set_patch(container, patch);
        s.set_kit(container, kit);
        Ok(())
    });
    assert_eq!(player.receive(), ToPlayer::Applied(Ok(())));
    assert_eq!(s.patch(1).instrument.as_ref().unwrap().state, b"other kit");
    // The container's rows stay; the names are the new kit's.
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(1, 30)]);
    assert_eq!(z_caption(&ctx, &mut s), "Other kick");
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowUp, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(1, 78)]);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowDown, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(hit(&ctx, &mut s, Key::Z), [(1, 30)]);
    // A later browser is another request; the patch browser's selection is refused.
    run(&ctx, &mut s, tap(Key::T, Modifiers::CTRL).to_vec(), true);
    assert!(matches!(
        s.take_browse(),
        Some(Open::Kit { request: 2, .. })
    ));
    let patch = s.chosen(Open::Patch { track: 1 }, instrument());
    assert!(patch.is_err());
}
