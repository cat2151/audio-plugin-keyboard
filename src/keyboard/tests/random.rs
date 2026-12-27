//! Random patches (F2, `Rnd`, Space in the Simple view) and the drum container's rows, whose
//! patches are fixed.
use super::*;
use crate::{
    engine::layers::{LAYERS, route},
    keyboard::view::View,
    recording::drums::OUTPUT,
    resident_ipc::Open,
};

/// Ctrl+Shift+N, ↓, Enter: a drum container, selected.
fn create_drums(ctx: &egui::Context, s: &mut Session) {
    let new = tap(Key::N, Modifiers::CTRL | Modifiers::SHIFT).to_vec();
    run(ctx, s, new, true);
    run(ctx, s, tap(Key::ArrowDown, Modifiers::NONE).to_vec(), true);
    run(ctx, s, tap(Key::Enter, Modifiers::NONE).to_vec(), true);
}

#[test]
fn f2_and_rnd_ask_for_a_random_patch_of_the_selected_container() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, tap(Key::F2, Modifiers::NONE).to_vec(), true);
    assert_eq!(s.take_random(), Some(0));
    assert_eq!(s.take_random(), None, "asked once");
    assert_eq!(s.take_words(), [], "F2 sounds no pad");
    // `Rnd` sits right of the container menu, with its key in the tooltip.
    let output = run(&ctx, &mut s, vec![], true);
    let shown = texts(&output);
    let (_, rnd) = shown.iter().find(|(t, _)| t == "Rnd: all").expect("Rnd");
    let (_, container) = shown.iter().find(|(t, _)| t == "Init Saw").unwrap();
    assert!(rnd.left() > container.right());
    let at = rnd.center();
    run(&ctx, &mut s, pointer(at, Some(true)), true);
    run(&ctx, &mut s, pointer(at, Some(false)), true);
    assert_eq!(s.take_random(), Some(0));
}

