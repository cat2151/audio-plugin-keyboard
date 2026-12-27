//! What the panes name: the plugin and patch the pads sound, and the mode they play.
use super::*;
use crate::{chain_settings::Settings as Patch, keyboard::view::View};

/// The LED's lit text in `rect`; each of its glowing copies has it.
fn lit(output: &egui::FullOutput, rect: egui::Rect) -> Vec<String> {
    let mut shown: Vec<String> = texts(output)
        .into_iter()
        .filter(|(_, r)| rect.contains_rect(*r))
        .map(|(t, _)| t)
        .filter(|t| t.contains(" / "))
        .collect();
    shown.dedup();
    shown
}

fn pane_rect(s: &Session, pane: Pane) -> egui::Rect {
    s.dock.tree.tiles.rect(s.dock.group(pane).unwrap()).unwrap()
}

fn dexed() -> Patch {
    let mut instrument = crate::workspace::tests::instrument();
    instrument.plugin.name = "Dexed".into();
    // As the catalog names a cartridge's program.
    instrument.preset_name = Some("Carts/rom1a.syx/10 E.PIANO 1".into());
    Patch {
        instrument: Some(instrument),
        ..Patch::default()
    }
}

#[test]
fn both_views_name_the_plugin_and_patch_on_the_led() {
    for view in [View::Simple, View::Full] {
        let (ctx, mut s) = open_simple();
        s.view = view;
        let output = run(&ctx, &mut s, vec![], true);
        let keyboard = pane_rect(&s, Pane::Keyboard);
        assert_eq!(lit(&output, keyboard), ["Surge XT / Init Saw"], "{view:?}");
        s.set_patch(0, dexed());
        let output = run(&ctx, &mut s, vec![], true);
        assert_eq!(lit(&output, keyboard), ["Dexed / E.PIANO 1"], "{view:?}");
        let shown: Vec<_> = texts(&output).into_iter().map(|(t, _)| t).collect();
        for button in ["browse", "Rnd: all"] {
            assert!(shown.iter().any(|t| t == button), "{button} in {view:?}");
        }
    }
}

#[test]
fn the_piano_names_what_the_keyboard_does() {
    let (ctx, mut s) = open_simple();
    s.set_patch(0, dexed());
    run(
        &ctx,
        &mut s,
        tap(Key::Period, Modifiers::CTRL).to_vec(),
        true,
    );
    run(&ctx, &mut s, vec![], true);
    let output = run(&ctx, &mut s, vec![], true);
    let piano = pane_rect(&s, Pane::Piano);
    assert_eq!(lit(&output, piano), ["Dexed / E.PIANO 1"]);
    let keyboard = pane_rect(&s, Pane::Keyboard);
    assert_eq!(lit(&output, keyboard), ["Dexed / E.PIANO 1"]);
}

#[test]
fn a_drum_container_is_named_drums() {
    let (ctx, mut s) = open();
    s.sounds[0].drums = true;
    let output = run(&ctx, &mut s, vec![], true);
    let shown: Vec<_> = texts(&output).into_iter().map(|(t, _)| t).collect();
    assert!(shown.iter().any(|t| t == "Drums"), "{shown:?}");
    assert!(
        !shown.iter().any(|t| t == "Surge XT / Init Saw"),
        "{shown:?}"
    );
}

#[test]
fn tab_steps_the_mode_shown_on_the_tab_key() {
    use crate::keyboard::window::tab_caption;
    let (ctx, mut s) = open_simple();
    // The caption is the text drawn under the `Tab` label, on the same key.
    let mode = |output: &egui::FullOutput| {
        let shown = texts(output);
        let key = shown
            .iter()
            .find(|(t, _)| t == "Tab")
            .expect("the Tab key")
            .1;
        shown
            .into_iter()
            .find(|(t, r)| t != "Tab" && r.left() < key.right() && r.top() > key.top())
            .map(|(t, _)| t)
    };
    let output = run(&ctx, &mut s, vec![], true);
    let before = mode(&output).expect("the mode");
    assert_eq!(before, tab_caption(s.settings().mode));
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    let output = run(&ctx, &mut s, vec![], true);
    let after = mode(&output).expect("the mode");
    assert_ne!(after, before);
    assert_eq!(after, tab_caption(s.settings().mode));
}

#[test]
fn a_catalog_display_shows_only_the_patch_name() {
    use crate::keyboard::panel::patch_name;
    for (display, name) in [
        (
            "ProgramData/Surge Synth Team/OB-Xf/Patches/FX/Wide Winds.fxp:o",
            "Wide Winds",
        ),
        (
            "Dexed_cart_1.0/Original Yamaha/rom1a.syx/10 E.PIANO 1",
            "E.PIANO 1",
        ),
        ("presets\\Pads\\Warm.vital", "Warm"),
        ("Factory/Dark Drone.floe-preset", "Dark Drone"),
        ("Bass 1", "Bass 1"),
        ("Pad v1.2", "Pad v1.2"),
    ] {
        assert_eq!(patch_name(display), name, "{display}");
    }
}
