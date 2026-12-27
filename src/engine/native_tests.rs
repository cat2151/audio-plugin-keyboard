use super::*;
use crate::chain_settings::Settings;
use crate::native_test::native;
use probe::Record;
use std::time::{Duration, Instant};

/// The test's side of the probe: records drained but not yet examined stay queued.
struct Reader {
    probe: Arc<Probe>,
    read: u64,
    pending: std::collections::VecDeque<Record>,
}

impl Reader {
    /// The first record `found` accepts, waiting up to `limit`; earlier records are dropped.
    fn wait_for(
        &mut self,
        engine: &mut Engine,
        limit: Duration,
        mut found: impl FnMut(&Record) -> bool,
    ) -> Option<Record> {
        let deadline = Instant::now() + limit;
        loop {
            while let Some(record) = self.pending.pop_front() {
                if matches!(record, Record::Lost(_)) || found(&record) {
                    return Some(record);
                }
            }
            if Instant::now() >= deadline {
                return None;
            }
            engine.pump();
            std::thread::sleep(Duration::from_millis(5));
            let pending = &mut self.pending;
            self.probe
                .drain(&mut self.read, |record| pending.push_back(record));
        }
    }

    /// Sends `word` to `lane` and returns the probe time at which the lane received it.
    fn deliver(&mut self, engine: &mut Engine, lane: usize, word: u32) -> u64 {
        engine.send(lane, &[word]);
        let delivered = self.wait_for(
            engine,
            Duration::from_secs(1),
            |r| matches!(r, Record::Word { lane: l, word: w, .. } if *l == lane && *w == word),
        );
        micros(delivered.unwrap_or_else(|| panic!("lane {lane} never took {word:08x}")))
    }
}

fn micros(record: Record) -> u64 {
    match record {
        Record::Peak { micros, .. }
        | Record::Word { micros, .. }
        | Record::Macro { micros, .. } => micros,
        Record::Lost(_) => panic!("probe records were lost"),
    }
}

#[test]
#[ignore = "requires installed Surge XT and default audio output; emits audio"]
fn each_lane_sounds_within_300_ms_and_falls_silent_within_2_s_of_release() {
    native(each_lane);
}

fn each_lane() {
    let output = Output::open_default().unwrap();
    let rate = output.sample_rate();
    let first = Chain::open(rate, &Settings::default()).unwrap();
    let probe = Arc::new(Probe::default());
    let mut engine = Engine::start(&output, Some(probe.clone()), Default::default()).unwrap();
    assert_eq!(engine.add(first).unwrap(), 0);
    // The second chain joins the stream that is already playing.
    let second = Chain::open(rate, &Settings::default()).unwrap();
    assert_eq!(engine.add(second).unwrap(), 1);
    let mut reader = Reader {
        probe,
        read: 0,
        pending: Default::default(),
    };
    for lane in 0..2 {
        // The note, not something already sounding, must be what turns the output loud.
        let silent = reader.wait_for(
            &mut engine,
            Duration::from_secs(1),
            |r| matches!(r, Record::Peak { peak, .. } if *peak < 0.001),
        );
        assert!(silent.is_some(), "lane {lane}: output was not silent");
        let on = reader.deliver(&mut engine, lane, keys::word(60, 100));
        let loud = reader
            .wait_for(
                &mut engine,
                Duration::from_secs(2),
                |r| matches!(r, Record::Peak { peak, .. } if *peak > 0.01),
            )
            .unwrap_or_else(|| panic!("lane {lane} stayed silent"));
        let attack = micros(loud) - on;
        println!("lane {lane}: peak > 0.01 after {attack} us");
        assert!(attack <= 300_000, "lane {lane}: {attack} us");
        let off = reader.deliver(&mut engine, lane, keys::word(60, 0));
        let quiet = reader
            .wait_for(
                &mut engine,
                Duration::from_secs(3),
                |r| matches!(r, Record::Peak { peak, .. } if *peak < 0.001),
            )
            .unwrap_or_else(|| panic!("lane {lane} kept sounding"));
        let release = micros(quiet) - off;
        println!("lane {lane}: peak < 0.001 after {release} us");
        assert!(release <= 2_000_000, "lane {lane}: {release} us");
    }
}

#[test]
#[ignore = "requires installed Surge XT and default audio output; emits audio"]
fn a_held_note_sounds_on_while_another_container_opens() {
    native(held_note);
}

