use super::*;
use rand::{SeedableRng, rngs::StdRng};
use std::path::Path;

fn candidate(display: &str, bundle: &Path, path: &Path) -> Candidate {
    Candidate {
        plugin_id: "org.surge-synth-team.surge-xt".into(),
        plugin_name: "Surge XT".into(),
        display: display.into(),
        normalized_display: display.into(),
        selector_category: None,
        role: PatchRole::Etc,
        path: path.into(),
        bundle_path: bundle.into(),
    }
}

/// An empty directory of its own under target/, for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/unit-test")
        .join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn patch_of(plugin_id: &str, display: &str) -> Candidate {
    let none = Path::new("unused");
    Candidate {
        plugin_id: plugin_id.into(),
        ..candidate(display, none, none)
    }
}

#[test]
fn every_candidate_of_one_plugin_is_chosen_about_equally_often() {
    let all: Vec<_> = (0..4)
        .map(|i| patch_of("surge", &format!("patch {i}")))
        .collect();
    let mut rng = StdRng::seed_from_u64(12);
    let mut counts = [0usize; 4];
    for _ in 0..1000 {
        let chosen = choose(&all, Choice::All, None, &mut rng).unwrap();
        counts[all
            .iter()
            .position(|c| c.display == chosen.display)
            .unwrap()] += 1;
    }
    // Chi-square with 3 degrees of freedom: 11.34 is its 1% point.
    let expected = 250.0;
    let chi2: f64 = counts
        .iter()
        .map(|&c| (c as f64 - expected).powi(2) / expected)
        .sum();
    println!("counts {counts:?}, chi-square {chi2:.2}");
    assert!(chi2 < 11.34, "biased: {counts:?}");
}

#[test]
fn every_plugin_is_chosen_about_equally_often_whatever_its_patch_count() {
    let mut all = vec![patch_of("a", "a 0"), patch_of("b", "b 0")];
    // Interleaved, so the order of the candidates does not group the plugins.
    for i in 0..1000 {
        all.insert(i % all.len(), patch_of("dexed", &format!("dexed {i}")));
    }
    assert_eq!(plugins(&all).len(), 3);
    let mut rng = StdRng::seed_from_u64(12);
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for _ in 0..3000 {
        let chosen = choose(&all, Choice::All, None, &mut rng).unwrap();
        *counts.entry(chosen.plugin_id.clone()).or_default() += 1;
    }
    println!("counts {counts:?}");
    assert_eq!(counts.len(), 3);
    for (plugin, &count) in &counts {
        assert!((800..=1200).contains(&count), "{plugin}: {count}");
    }
}

#[test]
fn pads_that_play_chords_choose_from_the_chord_role_of_the_plugins_that_have_it() {
    let mut all = vec![
        patch_of("a", "Pads/Warm Pad.fxp"),
        patch_of("a", "Leads/Mono Lead.fxp"),
        patch_of("a", "Keys/Grand Piano.fxp"),
        patch_of("b", "Basses/Sub Bass.fxp"),
        patch_of("b", "Drums/Kick 1.fxp"),
        patch_of("c", "Strings/Slow Strings.fxp"),
    ];
    classify(&mut all);
    let mut rng = StdRng::seed_from_u64(12);
    let mut chosen = |choice| {
        (0..300)
            .map(|_| {
                choose(&all, choice, None, &mut rng)
                    .unwrap()
                    .display
                    .clone()
            })
            .collect::<std::collections::BTreeSet<_>>()
    };
    let chords = chosen(Choice::Chord);
    assert_eq!(
        chords.iter().collect::<Vec<_>>(),
        [
            "Keys/Grand Piano.fxp",
            "Pads/Warm Pad.fxp",
            "Strings/Slow Strings.fxp"
        ]
    );
    assert_eq!(chosen(Choice::All).len(), all.len());
    assert!(choose(&all[3..5], Choice::Chord, None, &mut rng).is_none());
    // The patch already playing is no choice.
    let playing = Some("Pads/Warm Pad.fxp");
    for _ in 0..50 {
        let next = choose(&all[..3], Choice::Chord, playing, &mut rng).unwrap();
        assert_eq!(next.display, "Keys/Grand Piano.fxp");
    }
}

#[test]
fn no_candidate_chooses_nothing() {
    let mut rng = StdRng::seed_from_u64(12);
    assert!(choose(&[], Choice::All, None, &mut rng).is_none());
    assert!(plugins(&[]).is_empty());
}

