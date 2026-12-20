//! JC303 played key by key, without an audio device: cat-plugin-player ADR 0044.
use super::keys::word;
use crate::{
    chain::Chain,
    chain_settings::{PluginState, Settings},
    host::PluginKey,
    native_test::native,
    plugin_module::open_chain,
    sound_test::{RATE, peak},
};
use std::path::PathBuf;

/// 10 ms.
const BLOCK: usize = 480;
const BLOCKS_PER_SECOND: usize = 100;
const NOTE_OFF_BLOCK: usize = 40;
/// 400 ms after the Note Off.
const RELEASED_BLOCK: usize = 80;

#[test]
#[ignore = "requires installed JC303 CLAP and its factory presets"]
fn an_opened_jc303_is_silent_until_played_and_plays_every_key() {
    native(|| check(&open_chain(RATE, &spicy_devil()).unwrap()));
}

#[test]
#[ignore = "requires installed JC303 CLAP and its factory presets"]
fn a_reloaded_jc303_is_silent_until_played_and_plays_every_key() {
    native(|| {
        let settings = spicy_devil();
        let chain = open_chain(RATE, &settings).unwrap();
        check(&chain.reload(RATE, &settings).unwrap());
    });
}

/// The factory preset, as the player's catalog prepares it.
fn spicy_devil() -> Settings {
    let root = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let bundle = root("CommonProgramFiles").join("CLAP/JC303.clap");
    let preset =
        root("USERPROFILE").join("Documents/midilab/JC303/presets/factory/spicy_devil.json");
    let plugin = PluginKey {
        format: "CLAP".into(),
        id: "co.midilab.JC303".into(),
        name: "JC303".into(),
        vendor: "midilab".into(),
        bundle_path: bundle.to_string_lossy().into(),
    };
    let state = cmrt_patches::prepare_catalog_clap_patch_state(&plugin.id, &bundle, &preset)
        .expect("the state of spicy_devil");
    Settings {
        instrument: Some(PluginState {
            reference: None,
            plugin,
            state,
            preset_name: None,
            bypass: false,
        }),
        ..Settings::default()
    }
}

/// One second without keys, then five keys of one second each.
fn check(chain: &Chain) {
    let idle = peak(&second(chain, None));
    println!("no key: peak {idle:.4}");
    let keys = [48, 60, 64, 67, 72].map(|pitch| {
        let frames = second(chain, Some(pitch));
        let (played, released) = (peak(&frames), peak(&frames[RELEASED_BLOCK * BLOCK..]));
        println!("key {pitch}: peak {played:.4}, after the release {released:.4}");
        (pitch, played, released)
    });
    assert!(idle < 0.001, "sounds before any key: peak {idle}");
    for (pitch, played, released) in keys {
        assert!(played > 0.1, "key {pitch} stays silent: peak {played}");
        assert!(released < 0.01, "key {pitch} sounds on: peak {released}");
    }
}

/// The next second of `chain`, with `pitch` held for its first 400 ms.
fn second(chain: &Chain, pitch: Option<u8>) -> Vec<[f32; 2]> {
    // SAFETY: only this thread renders, and the chain outlives the reference.
    let mut processor = unsafe { chain.audio_ref() };
    let mut samples = vec![0.0f32; BLOCK * 2];
    let mut frames = Vec::with_capacity(RATE as usize);
    for block in 0..BLOCKS_PER_SECOND {
        let event = match (pitch, block) {
            (Some(pitch), 0) => Some(word(pitch, 100)),
            (Some(pitch), NOTE_OFF_BLOCK) => Some(word(pitch, 0)),
            _ => None,
        };
        assert!(processor.process(event.as_slice(), &mut samples, 2));
        frames.extend(samples.as_chunks::<2>().0);
        chain.pump();
    }
    frames
}
