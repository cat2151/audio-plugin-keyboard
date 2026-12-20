//! Macro parameters swept by the running stream.
use super::*;

#[test]
#[ignore = "requires cmrt's patch catalog, Vaporizer2, Six Sines, Floe and default audio output; emits audio"]
fn parameter_macros_sweep_in_the_callback_and_rebind_on_a_new_chain() {
    native(parameter_macros);
}

/// The distinct values the probe saw each Macro of `lane` take over `limit`, with the UI
/// thread handing the lane `sweeps` every few milliseconds as each frame does.
fn macro_levels(
    reader: &mut Reader,
    engine: &mut Engine,
    lane: usize,
    sweeps: keys::MacroSweeps,
    limit: Duration,
) -> [std::collections::BTreeSet<u8>; crate::keyboard::macros::MACROS] {
    let mut seen: [std::collections::BTreeSet<u8>; crate::keyboard::macros::MACROS] =
        Default::default();
    // The first hand-over may bind the parameters, which holds the UI thread.
    let binding = Instant::now();
    engine.macros(lane, sweeps).unwrap();
    println!("the first hand-over took {:?}", binding.elapsed());
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        engine.macros(lane, sweeps).unwrap();
        assert_eq!(engine.macro_failure(), None);
        reader.wait_for(engine, Duration::from_millis(20), |r| {
            if let Record::Macro {
                lane: l,
                number,
                level,
                ..
            } = r
                && *l == lane
            {
                seen[number - 1].insert(*level);
            }
            false
        });
    }
    seen
}

fn parameter_macros() {
    use crate::instrument_macros::Instrument;
    let loaded = crate::catalog::load().unwrap();
    for instrument in [
        Instrument::Vaporizer2,
        Instrument::SixSines,
        Instrument::Floe,
    ] {
        sweep(&loaded, instrument);
    }
}

/// Sweeps the Macros of `instrument`'s first patch that has them, stops them, and sweeps
/// them again on a reloaded chain.
fn sweep(loaded: &crate::catalog::Loaded, instrument: crate::instrument_macros::Instrument) {
    let (display, patch) = crate::catalog::native_tests::macro_patch(loaded, instrument);
    let rows = crate::keyboard::macros::rows;
    let output = Output::open_default().unwrap();
    let probe = Arc::new(Probe::default());
    let mut engine = Engine::start(&output, Some(probe.clone()), Default::default()).unwrap();
    let lane = engine.open(&patch).unwrap();
    let mut reader = Reader {
        probe,
        read: 0,
        pending: Default::default(),
    };
    reader.deliver(&mut engine, lane, keys::word(60, 100));
    let start = Instant::now();
    let mut sweeps = [None; crate::keyboard::macros::MACROS];
    let numbers: Vec<_> = rows(&patch).iter().map(|row| row.number).collect();
    for row in rows(&patch) {
        sweeps[row.number - 1] = Some((row.target, start));
    }
    let report = |seen: &[std::collections::BTreeSet<u8>]| -> Vec<usize> {
        numbers.iter().map(|n| seen[n - 1].len()).collect()
    };
    let swept = macro_levels(
        &mut reader,
        &mut engine,
        lane,
        sweeps,
        Duration::from_secs(2),
    );
    println!(
        "{display} Macros {numbers:?}: distinct values {:?}",
        report(&swept)
    );
    assert!(report(&swept).iter().all(|&n| n >= 3), "{swept:?}");
    // Stopped Macros send nothing more.
    let none = [None; crate::keyboard::macros::MACROS];
    let stopped = macro_levels(
        &mut reader,
        &mut engine,
        lane,
        none,
        Duration::from_millis(500),
    );
    assert!(report(&stopped).iter().all(|&n| n == 0), "{stopped:?}");
    // A reloaded patch is a new chain, whose parameters bind again.
    engine.retune(lane, &patch, &patch).unwrap();
    let again = macro_levels(
        &mut reader,
        &mut engine,
        lane,
        sweeps,
        Duration::from_secs(1),
    );
    println!("after the reload: distinct values {:?}", report(&again));
    assert!(report(&again).iter().all(|&n| n >= 3), "{again:?}");
    reader.deliver(&mut engine, lane, keys::word(60, 0));
}