#[test]
fn a_patch_whose_plugin_or_file_is_missing_is_not_installed() {
    let dir = scratch("catalog-installed");
    let bundle = dir.join("Surge XT.clap");
    let patch = dir.join("Bass.fxp");
    std::fs::write(&bundle, b"bundle").unwrap();
    std::fs::write(&patch, b"patch").unwrap();
    let missing = dir.join("missing");
    assert!(candidate("both", &bundle, &patch).installed());
    assert!(!candidate("no plugin", &missing, &patch).installed());
    assert!(!candidate("no file", &bundle, &missing).installed());
}

#[test]
fn a_patch_built_into_a_plugin_is_installed_with_the_plugin() {
    let dir = scratch("catalog-built-in");
    let bundle = dir.join("Synth.clap");
    std::fs::write(&bundle, b"bundle").unwrap();
    let inside = |bundle: &Path| {
        let path = bundle.join("patches/Factory Lead/LD.synthpatch");
        candidate("built in", bundle, &path)
    };
    assert!(inside(&bundle).installed());
    assert_eq!(inside(&bundle).file().unwrap(), bundle);
    assert!(!inside(&dir.join("missing.clap")).installed());
    // A folder that only shares the bundle's name as a prefix holds ordinary files.
    let beside = dir.join("Synth.clap patches/LD.synthpatch");
    assert!(!candidate("beside", &bundle, &beside).installed());
}

#[test]
fn a_dexed_patch_is_installed_with_its_cartridge() {
    let dir = scratch("catalog-dexed");
    let bundle = dir.join("Dexed.clap");
    let cartridge = dir.join("Organ.syx");
    std::fs::write(&bundle, b"bundle").unwrap();
    std::fs::write(&cartridge, b"cartridge").unwrap();
    let program = |cartridge: &Path| Candidate {
        plugin_id: cmrt_core::DEXED_PLUGIN_ID.into(),
        ..candidate("program", &bundle, &cartridge.join("19 PIPE"))
    };
    assert!(program(&cartridge).installed());
    assert_eq!(program(&cartridge).file().unwrap(), cartridge);
    assert!(!program(&dir.join("missing.syx")).installed());
}

#[test]
fn each_drum_row_takes_its_default_or_its_first_patch_by_name() {
    let none = Path::new("unused");
    let kick_b = candidate("b/Kick B.fxp", none, none);
    let kick_a = candidate("a/Kick A.fxp", none, none);
    let snare = candidate(
        "patches_3rdparty/Cybersoda/Drums/Short Snare.fxp",
        none,
        none,
    );
    let other_snare = candidate("a/Snare.fxp", none, none);
    let hat = candidate("x/Hat.fxp", none, none);
    let perc = candidate("x/Perc.fxp", none, none);
    let rows = [
        (0, &kick_b),
        (0, &kick_a),
        (1, &other_snare),
        (1, &snare),
        (2, &hat),
        (3, &perc),
    ];
    let chosen = drums::defaults(&rows).unwrap();
    let displays: Vec<_> = chosen.iter().map(|c| c.display.as_str()).collect();
    assert_eq!(
        displays,
        [
            "a/Kick A.fxp",
            "patches_3rdparty/Cybersoda/Drums/Short Snare.fxp",
            "x/Hat.fxp",
            "x/Perc.fxp"
        ]
    );
    let error = drums::defaults(&rows[..4]).unwrap_err();
    assert!(error.contains("Hi-Hat"), "{error}");
}

#[test]
fn waits_speak_both_languages() {
    use crate::i18n::{text_in, with_language};
    let waits = || {
        [
            Wait::Spare,
            Wait::Catalog,
            Wait::Starting("Surge XT"),
            Wait::Loading("Surge XT"),
        ]
        .map(|w| w.text())
    };
    let keys = [
        "wait_spare",
        "wait_catalog",
        "wait_plugin_start",
        "wait_patch_load",
    ];
    let ja = waits();
    let en = with_language("en", waits);
    for (language, shown) in [("ja", &ja), ("en", &en)] {
        let expected = keys.map(|k| text_in(language, k).replace("{$plugin}", "Surge XT"));
        assert_eq!(*shown, expected, "{language}");
    }
    assert!(ja.iter().zip(&en).all(|(j, e)| j != e), "{ja:?} {en:?}");
    assert_eq!(ja[2], "Surge XT を起動しています…");
}
