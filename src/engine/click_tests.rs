use super::*;

const RATE: u32 = 44100;
const BLOCK: usize = 1000;

/// The left channel of `frames` rendered in blocks onto silence, as the engine would.
fn render(click: &Click, frames: usize) -> Vec<f32> {
    let mut out = vec![];
    let mut block = vec![0.0; BLOCK * 2];
    while out.len() < frames {
        block.fill(0.0);
        click.render(&mut block, 2, RATE, Instant::now());
        out.extend(block.chunks(2).map(|f| f[0]));
    }
    out
}

/// Frames where sound starts after at least 10 ms of silence.
fn onsets(samples: &[f32]) -> Vec<usize> {
    let gap = RATE as usize / 100;
    let mut silent = gap;
    let mut found = vec![];
    for (n, s) in samples.iter().enumerate() {
        if *s == 0.0 {
            silent += 1;
        } else {
            if silent >= gap {
                found.push(n);
            }
            silent = 0;
        }
    }
    found
}

fn crossings(samples: &[f32]) -> usize {
    samples
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count()
}

#[test]
fn clicks_fall_on_each_beat_and_the_count_in_ends_on_the_fifth() {
    let click = Click::new();
    // Silent until requested.
    assert!(render(&click, 30_000).iter().all(|s| *s == 0.0));
    assert!(click.origin().is_none());
    click.request(500_000);
    let before = Instant::now();
    let samples = render(&click, 22050 * 9 + 2000);
    let after = Instant::now();
    let found = onsets(&samples);
    assert_eq!(found.len(), 10, "{found:?}");
    for (k, &onset) in found.iter().enumerate() {
        assert!(onset.abs_diff(k * 22050) <= 1, "beat {k}: {onset}");
    }
    // The origin is the fifth click, one 4/4 measure after the first.
    let measure = Duration::from_secs(2);
    let origin = click.origin().unwrap();
    assert!(before + measure <= origin, "{:?}", origin - before);
    assert!(origin <= after + measure);
    let first_block = Duration::from_secs_f64(BLOCK as f64 / f64::from(RATE));
    assert!(origin - before <= measure + first_block + Duration::from_millis(50));
    assert_eq!(found[4], 4 * 22050);
    // Measure heads click higher than the other beats.
    let length = RATE as usize * 30 / 1000;
    let tone = |k: usize| crossings(&samples[found[k]..found[k] + length]);
    assert!(tone(0) > tone(1) * 3 / 2, "{} {}", tone(0), tone(1));
    assert_eq!(tone(0), tone(4));
    assert_eq!(tone(1), tone(2));
}

#[test]
fn a_later_request_keeps_the_running_beat_and_its_origin() {
    let click = Click::new();
    click.request(500_000);
    assert!(render(&click, 500).iter().any(|s| *s != 0.0));
    let origin = click.origin().unwrap();
    click.request(250_000);
    render(&click, 30_000);
    assert_eq!(click.origin(), Some(origin));
}

#[test]
fn stop_silences_the_beat_and_the_next_request_counts_in_again() {
    let click = Click::new();
    click.request(500_000);
    render(&click, 30_000);
    let first = click.origin().unwrap();
    click.stop();
    assert!(!click.requested() && click.origin().is_none());
    assert!(render(&click, 30_000).iter().all(|s| *s == 0.0));
    // Stopped and asked again before the audio thread saw the stop.
    click.request(500_000);
    click.stop();
    click.request(250_000);
    let before = Instant::now();
    let samples = render(&click, 1000);
    assert_eq!(onsets(&samples), [0]);
    let second = click.origin().unwrap();
    // A measure of the new tempo from the new count-in.
    assert!(
        second >= before + Duration::from_secs(1),
        "{:?}",
        second - before
    );
    assert!(second <= Instant::now() + Duration::from_secs(1));
    assert_ne!(second, first);
}
