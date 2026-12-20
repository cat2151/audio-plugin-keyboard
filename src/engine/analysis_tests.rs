use super::*;
use crate::engine::keys::{cc1, word};
use crate::scope_capture::Queue;
use std::sync::Arc;

#[test]
fn the_last_note_on_of_a_block_is_the_one_heard() {
    assert_eq!(last_note_on(&[]), None);
    assert_eq!(
        last_note_on(&[word(60, 100), word(64, 90), word(60, 0), cc1(3)]),
        Some(word(64, 90))
    );
    assert_eq!(last_note_on(&[word(60, 0), cc1(3)]), None);
}

#[test]
fn recorded_frames_are_read_in_order_with_their_note() {
    let queue = Queue::new();
    let mut capture = Capture::new(Arc::clone(&queue));
    let frames: Vec<f32> = (0..64).flat_map(|i| [i as f32, -(i as f32)]).collect();
    record(
        &mut capture,
        &frames[..64],
        2,
        last_note_on(&[word(69, 100)]),
    );
    record(&mut capture, &frames[64..], 2, None);
    for i in 0..64 {
        let sample = queue.pop().unwrap();
        assert_eq!(sample.stereo, [i as f32, -(i as f32)]);
        assert_eq!(sample.serial, i as u64);
        assert_eq!(sample.note, 69);
    }
    assert!(queue.pop().is_none());
}

#[test]
fn a_full_queue_drops_frames_without_waiting_and_the_gap_shows() {
    const FRAMES: usize = 1 << 16;
    let queue = Queue::new();
    let mut capture = Capture::new(Arc::clone(&queue));
    let started = std::time::Instant::now();
    record(&mut capture, &vec![0.5; FRAMES], 1, None);
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    let mut kept = 0;
    while let Some(sample) = queue.pop() {
        assert_eq!(sample.serial, kept);
        kept += 1;
    }
    assert!(kept > 0 && kept < FRAMES as u64);
    record(&mut capture, &[0.25], 1, None);
    let next = queue.pop().unwrap();
    assert_eq!((next.serial, next.stereo), (FRAMES as u64, [0.25, 0.25]));
}

#[test]
fn a_440_hz_sine_peaks_at_440_hz_and_correlates_fully_on_both_sides() {
    const RATE: u32 = 48_000;
    let (mut capture, scope) = crate::scope::Scope::start(RATE).unwrap();
    let frames: Vec<f32> = (0..crate::spectrum::FFT_SIZE)
        .flat_map(|i| {
            let v = 0.5 * (i as f32 * std::f32::consts::TAU * 440.0 / RATE as f32).sin();
            [v, v]
        })
        .collect();
    record(&mut capture, &frames, 2, None);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let (spectrum, lissajous) = loop {
        let correlated = scope.lissajous().filter(|f| f.correlation.is_some());
        if let (Some(spectrum), Some(lissajous)) = (scope.spectrum(), correlated) {
            break (spectrum, lissajous);
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    let bin_hz = RATE as f32 / crate::spectrum::FFT_SIZE as f32;
    for channel in 0..2 {
        let loudest = (0..spectrum.bins.len())
            .max_by(|&a, &b| spectrum.bins[a][channel].total_cmp(&spectrum.bins[b][channel]))
            .unwrap();
        let hz = loudest as f32 * bin_hz;
        assert!((hz - 440.0).abs() <= bin_hz, "{hz} Hz");
    }
    let correlation = lissajous.correlation.unwrap();
    assert!(correlation > 0.99, "{correlation}");
}

/// Where the oscilloscope draws the first rising zero crossing of L, in samples from its left
/// edge, folded into one `period`.
fn drawn_phase(display: &crate::scope::Display, period: f64) -> f64 {
    let n = display.samples.len();
    let crossing = (0..n - 1)
        .find(|&j| display.samples[j][0] <= 0.0 && display.samples[j + 1][0] > 0.0)
        .unwrap();
    let [a, b] = [crossing, crossing + 1].map(|j| f64::from(display.samples[j][0]));
    let at = crossing as f64 + a / (a - b);
    // As the pane draws sample j at j / (n - 1) + shift / n of its width.
    let drawn = (at / (n - 1) as f64 + display.shift_samples / n as f64) * n as f64;
    drawn.rem_euclid(period)
}

/// `b` from `a` the short way round one `period`.
fn apart(a: f64, b: f64, period: f64) -> f64 {
    (b - a + period / 2.0).rem_euclid(period) - period / 2.0
}

/// The window is 4 cycles rounded to whole samples, so it starts a little later in the cycle
/// each time; the drift correction's shift, followed over half a second, takes that back.
#[test]
fn the_oscilloscope_draws_a_steady_note_at_the_same_place_window_after_window() {
    const RATE: u32 = 48_000;
    const CHUNK: usize = 480;
    const SECONDS: usize = 3;
    /// From when on the shift has caught up with the drift.
    const SETTLED: usize = 2 * RATE as usize;
    let period = f64::from(RATE) / 440.0;
    let (mut capture, scope) = crate::scope::Scope::start(RATE).unwrap();
    let wave = |i: usize| {
        let x = i as f64 * std::f64::consts::TAU / period;
        (0.4 * (x.sin() + 0.3 * (2.0 * x).sin())) as f32
    };
    // Each display seen, after how many frames.
    let mut shown: Vec<(usize, std::sync::Arc<crate::scope::Display>)> = vec![];
    for chunk in 0..SECONDS * RATE as usize / CHUNK {
        let frames: Vec<f32> = (chunk * CHUNK..(chunk + 1) * CHUNK)
            .flat_map(|i| [wave(i), wave(i)])
            .collect();
        let note = (chunk == 0).then(|| last_note_on(&[crate::seq::note_on(0, 69, 100)]));
        record(&mut capture, &frames, 2, note.flatten());
        // A chunk may complete no window, and a busy machine may take longer to draw one.
        let fresh = (0..10).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(2));
            (scope.display()).filter(|d| {
                shown
                    .last()
                    .is_none_or(|(_, l)| !std::sync::Arc::ptr_eq(l, d))
            })
        });
        shown.extend(fresh.map(|d| ((chunk + 1) * CHUNK, d)));
    }
    let phases: Vec<(usize, f64)> = (shown.iter())
        .map(|(at, d)| (*at, drawn_phase(d, period)))
        .collect();
    assert!(phases.len() > 100, "{} displays", phases.len());
    for pair in phases.windows(2) {
        let moved = apart(pair[0].1, pair[1].1, period);
        assert!(moved.abs() <= 0.05 * period, "{pair:?}");
    }
    // Uncorrected, the window would move a third of a sample each time, a cycle in 300.
    let settled: Vec<f64> = (phases.iter())
        .filter(|(at, _)| *at >= SETTLED)
        .map(|&(_, p)| p)
        .collect();
    assert!(settled.len() > 20, "{} displays settled", settled.len());
    for &p in &settled {
        let moved = apart(settled[0], p, period);
        assert!(moved.abs() <= 0.05 * period, "{settled:?}");
    }
}
