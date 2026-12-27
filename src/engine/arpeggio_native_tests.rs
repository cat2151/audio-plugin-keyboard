//! The arpeggio as the running stream plays it.
use super::*;
use crate::scope_capture::{Capture, Queue};
use arpeggio::{Command, Played};

/// One note's length at `MS`.
const MS: u16 = 125;

/// What the stream plays, collected while it plays.
struct Recording {
    queue: Arc<Queue>,
    samples: Vec<f32>,
    played: Vec<Played>,
}

impl Recording {
    fn start(engine: &Engine) -> Self {
        let queue = Queue::new();
        let capture = Capture::new(queue.clone());
        engine.changes.send(Change::Capture(Some(capture))).unwrap();
        Self {
            queue,
            samples: vec![],
            played: vec![],
        }
    }

    fn collect(&mut self, engine: &mut Engine) {
        engine.pump();
        self.played.extend(engine.arpeggio_played(0));
        while let Some(sample) = self.queue.pop() {
            assert_eq!(sample.serial, self.samples.len() as u64, "frames were lost");
            self.samples.push(sample.stereo[0]);
        }
    }

    fn run(&mut self, engine: &mut Engine, time: Duration) {
        let until = Instant::now() + time;
        while Instant::now() < until {
            self.collect(engine);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// When each Note On was played.
    fn ons(&self) -> Vec<Instant> {
        let ons = self.played.iter().filter(|note| note.velocity > 0);
        ons.map(|note| note.at).collect()
    }
}

fn factory(path: &str) -> Settings {
    let (surge, state) = crate::sound_test::surge_factory(path);
    patch(surge, state)
}

/// Where the sound rises above a quarter of its peak after staying below for 30 ms.
fn onsets(samples: &[f32], rate: u32) -> Vec<usize> {
    let threshold = samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs())) / 4.0;
    let quiet = rate as usize * 30 / 1000;
    let mut last_loud = None;
    let mut onsets = vec![];
    for (at, _) in (samples.iter().enumerate()).filter(|(_, s)| s.abs() > threshold) {
        if last_loud.is_none_or(|last| at - last > quiet) {
            onsets.push(at);
        }
        last_loud = Some(at);
    }
    onsets
}

#[test]
#[ignore = "requires installed Surge XT and default audio output; emits audio"]
fn the_recorded_arpeggio_keeps_its_spacing_within_1_ms() {
    native(spacing);
}

fn spacing() {
    let output = Output::open_default().unwrap();
    let rate = output.sample_rate();
    let mut engine = Engine::start(&output, None, Default::default()).unwrap();
    assert_eq!(engine.open(&factory(SHORT)).unwrap(), 0);
    let mut recording = Recording::start(&engine);
    engine.arpeggio(
        0,
        Command::Play {
            steps: vec![(60, 100)],
            ms: MS,
            chord: None,
        },
    );
    recording.run(&mut engine, Duration::from_secs(5));
    engine.arpeggio(0, Command::Stop);
    recording.run(&mut engine, Duration::from_millis(500));
    let onsets = onsets(&recording.samples, rate);
    let apart: Vec<usize> = onsets.windows(2).map(|pair| pair[1] - pair[0]).collect();
    println!("{rate} Hz, frames between the onsets: {apart:?}");
    let (note, limit) = (rate as usize * usize::from(MS) / 1000, rate as usize / 1000);
    assert!(apart.len() >= 35, "{} onsets", onsets.len());
    for apart in apart {
        assert!(apart.abs_diff(note) <= limit, "{apart} frames");
    }
    assert_eq!(recording.ons().len(), onsets.len(), "every note is heard");
    assert_eq!(recording.played.last().unwrap().velocity, 0);
}

/// Hits that rise at once and are gone before the next one.
const SHORT: &str = "Percussion/Snare Tight.fxp";

#[test]
#[ignore = "requires installed Surge XT and default audio output; emits audio"]
fn an_arpeggio_plays_on_through_a_change_of_patch() {
    native(retuned);
}

fn retuned() {
    let output = Output::open_default().unwrap();
    let rate = output.sample_rate();
    let mut engine = Engine::start(&output, None, Default::default()).unwrap();
    let (short, bass) = (factory(SHORT), factory("Basses/Bass 1.fxp"));
    assert_eq!(engine.open(&short).unwrap(), 0);
    let mut recording = Recording::start(&engine);
    let steps = vec![(48, 100), (55, 100), (60, 100)];
    let chord = None;
    engine.arpeggio(
        0,
        Command::Play {
            steps,
            ms: MS,
            chord,
        },
    );
    recording.run(&mut engine, Duration::from_secs(1));
    let changed = Instant::now();
    engine.retune(0, &short, &bass).unwrap();
    println!("the patch changed in {:?}", changed.elapsed());
    recording.collect(&mut engine);
    let from = recording.samples.len();
    recording.run(&mut engine, Duration::from_secs(2));
    let to = recording.samples.len();
    engine.arpeggio(0, Command::Stop);
    recording.run(&mut engine, Duration::from_secs(3));
    let note = Duration::from_millis(MS.into());
    for pair in recording.ons().windows(2) {
        let apart = pair[1] - pair[0];
        assert!(
            apart.abs_diff(note) < Duration::from_micros(100),
            "{apart:?}"
        );
    }
    let pitches = recording.played.iter().filter(|note| note.velocity > 0);
    for (n, note) in pitches.enumerate() {
        assert_eq!(note.pitch, [48, 55, 60][n % 3], "note {n}");
    }
    let peak = |samples: &[f32]| samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
    // The note cut by the change is not started again, so the first one is skipped.
    let length = rate as usize * usize::from(MS) / 1000;
    let peaks: Vec<f32> = (recording.samples[from + length..to].chunks_exact(length))
        .map(peak)
        .collect();
    println!("peaks of the notes after the change: {peaks:?}");
    assert!(peaks.len() >= 12 && peaks.iter().all(|&peak| peak > 0.01));
    let tail = &recording.samples[recording.samples.len() - length..];
    assert!(peak(tail) < 0.001, "still sounding after the stop");
}

/// Prints how many frames the default output asks for at a time.
#[test]
#[ignore = "requires default audio output; silent"]
fn callback_lengths() {
    use cpal::traits::{DeviceTrait, StreamTrait};
    let output = Output::open_default().unwrap();
    let channels = usize::from(output.config.channels);
    let (sender, lengths) = mpsc::channel();
    let stream = (output.device)
        .build_output_stream(
            &output.config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                data.fill(0.0);
                let _ = sender.send(data.len() / channels);
            },
            |err| eprintln!("audio stream error: {err}"),
            None,
        )
        .unwrap();
    stream.play().unwrap();
    std::thread::sleep(Duration::from_secs(3));
    drop(stream);
    let mut seen = std::collections::BTreeMap::new();
    for length in lengths {
        *seen.entry(length).or_insert(0) += 1;
    }
    println!("{} Hz, callbacks by frames: {seen:?}", output.sample_rate());
    assert!(!seen.is_empty(), "no callback in 3 s");
}
