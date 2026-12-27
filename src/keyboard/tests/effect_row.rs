//! The row of the instrument and its effects: what it draws, and what the mouse asks of it.
use super::float::click_text;
use super::languages::{drawn, hovering, spot};
use super::*;
use crate::{
    catalog::drums::SURGE_ID, chain_settings::Settings as Patch, i18n::t, keyboard::view::View,
    resident_ipc::Open, workspace::tests::instrument,
};
use egui::{ColorImage, PointerButton::Primary, Rect};

/// The plugins with an image, each of its own size.
const SYNTH: &str = "org.example.synth";
const OTHER: &str = "org.example.other";
pub(super) const CHORUS: &str = "org.example.chorus";
pub(super) const DELAY: &str = "org.example.delay";
const SIZES: [(&str, [usize; 2]); 5] = [
    (SURGE_ID, [192, 120]),
    (SYNTH, [192, 96]),
    (OTHER, [192, 128]),
    (CHORUS, [128, 128]),
    (DELAY, [192, 72]),
];

pub(super) fn plugin(id: &str, preset: &str) -> PluginState {
    let mut state = instrument();
    state.plugin.id = id.into();
    state.plugin.name = format!("Plugin {id}");
    state.preset_name = Some(preset.into());
    state
}

/// `SYNTH` through the effects of `ids`, whose presets are `Bank/P0.fxp`, `Bank/P1.fxp`, ...
pub(super) fn chain(ids: &[&str]) -> Patch {
    let effect = |(i, id): (usize, &&str)| plugin(id, &format!("Bank/P{i}.fxp"));
    Patch {
        instrument: Some(plugin(SYNTH, "Lead")),
        effects: ids.iter().enumerate().map(effect).collect(),
        ..Patch::default()
    }
}

pub(super) fn provide(ctx: &egui::Context) {
    let png = |(id, size)| {
        let name = plugin_images::legacy_identity("CLAP", id);
        (name, ColorImage::filled(size, egui::Color32::BLUE))
    };
    let pngs = SIZES.map(png).into();
    plugin_images::provide(ctx, plugin_images::Images::new(pngs, b"[]"));
}

/// The Simple view playing `chain(ids)`, settled.
pub(super) fn playing(ids: &[&str]) -> (egui::Context, Session) {
    let (ctx, mut s) = open_simple();
    provide(&ctx);
    s.set_patch(0, chain(ids));
    settle(&ctx, &mut s);
    (ctx, s)
}

/// Draws until the row has scrolled where it was asked to.
pub(super) fn settle(ctx: &egui::Context, s: &mut Session) {
    for _ in 0..60 {
        run(ctx, s, vec![], true);
    }
}

/// The plugin images drawn, left to right, each with its tint and the part of it in view.
fn images(ctx: &egui::Context, output: &egui::FullOutput) -> Vec<(&'static str, Rect, bool)> {
    let known = SIZES.map(|(id, _)| (id, plugin_images::texture(ctx, "CLAP", id).unwrap().id()));
    let mut found: Vec<_> = (output.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Mesh(m) => {
                let (id, _) = known.iter().find(|(_, t)| *t == m.texture_id)?;
                let dark = m.vertices[0].color != egui::Color32::WHITE;
                Some((*id, m.calc_bounds(), dark))
            }
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    found
}

pub(super) fn shown(ctx: &egui::Context, s: &mut Session) -> Vec<(&'static str, Rect, bool)> {
    let output = run(ctx, s, vec![], true);
    images(ctx, &output)
}

fn ids(ctx: &egui::Context, s: &mut Session) -> Vec<&'static str> {
    shown(ctx, s).into_iter().map(|(id, ..)| id).collect()
}

/// Moves to `at`, then presses and lets go there.
fn click(ctx: &egui::Context, s: &mut Session, at: egui::Pos2) {
    run(ctx, s, pointer(at, None), true);
    run(ctx, s, pointer(at, Some(true)), true);
    run(ctx, s, pointer(at, Some(false)), true);
}