fn held_note() {
    let output = Output::open_default().unwrap();
    let probe = Arc::new(Probe::default());
    let mut engine = Engine::start(&output, Some(probe.clone()), Default::default()).unwrap();
    assert_eq!(engine.open(&Settings::default()).unwrap(), 0);
    let mut reader = Reader {
        probe,
        read: 0,
        pending: Default::default(),
    };
    reader.deliver(&mut engine, 0, keys::word(60, 100));
    reader
        .wait_for(
            &mut engine,
            Duration::from_secs(2),
            |r| matches!(r, Record::Peak { peak, .. } if *peak > 0.01),
        )
        .expect("lane 0 stayed silent");
    // The UI thread opens the new container's chain while the held note plays.
    let opening = Instant::now();
    assert_eq!(engine.open(&Settings::default()).unwrap(), 1);
    println!(
        "second chain opened in {} ms",
        opening.elapsed().as_millis()
    );
    let mut peaks = 0;
    let mut lowest = f32::MAX;
    // Every callback from the first loud one to a while after the open.
    let settle = Instant::now() + Duration::from_millis(300);
    while Instant::now() < settle {
        match reader.wait_for(&mut engine, Duration::from_millis(50), |r| {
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
    reader.deliver(&mut engine, 0, keys::word(60, 0));
    println!("{peaks} callbacks from the note to 300 ms after the open, lowest peak {lowest}");
    assert!(peaks > 0);
    assert!(lowest >= 0.001, "the held note dropped to {lowest}");
}

#[test]
#[ignore = "requires installed Surge XT and default audio output; emits audio"]
fn a_retuned_lane_plays_its_new_patch_while_the_others_play_on() {
    native(retuned_lane);
}

/// Surge XT playing `state`, as a selection from the player arrives.
fn patch(plugin: crate::host::PluginKey, state: Vec<u8>) -> Settings {
    Settings {
        instrument: Some(crate::chain_settings::PluginState {
            reference: None,
            plugin,
            state,
            preset_name: Some("Bass 1".into()),
            bypass: false,
        }),
        ..Settings::default()
    }
}

fn retuned_lane() {
    let output = Output::open_default().unwrap();
    let probe = Arc::new(Probe::default());
    let mut engine = Engine::start(&output, Some(probe.clone()), Default::default()).unwrap();
    assert_eq!(engine.open(&Settings::default()).unwrap(), 0);
    assert_eq!(engine.open(&Settings::default()).unwrap(), 1);
    let mut reader = Reader {
        probe,
        read: 0,
        pending: Default::default(),
    };
    let (surge, state) = crate::sound_test::bass();
    let bass = patch(surge.clone(), state.clone());
    let mut elsewhere = surge.clone();
    elsewhere.id = "org.example.another-instrument".into();
    let other = patch(elsewhere.clone(), state.clone());
    // `retune` keeps the chain of `other` as a spare, so what cannot open is a third plugin.
    elsewhere.id = "org.example.missing-instrument".into();
    let missing = patch(elsewhere.clone(), state.clone());
    // Lane 1 holds a note through every change of lane 0.
    reader.deliver(&mut engine, 1, keys::word(60, 100));
    reader
        .wait_for(
            &mut engine,
            Duration::from_secs(2),
            |r| matches!(r, Record::Peak { peak, .. } if *peak > 0.01),
        )
        .expect("lane 1 stayed silent");
    // Init Saw and Bass 1 are both Surge XT: the state reloads in place.
    let started = Instant::now();
    engine.retune(0, &Settings::default(), &bass).unwrap();
    let reloaded = started.elapsed();
    // A chain of other plugins is opened anew and replaces the old one.
    let started = Instant::now();
    engine.retune(0, &other, &bass).unwrap();
    let reopened = started.elapsed();
    // A patch that cannot open leaves the lane as it was.
    let failed = engine.retune(0, &bass, &missing);
    println!(
        "reload {} ms, reopen {} ms, failure: {failed:?}",
        reloaded.as_millis(),
        reopened.as_millis()
    );
    assert!(failed.is_err());
    let mut peaks = 0;
    let mut lowest = f32::MAX;
    let settle = Instant::now() + Duration::from_millis(300);
    while Instant::now() < settle {
        match reader.wait_for(&mut engine, Duration::from_millis(50), |r| {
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
    println!("{peaks} callbacks while lane 0 changed, lowest peak {lowest}");
    assert!(peaks > 0);
    assert!(lowest >= 0.001, "lane 1 dropped to {lowest}");
    assert!(engine.retired.is_empty(), "replaced chains were kept");
    // Lane 0 sounds its new chain.
    reader.deliver(&mut engine, 1, keys::word(60, 0));
    for lane in [0, 1] {
        let silent = reader.wait_for(
            &mut engine,
            Duration::from_secs(3),
            |r| matches!(r, Record::Peak { peak, .. } if *peak < 0.001),
        );
        assert!(silent.is_some(), "not silent before lane {lane}");
        let on = reader.deliver(&mut engine, lane, keys::word(48, 100));
        let loud = reader
            .wait_for(
                &mut engine,
                Duration::from_secs(2),
                |r| matches!(r, Record::Peak { peak, .. } if *peak > 0.01),
            )
            .unwrap_or_else(|| panic!("lane {lane} stayed silent"));
        println!("lane {lane}: peak > 0.01 after {} us", micros(loud) - on);
        assert!(micros(loud) - on <= 300_000);
        reader.deliver(&mut engine, lane, keys::word(48, 0));
    }
}

#[test]
#[ignore = "requires installed Surge XT and default audio output; emits audio"]
fn a_loop_sounds_every_lap_without_keys() {
    native(loop_laps);
}

fn loop_laps() {
    let output = Output::open_default().unwrap();
    let probe = Arc::new(Probe::default());
    let mut engine = Engine::start(&output, Some(probe.clone()), Default::default()).unwrap();
    assert_eq!(engine.open(&Settings::default()).unwrap(), 0);
    let lap = Duration::from_secs(1);
    engine.phrase(
        0,
        phrase::Command::Play {
            start: Instant::now() + Duration::from_millis(200),
            length: lap,
            notes: vec![
                (Duration::ZERO, 60, 100),
                (Duration::from_millis(150), 60, 0),
            ],
        },
    );
    let mut records = vec![];
    let mut read = 0;
    let until = Instant::now() + Duration::from_millis(3600);
    while Instant::now() < until {
        engine.pump();
        std::thread::sleep(Duration::from_millis(5));
        probe.drain(&mut read, |r| records.push(r));
    }
    engine.phrase(0, phrase::Command::Stop);
    assert!(!records.iter().any(|r| matches!(r, Record::Lost(_))));
    let ons: Vec<u64> = records
        .iter()
        .filter_map(|r| match r {
            Record::Word { micros, word, .. } if *word == keys::word(60, 100) => Some(*micros),
            _ => None,
        })
        .collect();
    println!("Note On of each lap at {ons:?} us");
    assert!(ons.len() >= 3, "{ons:?}");
    for pair in ons.windows(2) {
        let apart = pair[1] - pair[0];
        assert!(
            (950_000..=1_050_000).contains(&apart),
            "laps {apart} us apart"
        );
    }
    let peaks = |from: u64, to: u64| {
        records.iter().filter_map(move |r| match r {
            Record::Peak { micros, peak } if (from..to).contains(micros) => Some(*peak),
            _ => None,
        })
    };
    for &on in &ons[..ons.len() - 1] {
        let loud = peaks(on, on + 300_000).fold(0.0f32, f32::max);
        let quiet = peaks(on + 600_000, on + 950_000).fold(1.0f32, f32::min);
        println!("lap at {on} us: loudest {loud:.3}, quietest after {quiet:.5}");
        assert!(loud > 0.01, "the lap at {on} us stayed silent");
        assert!(quiet < 0.001, "the lap at {on} us never fell silent");
    }
}

#[test]
#[ignore = "requires default audio output; emits audio"]
fn the_analysis_sees_the_metronome_and_lets_go_of_its_queue_when_stopped() {
    let output = Output::open_default().unwrap();
    let metronome = Arc::new(click::Click::new());
    let mut engine = Engine::start(&output, None, metronome.clone()).unwrap();
    metronome.request(250_000);
    engine.analyze(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let loudest = loop {
        let loudest = engine
            .analysis()
            .and_then(|scope| scope.lissajous())
            .map_or(0.0, |frame| {
                frame
                    .samples
                    .iter()
                    .fold(0.0f32, |peak, s| peak.max(s[0].abs()))
            });
        if loudest > 0.1 || Instant::now() >= deadline {
            break loudest;
        }
        engine.pump();
        std::thread::sleep(Duration::from_millis(5));
    };
    metronome.stop();
    println!("loudest frame the analysis saw: {loudest:.3}");
    assert!(loudest > 0.1, "the analysis never saw the clicks");
    engine.analyze(false).unwrap();
    assert!(engine.analysis().is_none());
    let deadline = Instant::now() + Duration::from_secs(1);
    while !engine.retired_analyses.is_empty() {
        assert!(
            Instant::now() < deadline,
            "the callback kept the stopped analysis"
        );
        engine.pump();
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[path = "arpeggio_native_tests.rs"]
mod arpeggio_stream;
#[path = "bypass_native_tests.rs"]
mod bypass;
#[path = "macro_native_tests.rs"]
mod macros;
