//! The catalog's patches played by real instruments: needs cmrt's catalog and the plugins.
use super::*;
use crate::{
    chain::Chain,
    instrument_macros::Instrument,
    keyboard::macros::rows,
    native_test::native,
    sound_test::{RATE, peak, render, render_after, similarity, surge_factory},
};
use rand::{SeedableRng, rngs::StdRng};

/// Note On 60 for one second, played by `settings`.
fn sound(settings: &Settings) -> Vec<[f32; 2]> {
    let chain = Chain::open(RATE, settings).unwrap();
    render(&chain)
}

fn instrument(slot: PluginState) -> Settings {
    Settings {
        instrument: Some(slot),
        ..Settings::default()
    }
}

#[test]
#[ignore = "requires cmrt's patch catalog and its installed instruments"]
fn two_random_patches_sound_different() {
    native(|| {
        let loaded = load().unwrap();
        println!("{} installed patches", loaded.candidates.len());
        let mut rng = StdRng::seed_from_u64(2);
        // Two presses of F2.
        let first = choose(&loaded.candidates, Choice::All, None, &mut rng).unwrap();
        let second = choose(&loaded.candidates, Choice::All, None, &mut rng).unwrap();
        assert_ne!(first.display, second.display);
        let a = sound(&instrument(first.prepare().unwrap()));
        let b = sound(&instrument(second.prepare().unwrap()));
        let similar = similarity(&a, &b);
        println!(
            "{} ({}) peak {:.3}, {} ({}) peak {:.3}, similarity {similar:.3}",
            first.display,
            first.plugin_name,
            peak(&a),
            second.display,
            second.plugin_name,
            peak(&b)
        );
        assert!(peak(&a) > 0.01 && peak(&b) > 0.01, "a patch stayed silent");
        assert!(similar < 0.9, "the two patches sound alike: {similar}");
    });
}

#[test]
#[ignore = "requires cmrt's patch catalog and Surge XT"]
fn the_kick_and_hi_hat_rows_sound_different() {
    native(|| {
        let kit = load().unwrap().drums.unwrap();
        assert_eq!(kit.len(), 4);
        let label = |s: &Settings| s.label().to_owned();
        let kick = sound(&kit[0]);
        let hat = sound(&kit[2]);
        let similar = similarity(&kick, &hat);
        println!(
            "{} peak {:.3}, {} peak {:.3}, similarity {similar:.3}",
            label(&kit[0]),
            peak(&kick),
            label(&kit[2]),
            peak(&hat)
        );
        assert!(
            peak(&kick) > 0.01 && peak(&hat) > 0.01,
            "a row stayed silent"
        );
        assert!(similar < 0.9, "Kick and Hi-Hat sound alike: {similar}");
    });
}

#[test]
#[ignore = "requires Surge XT and its factory patches"]
fn surge_macro_ccs_move_the_sound() {
    use crate::{engine::keys::cc, keyboard::macros::Target};
    native(|| {
        let (plugin, state) = surge_factory("Basses/Bass 4.fxp");
        let patch = instrument(PluginState {
            reference: None,
            plugin,
            state,
            preset_name: Some("Bass 4".into()),
            bypass: false,
        });
        // The rows the Simple view shows for the patch, and the CCs they sweep.
        let ccs: Vec<u8> = (rows(&patch).iter())
            .map(|row| match row.target {
                Target::Cc(cc) => cc,
                Target::Parameter(_) => panic!("Surge XT sweeps CCs"),
            })
            .collect();
        assert_eq!(ccs, [41, 42, 43, 44, 45, 46]);
        let at = |value| {
            let words: Vec<u32> = ccs.iter().map(|&n| cc(n, value)).collect();
            render_after(&Chain::open(RATE, &patch).unwrap(), &words)
        };
        let (low, again, high) = (at(0), at(0), at(127));
        let (same, moved) = (similarity(&low, &again), similarity(&low, &high));
        println!(
            "peak {:.3} / {:.3}, 0 and 0 {same:.3}, 0 and 127 {moved:.3}",
            peak(&low),
            peak(&high)
        );
        assert!(
            peak(&low) > 0.01 && peak(&high) > 0.01,
            "a sound stayed silent"
        );
        assert!(same >= 0.98, "the same CCs sound different: {same}");
        assert!(moved < 0.8, "the Macro CCs left the sound alike: {moved}");
    });
}

