//! The errors shown in red on the keyboard pane, in Japanese and in English.
use super::history::{keys, opened, plain};
use super::languages::speaks_both;
use super::layout_file::red_lines;
use super::*;
use crate::{
    chain_settings::PluginState,
    history::{self, Entry, Kind},
    host::PluginKey,
    i18n::with_language,
    resident_ipc::Open,
    smf::model::Event,
    workspace::tests::scratch,
};

/// A history whose only entry starts a bar late, so that its first measure holds no note.
fn late(language: &str) -> std::path::PathBuf {
    let dir = scratch(&format!("error-languages-{language}"));
    let path = history::day_path(&dir, "2026-12-09");
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(history::pins_path(&dir));
    let note = |tick, status, velocity| Event {
        tick,
        delta: 0,
        status,
        meta_type: 0,
        data: vec![60, velocity],
    };
    let entry = Entry {
        kind: Kind::Phrase,
        container: "Init Saw".into(),
        patch: Default::default(),
        tempo: 500_000,
        length: 2400,
        events: vec![note(1920, 0x90, 100), note(2400, 0x80, 0)],
    };
    history::append(&path, &entry).unwrap();
    dir
}

fn effect() -> PluginState {
    PluginState {
        reference: None,
        plugin: PluginKey {
            format: "CLAP".into(),
            id: "fx.delay".into(),
            name: "Delay".into(),
            vendor: "Vendor".into(),
            bundle_path: "fx.delay.clap".into(),
        },
        state: vec![1],
        preset_name: Some("Echo".into()),
        bypass: false,
    }
}

/// The red lines after each of three errors: the history row with an empty first measure made
/// the Loop, an effect for Init Saw as the player's browser would choose it, and the patch
/// browser asked for on a Drum container.
fn errors(language: &str) -> Vec<String> {
    let (ctx, mut s, window) = opened(&late(language));
    keys(&window, &mut s, &[plain(Key::Enter)]);
    let mut all = red_lines(&ctx, &mut s);
    let target = Open::Effect {
        track: 0,
        slot: None,
    };
    let refused = s.chosen(target, effect()).unwrap_err();
    s.fail(refused);
    all.extend(red_lines(&ctx, &mut s));
    let new = tap(Key::N, Modifiers::CTRL | Modifiers::SHIFT).to_vec();
    run(&ctx, &mut s, new, true);
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowDown, Modifiers::NONE).to_vec(),
        true,
    );
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(s.settings().drums, "a Drum container");
    run(&ctx, &mut s, tap(Key::T, Modifiers::CTRL).to_vec(), true);
    all.extend(red_lines(&ctx, &mut s));
    all
}

#[test]
fn errors_speak_both_languages() {
    let ja = errors("ja");
    let en = with_language("en", || errors("en"));
    speaks_both(
        &ja,
        &en,
        &[
            "error_recording_empty",
            "error_effect_needs_patch",
            "error_drum_patches",
        ],
    );
}
