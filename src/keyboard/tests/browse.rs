//! The player's browsers: the keys that ask for them, where a selection goes, and the LED.
use super::*;
use crate::{chain_settings::PluginState, host::PluginKey, resident_ipc::Open};

fn slot(id: &str, preset: &str) -> PluginState {
    PluginState {
        reference: None,
        plugin: PluginKey {
            format: "CLAP".into(),
            id: id.into(),
            name: id.into(),
            vendor: "Vendor".into(),
            bundle_path: format!("{id}.clap"),
        },
        state: vec![1],
        preset_name: Some(preset.into()),
        bypass: false,
    }
}

#[test]
fn ctrl_t_asks_for_the_browser_of_the_selected_container() {
    let (ctx, mut s) = open();
    run(&ctx, &mut s, tap(Key::T, Modifiers::CTRL).to_vec(), true);
    assert_eq!(s.take_browse(), Some(Open::Patch { track: 0 }));
    assert_eq!(s.take_browse(), None, "asked once");
    assert_eq!(s.take_words(), [], "the keys sound no pad");
    run(
        &ctx,
        &mut s,
        tap(Key::N, Modifiers::CTRL | Modifiers::SHIFT).to_vec(),
        true,
    );
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    run(&ctx, &mut s, tap(Key::T, Modifiers::CTRL).to_vec(), true);
    assert_eq!(s.take_browse(), Some(Open::Patch { track: 1 }));
}

#[test]
fn a_patch_replaces_the_instrument_and_an_effect_joins_after_it() {
    let (_, mut s) = open();
    let effect = Open::Effect {
        track: 0,
        slot: None,
    };
    // Init Saw is the default instrument, which no state can return to.
    let refused = s.chosen(effect, slot("fx.delay", "Echo"));
    assert!(refused.is_err());
    let (container, patch) = s
        .chosen(Open::Patch { track: 0 }, slot("synth", "Bass 1"))
        .unwrap();
    assert_eq!(container, 0);
    assert_eq!(patch.label(), "Bass 1");
    assert_eq!(
        s.patch(0).label(),
        "Surge XT / Init Saw",
        "kept until it plays"
    );
    s.set_patch(0, patch);
    let (_, patch) = s.chosen(effect, slot("fx.delay", "Echo")).unwrap();
    assert_eq!(patch.effects.len(), 1);
    s.set_patch(0, patch);
    // The last effect is the one replaced.
    let (_, patch) = s.chosen(effect, slot("fx.reverb", "Hall")).unwrap();
    assert_eq!(patch.effects.len(), 1);
    assert_eq!(patch.effects[0].preset_name.as_deref(), Some("Hall"));
    assert_eq!(patch.label(), "Bass 1");
    let gone = s.chosen(Open::Patch { track: 5 }, slot("synth", "Pad"));
    assert!(gone.is_err());
}

#[test]
fn another_preset_of_the_same_plugin_joins_after_the_first() {
    let (_, mut s) = open();
    let mut add = |target, preset| {
        let id = if matches!(target, Open::Patch { .. }) {
            "synth"
        } else {
            "fx.multi"
        };
        let (container, patch) = s.chosen(target, slot(id, preset)).unwrap();
        s.set_patch(container, patch);
        s.patch(0)
            .effects
            .iter()
            .map(|e| e.preset_name.clone().unwrap())
            .collect::<Vec<_>>()
    };
    let at = |slot| Open::Effect {
        track: 0,
        slot: Some(slot),
    };
    add(Open::Patch { track: 0 }, "Bass 1");
    assert_eq!(add(at(0), "Chorus"), ["Chorus"]);
    assert_eq!(add(at(1), "Delay"), ["Chorus", "Delay"]);
    assert_eq!(add(at(0), "Reverb"), ["Reverb", "Delay"]);
    // Past the end there is no slot.
    assert!(s.chosen(at(3), slot("fx.multi", "Phaser")).is_err());
}

#[test]
fn the_led_shows_the_patch_and_its_button_asks_for_the_browser() {
    let (ctx, mut s) = open();
    let (_, patch) = s
        .chosen(Open::Patch { track: 0 }, slot("synth", "Bass 1"))
        .unwrap();
    s.set_patch(0, patch);
    let draw = |ctx: &egui::Context, s: &mut Session, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
                ..Default::default()
            },
            |ui| {
                ui.horizontal(|ui| panel::controls(ui, s));
            },
        );
        output.textures_delta.clear();
        output
    };
    draw(&ctx, &mut s, vec![]);
    let output = draw(&ctx, &mut s, vec![]);
    let led = output
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.fill == egui::Color32::from_rgb(0x1a, 0x06, 0x04) => {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("the LED");
    assert_eq!(led.size(), panel::LED_SIZE);
    let lit = output.shapes.iter().any(|c| match &c.shape {
        egui::Shape::Text(t) => {
            t.galley.text() == "synth / Bass 1"
                && t.fallback_color == egui::Color32::from_rgb(0xff, 0x40, 0x20)
                && led.contains(t.visual_bounding_rect().center())
        }
        _ => false,
    });
    assert!(lit, "the patch name is lit on the LED");
    let shown = texts(&output);
    let at = |name: &str| shown.iter().find(|(t, _)| t == name).unwrap().1.center();
    assert!(at("browse").x > led.right());
    draw(&ctx, &mut s, pointer(at("browse"), Some(true)));
    draw(&ctx, &mut s, pointer(at("browse"), Some(false)));
    assert_eq!(s.take_browse(), Some(Open::Patch { track: 0 }));
}
