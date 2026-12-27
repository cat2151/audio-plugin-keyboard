//! The changes of the effects asked for on the session, made by the whole app but its window.
use super::*;
use audio_plugin_keyboard::{
    chain::default_instrument, chain_settings::Settings, host::PluginKey, keyboard::EffectEdit,
    native_library, workspace,
};
use cmrt_core::AudioEffectCatalog;

#[path = "../surge_effect.rs"]
mod surge_effect;

/// The app's frame after `edit` was asked for; the presets of the effects then, with `-`
/// before a bypassed one.
fn edited(keyboard: &mut Keyboard, ctx: &egui::Context, edit: EffectEdit) -> Vec<String> {
    keyboard.session.edit_effects(edit);
    let started = std::time::Instant::now();
    let output = ctx.run_ui(egui::RawInput::default(), |ui| keyboard.frame(ui));
    println!("{edit:?} took {:.0?}", started.elapsed());
    drop(output);
    names(keyboard.session.patch(0))
}

fn names(patch: &Settings) -> Vec<String> {
    let name = |e: &PluginState| {
        let off = if e.bypass { "-" } else { "" };
        format!("{off}{}", e.preset_name.as_deref().unwrap())
    };
    patch.effects.iter().map(name).collect()
}

#[test]
#[ignore = "requires installed Surge XT, Surge XT Effects and the default audio output; silent"]
fn effects_are_bypassed_moved_and_removed_in_the_playing_chain_and_the_saved_file() {
    // The bin's tests see the library without its test catalog; `main` would choose.
    let _ = i18n::initialize(&["--lang".into(), "ja".into()]);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let _library = native_library::load_at(&root.join("target/native-test")).unwrap();
    let dir = root.join("target/unit-test/effects-app");
    std::fs::create_dir_all(&dir).unwrap();
    let catalog = AudioEffectCatalog::discover();
    let chorus = surge_effect::preset(&catalog, "Chorus/Fat.srgfx", 48_000);
    let reverb = surge_effect::preset(&catalog, "Reverb 1/Cathedral 1.srgfx", 48_000);
    // Any state of the instrument will do: Surge XT opens as it is with one it cannot read.
    let instrument = PluginState {
        plugin: default_instrument().unwrap(),
        state: vec![0],
        ..chorus.clone()
    };
    let mut session = Session::new(|_| false);
    session.set_patch(
        0,
        Settings {
            instrument: Some(instrument),
            effects: vec![chorus, reverb],
            ..Settings::default()
        },
    );
    let mut app = Keyboard::start(session, dir.clone());
    let ctx = egui::Context::default();
    assert!(app.lanes[0] == Lane::Open(0), "the chain did not open");
    assert_eq!(
        edited(&mut app, &ctx, EffectEdit::Bypass(1)),
        ["Chorus/Fat", "-Reverb 1/Cathedral 1"]
    );
    // Out of the chain nothing changes.
    assert_eq!(
        edited(&mut app, &ctx, EffectEdit::Remove(2)),
        ["Chorus/Fat", "-Reverb 1/Cathedral 1"]
    );
    assert_eq!(
        edited(&mut app, &ctx, EffectEdit::Move { from: 1, to: 0 }),
        ["-Reverb 1/Cathedral 1", "Chorus/Fat"]
    );
    assert_eq!(
        edited(&mut app, &ctx, EffectEdit::Remove(1)),
        ["-Reverb 1/Cathedral 1"]
    );
    app.autosave.follow(&mut app.session, true);
    let saved = workspace::read_containers(&workspace::containers_path(&dir)).unwrap();
    assert_eq!(names(&saved[0].patch), ["-Reverb 1/Cathedral 1"]);
    // The chain has one effect left, and still takes its bypass.
    assert_eq!(
        edited(&mut app, &ctx, EffectEdit::Bypass(0)),
        ["Reverb 1/Cathedral 1"]
    );
    // What cannot be played is not kept.
    app.engine = None;
    assert_eq!(
        edited(&mut app, &ctx, EffectEdit::Remove(0)),
        ["Reverb 1/Cathedral 1"]
    );
}