/// Note On 60 for one second from a chain of `patch` whose Macro parameters go to `level`
/// before every block, as the audio callback sends them.
fn sound_at(patch: &Settings, instrument: Instrument, level: u8) -> Vec<[f32; 2]> {
    use crate::{
        engine::{keys::word, macro_parameters},
        keyboard::macros::MACROS,
    };
    let chain = Chain::open(RATE, patch).unwrap();
    let bindings = macro_parameters::bind(&chain, instrument).unwrap();
    for row in rows(patch) {
        assert!(
            bindings[row.number - 1].is_some(),
            "Macro {} unbound",
            row.number
        );
    }
    let levels = [Some(level); MACROS];
    // SAFETY: only this thread renders, and the chain outlives the reference.
    let mut processor = unsafe { chain.audio_ref() };
    let mut scratch = [Default::default(); MACROS];
    let mut block = vec![0.0f32; crate::engine::MAX_BLOCK_FRAMES * 2];
    let mut frames = Vec::with_capacity(RATE as usize);
    while frames.len() < RATE as usize {
        macro_parameters::send(&mut processor, &bindings, levels, &mut scratch)
            .unwrap_or_else(|code| panic!("parameters failed ({code})"));
        let note = [word(60, 100)];
        let words: &[u32] = if frames.is_empty() { &note } else { &[] };
        assert!(processor.process(words, &mut block, 2));
        frames.extend(block.chunks(2).map(|frame| [frame[0], frame[1]]));
    }
    frames
}

/// The catalog's first installed patch of `instrument` whose Simple view shows Macro rows.
pub(crate) fn macro_patch(loaded: &Loaded, instrument: Instrument) -> (String, Settings) {
    (loaded.candidates.iter())
        .filter(|c| Instrument::of("CLAP", &c.plugin_id) == Some(instrument))
        .filter(|c| c.installed())
        .find_map(|c| {
            let patch = self::instrument(c.prepare().ok()?);
            (!rows(&patch).is_empty()).then(|| (c.display.clone(), patch))
        })
        .unwrap_or_else(|| panic!("no {} patch with Macros", instrument.name()))
}

#[test]
#[ignore = "requires cmrt's patch catalog, Vaporizer2, Six Sines and Floe"]
fn parameter_macros_move_the_sound() {
    native(|| {
        let loaded = load().unwrap();
        for instrument in [
            Instrument::Vaporizer2,
            Instrument::SixSines,
            Instrument::Floe,
        ] {
            let (display, patch) = macro_patch(&loaded, instrument);
            let numbers: Vec<_> = rows(&patch).iter().map(|row| row.number).collect();
            let (low, again, high) = (
                sound_at(&patch, instrument, 0),
                sound_at(&patch, instrument, 0),
                sound_at(&patch, instrument, 127),
            );
            let (same, moved) = (similarity(&low, &again), similarity(&low, &high));
            println!(
                "{} {display} Macros {numbers:?}: peak {:.3} / {:.3}, 0 and 0 {same:.3}, 0 and 127 {moved:.3}",
                instrument.name(),
                peak(&low),
                peak(&high)
            );
            // Six Sines moves little and Floe sounds nothing in a second offline.
            if instrument == Instrument::Vaporizer2 {
                assert!(
                    peak(&low) > 0.01 && peak(&high) > 0.01,
                    "a sound stayed silent"
                );
                assert!(moved < 0.8, "the Macros left the sound alike: {moved}");
            }
        }
    });
}

/// Altitude's factory `LD Hands Up Inc`.
pub(crate) fn altitude_patch() -> Settings {
    let patch = (load().unwrap().candidates.into_iter())
        .find(|c| c.display.ends_with("/LD Hands Up Inc.synthpatch:a"))
        .expect("in the catalog");
    instrument(patch.prepare().unwrap())
}

/// The instruments whose factory patches lie inside the plugin binary.
const BUILT_IN: [&str; 3] = ["nakst.Altitude", "nakst.Apricot", "com.hyperfocusdsp.niner"];

#[test]
#[ignore = "requires cmrt's patch catalog, Altitude, Apricot and Niner"]
fn every_built_in_factory_patch_is_installed() {
    let loaded = cmrt_tui_core::patch_catalog_cache::load().unwrap();
    let all = candidates(loaded);
    for id in BUILT_IN {
        let factory: Vec<_> = (all.iter())
            .filter(|c| c.plugin_id == id && c.path.starts_with(&c.bundle_path))
            .collect();
        let missing: Vec<_> = (factory.iter())
            .filter(|c| !c.installed())
            .map(|c| &c.display)
            .collect();
        println!("{id}: {} factory patches", factory.len());
        assert!(!factory.is_empty(), "{id} has no factory patch");
        assert!(missing.is_empty(), "{id}: not installed {missing:?}");
    }
}

/// F2 but for the window and the audio device: choose, prepare on the worker, put into the
/// container, play.
#[test]
#[ignore = "requires cmrt's patch catalog, Altitude, Apricot and Niner"]
fn f2_plays_the_built_in_factory_patches() {
    use crate::{keyboard::Session, resident_ipc::Open};
    native(|| {
        let loaded = load().unwrap();
        let mut rng = StdRng::seed_from_u64(3);
        for id in BUILT_IN {
            let of_plugin: Vec<_> = (loaded.candidates.iter())
                .filter(|c| c.plugin_id == id && c.path.starts_with(&c.bundle_path))
                .cloned()
                .collect();
            let chosen = choose(&of_plugin, Choice::All, None, &mut rng)
                .expect(id)
                .clone();
            let display = chosen.display.clone();
            let (done, prepared) = mpsc::channel();
            let preparing = Preparing::start(chosen, move || done.send(()).unwrap());
            prepared.recv().unwrap();
            let slot = preparing.poll().expect("prepared").unwrap();
            let reference = slot.reference.as_ref().unwrap();
            reference.validate().unwrap();
            let Source::Catalog { file, .. } = &reference.source else {
                panic!("not a catalog patch");
            };
            assert!(file.is_file(), "{}", file.display());

            let mut session = Session::new(|_| false);
            let target = Open::Patch { track: 0 };
            let (container, patch) = session.chosen(target, slot).unwrap();
            session.set_patch(container, patch);
            let patch = session.patch(container);
            assert_eq!(patch.instrument.as_ref().unwrap().plugin.id, id);
            let peak = peak(&sound(patch));
            println!("{id}: {display} peak {peak:.3}");
            assert!(peak > 0.01, "{display} stayed silent");
        }
    });
}