#[test]
fn images_stand_in_the_order_of_the_sound_above_the_led_and_the_macros() {
    let (ctx, mut s) = playing(&[CHORUS, DELAY]);
    let mut patch = super::macros::surge();
    patch.instrument.as_mut().unwrap().plugin.id = "org.surge-synth-team.surge-xt".into();
    for view in [View::Simple, View::Full] {
        s.view = view;
        let images = shown(&ctx, &mut s);
        let found: Vec<_> = images.iter().map(|(id, ..)| *id).collect();
        assert_eq!(found, [SYNTH, CHORUS, DELAY], "{view:?}");
        for ((_, rect, dark), size) in images.iter().zip([[144.0, 72.0], [72.0; 2], [192.0, 72.0]])
        {
            assert_eq!(
                rect.size(),
                egui::Vec2::from(size),
                "never enlarged or bent"
            );
            assert!(!dark);
        }
        let output = run(&ctx, &mut s, vec![], true);
        let texts = texts(&output);
        let at = |text: &str| texts.iter().find(|(t, _)| t == text).expect(text).1;
        let led = texts.iter().find(|(t, _)| t.ends_with("/ Lead")).unwrap().1;
        assert!(images[0].1.bottom() < led.top());
        // The names under the effects, without the bank and the extension.
        for (name, (_, image, _)) in ["P0", "P1"].iter().zip(&images[1..]) {
            let name = at(name);
            assert!(name.top() >= image.bottom() - 1.0 && name.bottom() < image.bottom() + 20.0);
            assert!((name.center().x - image.center().x).abs() < 1.0);
        }
        let one = s.pad_rect(Pad::Row { row: 3, column: 0 }).unwrap();
        assert!(at("P0").bottom() <= led.top() && led.bottom() <= one.top());
    }
    s.view = View::Simple;
    s.set_patch(0, patch);
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, vec![], true);
    let row = ctx.data(|d| d.get_temp::<Rect>(egui::Id::unique(("macro-row", 1))));
    let plus = spot(&ctx, &mut s, "+");
    assert!(plus.y < row.expect("the Macro row").top());
}

#[test]
fn the_next_frame_follows_a_changed_sound_effect_or_container() {
    let (ctx, mut s) = playing(&[CHORUS]);
    let mut patch = chain(&[CHORUS]);
    patch.instrument = Some(plugin(OTHER, "Pad"));
    s.set_patch(0, patch.clone());
    assert_eq!(ids(&ctx, &mut s), [OTHER, CHORUS]);
    patch.effects[0] = plugin(DELAY, "Echo");
    s.set_patch(0, patch);
    assert_eq!(ids(&ctx, &mut s), [OTHER, DELAY]);
    s.sounds.push(Sound::new("Second".into(), false, false));
    s.set_patch(1, chain(&[]));
    sounds::select(&mut s, 1);
    assert_eq!(ids(&ctx, &mut s), [SYNTH]);
}

#[test]
fn clicks_ask_for_a_browser_a_bypass_or_a_removal() {
    let (ctx, mut s) = playing(&[CHORUS, DELAY]);
    let at: Vec<_> = (shown(&ctx, &mut s).iter())
        .map(|(_, r, _)| r.center())
        .collect();
    click(&ctx, &mut s, at[0]);
    assert_eq!(s.take_browse(), Some(Open::Patch { track: 0 }));
    for slot in [0, 1] {
        click(&ctx, &mut s, at[slot + 1]);
        let slot = Some(slot);
        assert_eq!(s.take_browse(), Some(Open::Effect { track: 0, slot }));
    }
    click_text(&ctx, &mut s, "+", Primary);
    let slot = Some(2);
    assert_eq!(s.take_browse(), Some(Open::Effect { track: 0, slot }));
    assert_eq!(s.take_effect_edit(), None);
    for slot in [0, 1] {
        for (text, edit) in [
            (t("keyboard_effect_bypass"), EffectEdit::Bypass(slot)),
            ("−", EffectEdit::Remove(slot)),
        ] {
            // Over the image the pointer is on, alone.
            run(&ctx, &mut s, pointer(at[slot + 1], None), true);
            let texts = drawn(&ctx, &mut s);
            assert_eq!(texts.iter().filter(|t| *t == text).count(), 1);
            click_text(&ctx, &mut s, text, Primary);
            assert_eq!(s.take_effect_edit(), Some((0, edit)));
            assert_eq!(s.take_browse(), None, "the image under it is not clicked");
        }
    }
    assert!(words(&mut s).is_empty());
}