#[test]
fn a_drum_container_refuses_random_and_browsed_patches() {
    let (ctx, mut s) = open();
    create_drums(&ctx, &mut s);
    for (k, modifiers) in [
        (Key::F2, Modifiers::NONE),
        (Key::T, Modifiers::CTRL),
        (Key::X, Modifiers::CTRL),
    ] {
        s.error = None;
        run(&ctx, &mut s, tap(k, modifiers).to_vec(), true);
        assert_eq!(s.take_random(), None);
        assert_eq!(s.take_browse(), None);
        assert_eq!(
            s.error.as_deref(),
            Some(crate::i18n::t(super::super::DRUM_PATCHES))
        );
    }
    // A selection that was asked for before cannot land on it either.
    let slot = crate::chain_settings::PluginState {
        reference: None,
        plugin: crate::host::PluginKey {
            format: "CLAP".into(),
            id: "synth".into(),
            name: "synth".into(),
            vendor: String::new(),
            bundle_path: "synth.clap".into(),
        },
        state: vec![1],
        preset_name: None,
        bypass: false,
    };
    let refused = s.chosen(Open::Patch { track: 1 }, slot);
    assert_eq!(
        refused.unwrap_err(),
        crate::i18n::t(super::super::DRUM_PATCHES)
    );
    // Space in the Simple view is refused as F2 is.
    s.view = View::Simple;
    s.error = None;
    run(
        &ctx,
        &mut s,
        tap(Key::Space, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(s.take_random(), None);
    assert_eq!(
        s.error.as_deref(),
        Some(crate::i18n::t(super::super::DRUM_PATCHES))
    );
}

#[test]
fn each_drum_rows_key_reaches_its_rows_chain_as_its_output_pitch() {
    let (ctx, mut s) = open();
    create_drums(&ctx, &mut s);
    let mut out = [0u32; 8];
    // The first pad of each row: Kick, Snare, Hi-Hat, Percussion.
    for (row, k) in [Key::Z, Key::A, Key::Q, Key::Num1].into_iter().enumerate() {
        run(&ctx, &mut s, vec![press(k)], true);
        let sent = s.take_words();
        let [(container, on)] = sent[..] else {
            panic!("{sent:?}");
        };
        assert_eq!(container, 1);
        let velocity = (on & 0x7f) as u8;
        assert!(velocity > 0);
        for layer in 0..LAYERS {
            let n = route(&[on], layer, &mut out);
            let heard: &[u32] = if layer == row {
                &[word(OUTPUT, velocity)]
            } else {
                &[]
            };
            assert_eq!(&out[..n], heard, "row {row} on layer {layer}");
        }
        run(&ctx, &mut s, vec![release(k)], true);
        let [(1, off)] = s.take_words()[..] else {
            panic!("no release");
        };
        assert_eq!(route(&[off], row, &mut out), 1);
        assert_eq!(out[0], word(OUTPUT, 0));
    }
}

#[test]
fn space_in_simple_asks_for_a_random_patch_while_the_held_pads_sound_on() {
    let (ctx, mut s) = open_simple();
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(words(&mut s), [word(60, 80)]);
    run(&ctx, &mut s, vec![press(Key::Space)], true);
    assert_eq!(s.take_random(), Some(0));
    // Held down, it arrives again as a repeat.
    run(&ctx, &mut s, vec![press(Key::Space)], true);
    assert_eq!(s.take_random(), None, "once a press");
    run(&ctx, &mut s, vec![release(Key::Space)], true);
    assert_eq!(s.take_random(), None);
    assert!(words(&mut s).is_empty(), "z neither stops nor sounds again");
    assert!(s.recorder.held(Z));
    run(&ctx, &mut s, vec![press(Key::X)], true);
    let sent = words(&mut s);
    assert_eq!(
        sent,
        [word(62, 86)],
        "the second step of the velocity sweep"
    );
}

#[test]
fn space_with_a_modifier_asks_for_no_random_patch() {
    let (ctx, mut s) = open_simple();
    for modifiers in [Modifiers::SHIFT, Modifiers::CTRL] {
        run(&ctx, &mut s, tap(Key::Space, modifiers).to_vec(), true);
        assert_eq!(s.take_random(), None, "{modifiers:?}");
    }
}

#[test]
fn space_in_full_records_and_asks_for_no_random_patch() {
    let (ctx, mut s) = open();
    run(
        &ctx,
        &mut s,
        tap(Key::Space, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(s.armed());
    assert_eq!(s.take_random(), None);
}

#[test]
fn space_after_tab_presses_no_button() {
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        let (ctx, mut s) = open_simple();
        for _ in 0..4 {
            let mode = s.settings().mode;
            run(&ctx, &mut s, tap(Key::Tab, modifiers).to_vec(), true);
            assert_ne!(s.settings().mode, mode, "Tab steps the mode");
            run(&ctx, &mut s, vec![], true);
            run(
                &ctx,
                &mut s,
                tap(Key::Space, Modifiers::NONE).to_vec(),
                true,
            );
            assert!(!egui::Popup::is_any_open(&ctx));
            run(&ctx, &mut s, vec![], true);
            assert_eq!(s.take_random(), Some(0));
            assert_eq!(s.take_browse(), None);
        }
    }
}

#[test]
fn space_after_tab_in_full_only_records() {
    // Each count of Tabs would leave the focus on another button.
    for tabs in 1..=9 {
        let (ctx, mut s) = open();
        for _ in 0..tabs {
            run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
            run(&ctx, &mut s, vec![], true);
        }
        run(
            &ctx,
            &mut s,
            tap(Key::Space, Modifiers::NONE).to_vec(),
            true,
        );
        run(&ctx, &mut s, vec![], true);
        assert!(!egui::Popup::is_any_open(&ctx), "{tabs} Tabs");
        assert!(s.armed(), "{tabs} Tabs");
        assert!(!s.phrase_loop, "{tabs} Tabs");
        assert_eq!(s.take_browse(), None, "{tabs} Tabs");
        assert_eq!(s.take_random(), None, "{tabs} Tabs");
    }
}

#[test]
fn a_button_focused_before_the_pads_got_the_keys_is_not_pressed_by_space() {
    let (ctx, mut s) = open_simple();
    let output = run(&ctx, &mut s, vec![], true);
    let (_, browse) = (texts(&output).into_iter())
        .find(|(t, _)| t == "browse")
        .unwrap();
    let button = ctx.viewport(|v| {
        let widgets = v.prev_pass.widgets.layers();
        let hit = (widgets.flat_map(|(_, w)| w))
            .filter(|w| w.sense.senses_click() && w.rect.contains(browse.center()))
            .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()));
        hit.unwrap().id
    });
    ctx.memory_mut(|m| m.request_focus(button));
    run(
        &ctx,
        &mut s,
        tap(Key::Space, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(s.take_browse(), None);
    assert_eq!(s.take_random(), Some(0));
    assert_eq!(ctx.memory(|m| m.focused()), None);
}

#[test]
fn the_palette_asks_once_and_shows_the_keys_of_the_view() {
    for (view, keys) in [(View::Simple, "Space / F2"), (View::Full, "F2")] {
        let (ctx, mut s) = open();
        s.view = view;
        let ctrl_shift_p = tap(Key::P, Modifiers::CTRL | Modifiers::SHIFT).to_vec();
        run(&ctx, &mut s, ctrl_shift_p, true);
        run(&ctx, &mut s, vec![egui::Event::Text("random".into())], true);
        let shown = texts(&run(&ctx, &mut s, vec![], true));
        assert!(shown.iter().any(|(t, _)| t == keys), "{keys} in {shown:?}");
        run(
            &ctx,
            &mut s,
            tap(Key::Enter, Modifiers::NONE).to_vec(),
            true,
        );
        assert_eq!(s.take_random(), None, "runs on the next frame");
        run(&ctx, &mut s, vec![], true);
        assert_eq!(s.take_random(), Some(0));
        run(&ctx, &mut s, vec![], true);
        assert_eq!(s.take_random(), None);
        assert!(!s.armed());
    }
}

#[test]
fn tab_still_moves_the_focus_in_the_dialog_and_leaves_the_palettes_search_focused() {
    let (ctx, mut s) = open();
    let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
    let focused = |ctx: &egui::Context| ctx.memory(|m| m.focused());
    run(&ctx, &mut s, tap(Key::N, ctrl_shift).to_vec(), true);
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    run(&ctx, &mut s, vec![], true);
    let first = focused(&ctx);
    assert!(first.is_some());
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    run(&ctx, &mut s, vec![], true);
    assert!(focused(&ctx).is_some() && focused(&ctx) != first);

    let (ctx, mut s) = open();
    run(&ctx, &mut s, tap(Key::P, ctrl_shift).to_vec(), true);
    run(&ctx, &mut s, vec![], true);
    let search = focused(&ctx);
    assert!(search.is_some());
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    run(&ctx, &mut s, vec![egui::Event::Text("rand".into())], true);
    assert_eq!(focused(&ctx), search);
    assert_eq!(crate::command_palette::query(&ctx), "rand");
}

#[test]
fn modes_that_play_chords_choose_from_the_chord_role_and_rnd_says_so() {
    use crate::catalog::Choice;
    for view in [View::Simple, View::Full] {
        let (ctx, mut s) = open();
        s.view = view;
        for _ in 0..Mode::ALL.len() {
            let mode = s.settings().mode;
            let (choice, label) = match mode {
                Mode::Note | Mode::Letters => (Choice::All, "Rnd: all"),
                _ => (Choice::Chord, "Rnd: chord"),
            };
            assert_eq!(s.random_choice(), choice, "{mode:?}");
            let shown = texts(&run(&ctx, &mut s, vec![], true));
            assert!(shown.iter().any(|(t, _)| t == label), "{mode:?}: {shown:?}");
            run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
        }
    }
}

#[test]
fn what_a_random_patch_waits_for_is_shown_over_the_pads_which_still_play() {
    for view in [View::Simple, View::Full] {
        let (ctx, mut s) = open();
        s.view = view;
        let text = "Surge XT を起動しています…";
        s.wait_for(Some(text.into()));
        let shown = texts(&run(&ctx, &mut s, vec![press(Key::Z)], true));
        let (_, at) = shown.iter().find(|(t, _)| t == text).expect("the overlay");
        let pads = s.pads.iter().map(|(_, r)| *r);
        assert!(
            pads.fold(egui::Rect::NOTHING, egui::Rect::union)
                .contains_rect(*at)
        );
        assert_eq!(words(&mut s), [word(60, 80)]);
        s.wait_for(None);
        let shown = texts(&run(&ctx, &mut s, vec![], true));
        assert!(shown.iter().all(|(t, _)| t != text));
    }
}

#[test]
fn the_hands_rest_once_the_phrase_they_played_has_ended() {
    let (ctx, mut s) = open_simple();
    assert!(s.resting());
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert!(!s.resting(), "a key is held");
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert!(!s.resting(), "the phrase may go on");
}

/// The app's Space in Seventh but for opening the instrument each patch plays.
#[test]
#[ignore = "requires cmrt's patch catalog, its Surge XT voicing table and the instruments"]
fn space_in_seventh_never_chooses_a_patch_known_to_play_one_note() {
    use crate::catalog::{Choice, choose, native_tests::loaded};
    use rand::{SeedableRng, rngs::StdRng};
    use std::collections::BTreeSet;
    let (catalog, _) = cmrt_tui_core::patch_catalog_cache::load()
        .unwrap()
        .into_parts();
    let mono: BTreeSet<_> = catalog
        .known_mono()
        .keys()
        .map(|&index| catalog.audio_patches()[index].reference.display.as_str())
        .collect();
    let candidates = loaded().candidates;
    let installed = candidates
        .iter()
        .filter(|c| mono.contains(c.display.as_str()));
    println!("{} installed patches play one note", installed.count());

    let (ctx, mut s) = open_simple();
    while s.settings().mode != Mode::Seventh {
        run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    }
    let mut rng = StdRng::seed_from_u64(6);
    let mut playing: Option<String> = None;
    let (mut hits, mut distinct) = (vec![], BTreeSet::new());
    for _ in 0..1000 {
        run(
            &ctx,
            &mut s,
            tap(Key::Space, Modifiers::NONE).to_vec(),
            true,
        );
        assert_eq!(s.take_random(), Some(0));
        assert_eq!(s.random_choice(), Choice::Chord);
        let chosen = choose(&candidates, s.random_choice(), playing.as_deref(), &mut rng).unwrap();
        if mono.contains(chosen.display.as_str()) {
            hits.push(chosen.display.clone());
        }
        distinct.insert(chosen.display.clone());
        playing = Some(chosen.display.clone());
    }
    println!("{} distinct patches in 1000 presses", distinct.len());
    assert!(hits.is_empty(), "{} hits: {hits:?}", hits.len());
}
