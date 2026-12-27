//! An effect bypassed while its container sounds.
use super::*;
use crate::effects_native_tests::surge_effect;

#[test]
#[ignore = "requires installed Surge XT and Surge XT Effects and default audio output; emits audio"]
fn a_held_note_sounds_on_while_its_effects_are_bypassed() {
    native(bypassed_while_held);
}

/// The lowest peak of the callbacks in the next 300 ms, those not yet read before included.
fn lowest(reader: &mut Reader, engine: &mut Engine) -> f32 {
    let (mut peaks, mut lowest) = (0, f32::MAX);
    let until = Instant::now() + Duration::from_millis(300);
    while Instant::now() < until {
        match reader.wait_for(engine, Duration::from_millis(50), |r| {
            matches!(r, Record::Peak { .. })
        }) {
            Some(Record::Peak { peak, .. }) => {
                peaks += 1;
                lowest = lowest.min(peak);
            }
            Some(Record::Lost(n)) => panic!("{n} probe records were lost"),
            _ => {}
        }
    }
    assert!(peaks > 10, "only {peaks} callbacks");
    lowest
}

/// How long the lane rings after the held note is released.
fn ring(reader: &mut Reader, engine: &mut Engine) -> Duration {
    let off = reader.deliver(engine, 0, keys::word(60, 0));
    let quiet = reader
        .wait_for(
            engine,
            Duration::from_secs(10),
            |r| matches!(r, Record::Peak { peak, .. } if *peak < 0.001),
        )
        .expect("the lane kept sounding");
    Duration::from_micros(micros(quiet) - off)
}

fn hold(reader: &mut Reader, engine: &mut Engine) {
    reader.deliver(engine, 0, keys::word(60, 100));
    reader
        .wait_for(
            engine,
            Duration::from_secs(2),
            |r| matches!(r, Record::Peak { peak, .. } if *peak > 0.01),
        )
        .expect("the lane stayed silent");
}

fn bypassed_while_held() {
    let output = Output::open_default().unwrap();
    let rate = output.sample_rate();
    let catalog = cmrt_core::AudioEffectCatalog::discover();
    let (surge, state) = crate::sound_test::bass();
    let mut on = patch(surge, state);
    on.effects = ["Chorus/Fat.srgfx", "Reverb 1/Cathedral 1.srgfx"]
        .map(|file| surge_effect::preset(&catalog, file, rate))
        .to_vec();
    let mut off = on.clone();
    for effect in &mut off.effects {
        effect.bypass = true;
    }
    let probe = Arc::new(Probe::default());
    let mut engine = Engine::start(&output, Some(probe.clone()), Default::default()).unwrap();
    assert_eq!(engine.open(&on).unwrap(), 0);
    let mut reader = Reader {
        probe,
        read: 0,
        pending: Default::default(),
    };
    hold(&mut reader, &mut engine);
    let steady = lowest(&mut reader, &mut engine);
    engine.set_bypass(0, &off).unwrap();
    let switched_off = lowest(&mut reader, &mut engine);
    engine.set_bypass(0, &on).unwrap();
    let switched_on = lowest(&mut reader, &mut engine);
    println!("lowest peak: steady {steady}, off {switched_off}, on {switched_on}");
    assert!(steady.min(switched_off).min(switched_on) >= 0.001);
    let wet = ring(&mut reader, &mut engine);
    hold(&mut reader, &mut engine);
    engine.set_bypass(0, &off).unwrap();
    lowest(&mut reader, &mut engine);
    let dry = ring(&mut reader, &mut engine);
    println!("rings on for {wet:.2?} with the reverb, {dry:.2?} without");
    assert!(wet > dry + Duration::from_secs(1), "the bypass did nothing");
    // The same change through `retune` is what this measurement hears as a cut.
    hold(&mut reader, &mut engine);
    engine.retune(0, &off, &on).unwrap();
    let retuned = lowest(&mut reader, &mut engine);
    println!("lowest peak through a retune {retuned}");
    assert!(retuned < 0.001, "the measurement misses a cut");
    assert!(engine.set_bypass(1, &on).is_err(), "no such lane");
}
