//! Two effects of the same plugin in one chain: each keeps its own state and its own bypass.
use crate::{
    chain::Chain,
    chain_settings::{PluginState, Settings},
    host::PluginKey,
    native_test::native,
    sound_test::{RATE, bass, peak, render_ringing, similarity},
};
use cmrt_core::AudioEffectCatalog;

#[path = "surge_effect.rs"]
pub mod surge_effect;

/// How long the chain rings after the note, long enough to tell a reverb from its absence.
const RING: u32 = 3;
/// A frame above this still sounds.
const AUDIBLE: f32 = 0.001;
/// Two renders of one chain correlate above this, and those of chains that differ by an effect
/// below it.
const SAME: f64 = 0.9;

/// Seconds from the release of the note to the last audible frame.
fn tail(frames: &[[f32; 2]]) -> f32 {
    let last = frames
        .iter()
        .rposition(|f| f[0].abs().max(f[1].abs()) > AUDIBLE)
        .unwrap_or(0);
    (last as f32 / RATE as f32 - 1.0).max(0.0)
}

#[test]
#[ignore = "requires installed Surge XT and Surge XT Effects; renders offline"]
fn two_effects_of_one_plugin_both_sound_and_bypass_alone() {
    native(two_effects_of_one_plugin);
}

fn two_effects_of_one_plugin() {
    let catalog = AudioEffectCatalog::discover();
    let chorus = surge_effect::preset(&catalog, "Chorus/Fat.srgfx", RATE);
    let reverb = surge_effect::preset(&catalog, "Reverb 1/Cathedral 1.srgfx", RATE);
    assert_eq!(chorus.plugin, reverb.plugin);
    assert_ne!(chorus.state, reverb.state);
    let (plugin, state) = bass();
    let settings = |effects: &[&PluginState]| Settings {
        instrument: Some(PluginState {
            reference: None,
            plugin: plugin.clone(),
            state: state.clone(),
            preset_name: Some("Bass 1".into()),
            bypass: false,
        }),
        effects: effects.iter().map(|&e| e.clone()).collect(),
        ..Settings::default()
    };
    let bypassed = |first: bool, second: bool| {
        let mut both = settings(&[&chorus, &reverb]);
        both.effects[0].bypass = first;
        both.effects[1].bypass = second;
        both
    };
    let sound = |settings: &Settings| render_ringing(&Chain::open(RATE, settings).unwrap(), RING);
    // The bypass is switched on a chain that opened with both effects on.
    let switched = |settings: &Settings| {
        let chain = Chain::open(RATE, &bypassed(false, false)).unwrap();
        chain.set_bypass(settings).unwrap();
        render_ringing(&chain, RING)
    };
    // Choosing another preset for the second slot loads its state in place.
    let reloaded = {
        let chain = Chain::open(RATE, &settings(&[&chorus, &chorus])).unwrap();
        let chain = chain.reload(RATE, &settings(&[&chorus, &reverb])).unwrap();
        render_ringing(&chain, RING)
    };
    let dry = sound(&settings(&[]));
    let only_chorus = sound(&settings(&[&chorus]));
    let only_reverb = sound(&settings(&[&reverb]));
    let both = sound(&settings(&[&chorus, &reverb]));
    let reversed = sound(&settings(&[&reverb, &chorus]));
    let first_off = switched(&bypassed(true, false));
    let second_off = switched(&bypassed(false, true));
    let all_off = switched(&bypassed(true, true));
    let alike = |name: &str, a: &[[f32; 2]], b: &[[f32; 2]]| {
        let r = similarity(a, b);
        println!(
            "{name}: r = {r:.3}, tails {:.2} / {:.2} s",
            tail(a),
            tail(b)
        );
        assert!(r > SAME, "{name} differ: {r}");
        assert!((tail(a) - tail(b)).abs() < 0.5, "{name} ring differently");
    };
    let unlike = |name: &str, a: &[[f32; 2]], b: &[[f32; 2]]| {
        let r = similarity(a, b);
        println!(
            "{name}: r = {r:.3}, tails {:.2} / {:.2} s",
            tail(a),
            tail(b)
        );
        assert!(r < SAME, "{name} sound the same: {r}");
    };
    println!(
        "peaks: both {:.3}, reversed {:.3}; reversed against both r = {:.3}",
        peak(&both),
        peak(&reversed),
        similarity(&both, &reversed)
    );
    assert!(peak(&both) > 0.01 && peak(&reversed) > 0.01);
    for (order, both) in [("both", &both), ("reversed", &reversed)] {
        unlike(&format!("{order} and dry"), both, &dry);
        unlike(&format!("{order} and chorus"), both, &only_chorus);
        unlike(&format!("{order} and reverb"), both, &only_reverb);
        assert!(
            tail(both) > tail(&only_chorus) + 1.0,
            "{order} lost the reverb"
        );
    }
    unlike("chorus and reverb", &only_chorus, &only_reverb);
    alike("1st off and reverb", &first_off, &only_reverb);
    alike("2nd off and chorus", &second_off, &only_chorus);
    alike("all off and dry", &all_off, &dry);
    alike("reloaded and both", &reloaded, &both);
}