#[test]
fn a_bypassed_effect_is_dark_and_keeps_its_button_lit() {
    let (ctx, mut s) = playing(&[CHORUS, DELAY]);
    let bypass = t("keyboard_effect_bypass").to_owned();
    run(&ctx, &mut s, pointer(egui::pos2(1.0, 1.0), None), true);
    assert!(!drawn(&ctx, &mut s).contains(&bypass));
    let patch = s.edited(0, EffectEdit::Bypass(1)).unwrap();
    s.set_bypass(0, patch);
    let dark: Vec<_> = shown(&ctx, &mut s).iter().map(|(.., dark)| *dark).collect();
    assert_eq!(dark, [false, false, true]);
    assert!(drawn(&ctx, &mut s).contains(&bypass));
    click_text(&ctx, &mut s, &bypass, Primary);
    assert_eq!(s.take_effect_edit(), Some((0, EffectEdit::Bypass(1))));
}

#[test]
fn a_drag_moves_an_effect_where_it_is_let_go() {
    let (ctx, mut s) = playing(&[CHORUS, CHORUS, CHORUS]);
    let at: Vec<_> = (shown(&ctx, &mut s).iter().skip(1))
        .map(|(_, r, _)| r.center())
        .collect();
    let past = egui::vec2(30.0, 0.0);
    for (from, end, to) in [
        (0, at[2] + past, Some(2)),
        (0, at[1] + past, Some(1)),
        (2, at[0] - past, Some(0)),
        (1, at[1] + past, None),
    ] {
        run(&ctx, &mut s, pointer(at[from], None), true);
        run(&ctx, &mut s, pointer(at[from], Some(true)), true);
        run(&ctx, &mut s, pointer(at[from].lerp(end, 0.5), None), true);
        run(&ctx, &mut s, pointer(end, None), true);
        assert_eq!(s.take_effect_edit(), None, "still dragged");
        run(&ctx, &mut s, pointer(end, Some(false)), true);
        let edit = to.map(|to| (0, EffectEdit::Move { from, to }));
        assert_eq!(s.take_effect_edit(), edit);
        run(&ctx, &mut s, vec![], true);
        assert_eq!(s.take_effect_edit(), None, "asked once");
        assert_eq!(s.take_browse(), None, "a drag is no click");
    }
}

#[test]
fn a_plugin_without_an_image_has_its_name_in_the_slot() {
    let (ctx, mut s) = playing(&["org.example.plain"]);
    assert_eq!(ids(&ctx, &mut s), [SYNTH]);
    let texts = drawn(&ctx, &mut s);
    assert!(
        texts.contains(&"Plugin org.example.plain".into()),
        "{texts:?}"
    );
    assert!(texts.contains(&"P0".into()));
    let at = spot(&ctx, &mut s, "Plugin org.example.plain");
    click(&ctx, &mut s, at);
    let slot = Some(0);
    assert_eq!(s.take_browse(), Some(Open::Effect { track: 0, slot }));
}

#[test]
fn drums_take_no_effects_and_init_saw_none_yet() {
    let (ctx, mut s) = playing(&[]);
    s.sounds.push(Sound::new("Drums".into(), true, false));
    s.set_patch(1, chain(&[CHORUS]));
    sounds::select(&mut s, 1);
    run(&ctx, &mut s, vec![], true);
    assert!(ids(&ctx, &mut s).is_empty());
    let texts = drawn(&ctx, &mut s);
    assert!(!texts.contains(&"+".into()), "{texts:?}");
    let drums = texts.iter().filter(|t| *t == t_drums()).count();
    assert_eq!(drums, led_copies() + 1, "{texts:?}");

    let (ctx, mut s) = open_simple();
    provide(&ctx);
    assert_eq!(ids(&ctx, &mut s), [SURGE_ID], "Init Saw is Surge XT");
    let at = spot(&ctx, &mut s, "+");
    let tips = hovering(&ctx, &mut s, at);
    assert!(
        tips.iter()
            .any(|t| t == crate::i18n::t("error_effect_needs_patch"))
    );
    click(&ctx, &mut s, at);
    assert_eq!(s.take_browse(), None);
}

