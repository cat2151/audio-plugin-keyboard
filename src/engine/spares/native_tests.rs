//! Spare chains of real instruments: needs cmrt's catalog and the plugins.
use super::*;
use crate::{
    catalog::{Candidate, native_tests::loaded},
    chain_settings::Settings,
    engine::Output,
    native_test::native,
    sound_test::{RATE, peak},
};

fn settings(candidate: &Candidate) -> Settings {
    Settings {
        instrument: Some(candidate.prepare().unwrap()),
        ..Settings::default()
    }
}

/// The resident memory of this process, in MB.
fn memory() -> u64 {
    let filter = format!(
        "(Get-Process -Id {}).PrivateMemorySize64",
        std::process::id()
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &filter])
        .output()
        .unwrap();
    let bytes: u64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .unwrap();
    bytes >> 20
}

/// Every instrument becomes a spare, then plays on the one lane and comes back.
#[test]
#[ignore = "requires cmrt's patch catalog, its instruments and the default audio output; silent"]
fn every_instrument_plays_from_its_spare_and_comes_back() {
    native(|| {
        let loaded = loaded();
        let output = Output::open_default().unwrap();
        let mut engine = Engine::start(&output, None, Default::default()).unwrap();
        let mut current = Settings::default();
        let lane = engine.open(&current).unwrap();
        let before = memory();
        let mut patches = vec![];
        for id in &loaded.plugins {
            let first = loaded.candidates.iter().find(|c| c.plugin_id == *id);
            let patch = settings(first.unwrap());
            if !plays(&current, id) {
                let at = Instant::now();
                engine.add_spare(patch.clone()).unwrap();
                println!("{id}: spare opened in {:.0?}", at.elapsed());
            }
            patches.push((id, patch));
        }
        println!(
            "{} spares: {before} MB -> {} MB",
            engine.spares.len(),
            memory()
        );
        let chains = engine.spares.len();
        for round in 0..2 {
            for (id, patch) in &patches {
                assert!(ready(&engine, &current, id), "{id}");
                let at = Instant::now();
                engine.retune(lane, &current, patch).unwrap();
                println!("{id} #{round}: played after {:.0?}", at.elapsed());
                current = patch.clone();
                assert_eq!(engine.slots[lane].chains.len(), 1);
                assert_eq!(
                    engine.spares.len() + engine.retired.len(),
                    chains,
                    "{id}: a chain was opened or destroyed"
                );
            }
        }
        let at = Instant::now();
        drop(engine);
        println!("closed in {:.0?}", at.elapsed());
    });
}

/// Neither a key held when its chain leaves the lane nor its reverb is heard when the chain plays again.
#[test]
#[ignore = "requires cmrt's patch catalog and its instruments"]
fn a_key_held_on_a_chain_that_became_a_spare_does_not_sound_on() {
    native(|| {
        let loaded = loaded();
        let mut stuck = vec![];
        for id in &loaded.plugins {
            let first = loaded.candidates.iter().find(|c| c.plugin_id == *id);
            let patch = settings(first.unwrap());
            let chain = Chain::open(RATE, &patch).unwrap();
            let render = |chain: &Chain, first: &[u32]| {
                // SAFETY: only this thread renders, and the chain outlives the reference.
                let mut processor = unsafe { chain.audio_ref() };
                let mut frames = vec![];
                for block in 0..24 {
                    let mut samples = [0.0f32; 2048];
                    let words = if block == 0 { first } else { &[] };
                    assert!(processor.process(words, &mut samples, 2));
                    frames.extend_from_slice(samples.as_chunks::<2>().0);
                }
                peak(&frames)
            };
            let held = render(&chain, &[keys::word(60, 100)]);
            let at = Instant::now();
            assert!(silence(&chain), "{id}");
            let silenced = at.elapsed();
            let chain = chain.reload(RATE, &patch).unwrap();
            let after = render(&chain, &[]);
            println!("{id}: held {held:.4}, silenced in {silenced:.0?}, then {after:.4}");
            if after > 0.001 {
                stuck.push(id);
            }
        }
        assert!(stuck.is_empty(), "sound on: {stuck:?}");
    });
}