#[test]
#[ignore = "requires cmrt's patch catalog, Altitude, Apricot and Niner"]
fn closing_a_built_in_factory_patch_keeps_the_process_alive() {
    native(|| {
        let loaded = load().unwrap();
        for id in BUILT_IN {
            let patch = (loaded.candidates.iter())
                .find(|c| c.plugin_id == id)
                .expect(id);
            drop(Chain::open(RATE, &instrument(patch.prepare().unwrap())).unwrap());
            // A thread the plugin left behind runs into its unloaded code within this time.
            std::thread::sleep(std::time::Duration::from_secs(2));
            println!("{id}: closed");
        }
    });
}

#[test]
#[ignore = "requires cmrt's patch catalog and Altitude"]
fn altitude_macros_move_the_sound() {
    native(|| {
        let patch = altitude_patch();
        let at = |level| sound_at(&patch, Instrument::Altitude, level);
        let (low, again, high) = (at(0), at(0), at(127));
        let (same, moved) = (similarity(&low, &again), similarity(&low, &high));
        println!(
            "peak {:.3} / {:.3}, 0 and 0 {same:.3}, 0 and 127 {moved:.3}",
            peak(&low),
            peak(&high)
        );
        assert!(peak(&low) > 0.01, "the sound stayed silent");
        assert!(same > 0.9, "the same Macros sound different: {same}");
        assert!(moved < 0.8, "the Macros left the sound alike: {moved}");
    });
}

/// How long F2 waits on each plugin: the worker's preparation, then on the UI thread a new
/// chain, or the state read into a chain already open.
#[test]
#[ignore = "measures every installed instrument of cmrt's patch catalog"]
fn opening_and_reloading_times_of_every_plugin() {
    use std::time::Instant;
    native(|| {
        let loaded = load().unwrap();
        let mut rng = StdRng::seed_from_u64(4);
        for id in plugins(&loaded.candidates) {
            let of_plugin: Vec<_> = (loaded.candidates.iter())
                .filter(|c| c.plugin_id == id)
                .cloned()
                .collect();
            let mut kept = None;
            for turn in 0..2 {
                let patch = choose(&of_plugin, Choice::All, None, &mut rng).unwrap();
                let at = Instant::now();
                let slot = match patch.prepare() {
                    Ok(slot) => slot,
                    Err(error) => {
                        println!("{id}: {error}");
                        continue;
                    }
                };
                let prepared = at.elapsed();
                let settings = instrument(slot);
                let at = Instant::now();
                let chain = Chain::open(RATE, &settings);
                let opened = at.elapsed();
                let Ok(chain) = chain else {
                    println!("{id}: cannot open");
                    continue;
                };
                let at = Instant::now();
                let chain = chain.reload(RATE, &settings).unwrap();
                println!(
                    "{id} ({} patches) #{turn}: prepare {prepared:.0?}, open {opened:.0?}, reload {:.0?}",
                    of_plugin.len(),
                    at.elapsed()
                );
                kept = Some(chain);
            }
            drop(kept);
        }
    });
}

/// The catalog, for the native tests of other modules.
pub(crate) fn loaded() -> Loaded {
    load().unwrap()
}

#[test]
#[ignore = "requires cmrt's patch catalog"]
fn the_chord_role_leaves_out_basses_leads_and_drums() {
    let at = std::time::Instant::now();
    let loaded = loaded();
    println!("read in {:.0?}", at.elapsed());
    let mut all = loaded.candidates.clone();
    let at = std::time::Instant::now();
    classify(&mut all);
    println!("{} patches classified in {:.0?}", all.len(), at.elapsed());
    for id in &loaded.plugins {
        let of_plugin = all.iter().filter(|c| c.plugin_id == *id);
        let (chords, others): (Vec<_>, Vec<_>) =
            of_plugin.partition(|c| c.role == PatchRole::Chord);
        let some: Vec<_> = chords.iter().take(4).map(|c| &c.display).collect();
        println!(
            "{id}: {} chord, {} other {some:?}",
            chords.len(),
            others.len()
        );
    }
    let mut rng = StdRng::seed_from_u64(5);
    for _ in 0..200 {
        let chosen = choose(&all, Choice::Chord, None, &mut rng).unwrap();
        assert_eq!(chosen.role, PatchRole::Chord);
    }
}