fn t_drums() -> &'static str {
    t("keyboard_led_drums")
}

/// The LED draws its text over two dim copies.
fn led_copies() -> usize {
    3
}

#[test]
fn eight_effects_scroll_and_leave_the_pads_alone() {
    let (ctx, mut s) = playing(&[]);
    let pads = |s: &Session| [Z, X].map(|p| s.pad_rect(p).unwrap());
    let before = pads(&s);
    s.set_patch(0, chain(&[CHORUS; 8]));
    settle(&ctx, &mut s);
    assert_eq!(pads(&s), before);
    // The effect just added is in view, with `+` for the next one.
    let window = Rect::from_min_size(egui::Pos2::ZERO, SIZE);
    let last = shown(&ctx, &mut s).last().unwrap().1;
    assert!(window.contains_rect(last), "{last:?}");
    assert!(window.contains(spot(&ctx, &mut s, "+")));
    // The wheel brings the instrument back.
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 3000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    };
    run(&ctx, &mut s, pointer(last.center(), None), true);
    run(&ctx, &mut s, vec![wheel], true);
    settle(&ctx, &mut s);
    let (first, at, _) = shown(&ctx, &mut s)[0];
    assert_eq!(first, SYNTH);
    assert!(window.contains_rect(at), "{at:?}");
}

#[test]
fn a_small_window_keeps_the_least_pads() {
    let (ctx, mut s) = playing(&[CHORUS]);
    let small = egui::vec2(SIZE.x, SIZE.y - 92.0);
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("test-window-size"), small));
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.pad_rect(Z).unwrap().size(), egui::vec2(46.0, 46.0));
}

#[test]
fn space_after_a_click_in_the_row_is_still_random() {
    let (ctx, mut s) = playing(&[CHORUS]);
    let effect = shown(&ctx, &mut s)[1].1.center();
    for text in [
        None,
        Some("+"),
        Some(t("keyboard_effect_bypass")),
        Some("−"),
    ] {
        run(&ctx, &mut s, pointer(effect, None), true);
        match text {
            None => click(&ctx, &mut s, effect),
            Some(text) => click_text(&ctx, &mut s, text, Primary),
        }
        s.take_browse();
        s.take_effect_edit();
        run(
            &ctx,
            &mut s,
            tap(Key::Space, Modifiers::NONE).to_vec(),
            true,
        );
        assert_eq!(s.take_random(), Some(0), "{text:?}");
        assert_eq!((s.take_browse(), s.take_effect_edit()), (None, None));
    }
}

#[test]
fn tooltips_name_the_plugin_and_its_whole_preset() {
    let (ctx, mut s) = playing(&[CHORUS]);
    let at = shown(&ctx, &mut s)[1].1.center();
    let tips = hovering(&ctx, &mut s, at);
    for text in [format!("Plugin {CHORUS}"), "Bank/P0.fxp".into()] {
        assert!(tips.contains(&text), "{text} in {tips:?}");
    }
    // From the image, whose tooltip is open, on to the button over it.
    let remove = spot(&ctx, &mut s, "−");
    let tips = hovering(&ctx, &mut s, remove);
    for text in [t("keyboard_effect_remove"), "Ctrl+X Delete"] {
        assert!(tips.contains(&text.into()), "{text} in {tips:?}");
    }
    for (text, keys) in [(t("keyboard_effect_bypass"), "Ctrl+X B"), ("+", "Ctrl+X A")] {
        let at = spot(&ctx, &mut s, text);
        assert!(hovering(&ctx, &mut s, at).contains(&keys.into()), "{keys}");
        // Back on the image, whose buttons show under the pointer alone.
        let image = shown(&ctx, &mut s)[1].1.center();
        run(&ctx, &mut s, pointer(image, None), true);
    }
    let at = shown(&ctx, &mut s)[0].1.center();
    assert!(hovering(&ctx, &mut s, at).contains(&"Ctrl+T".into()));
}
