//! How far apart in loudness random patches are, with and without the gain; silent.
use crate::{
    auto_gain::{AutoGain, Limiter},
    catalog::{self, Choice},
    chain::Chain,
    chain_settings::Settings,
    engine::keys::word,
    native_test::native,
    sound_test::{RATE, peak},
};
use rand::{SeedableRng, rngs::StdRng};

const FRAMES: usize = 480;
/// Blocks a chord is held, and blocks until the next patch.
const HELD: usize = 80;
const BLOCKS: usize = 110;

/// The loudest 400 ms, in dB.
fn loudness(frames: &[[f32; 2]]) -> f32 {
    let power = |window: &[[f32; 2]]| {
        window.iter().flatten().map(|s| s * s).sum::<f32>() / (window.len() * 2) as f32
    };
    let window = RATE as usize * 2 / 5;
    let loudest = (frames.windows(window).step_by(FRAMES)).fold(0.0, |max, w| power(w).max(max));
    10.0 * loudest.max(1e-12).log10()
}

/// The distance from the 20th to the 80th percentile, and the loudest, of those that sounded.
/// Farther out are patches whose samples load in time in one run and not in the next.
fn spread(mut levels: Vec<f32>) -> (f32, f32) {
    levels.retain(|level| *level > -60.0);
    levels.sort_by(f32::total_cmp);
    let at = |part: usize| levels[(levels.len() - 1) * part / 10];
    (at(8) - at(2), at(10))
}

#[test]
#[ignore = "requires cmrt's patch catalog and its installed instruments"]
fn random_patches_are_about_equally_loud() {
    native(|| {
        let loaded = catalog::load().unwrap();
        let mut rng = StdRng::seed_from_u64(7);
        let (mut gain, mut limiter) = (AutoGain::new(RATE), Limiter::new(RATE));
        let (mut raw, mut heard) = (vec![], vec![]);
        let on = [60, 64, 67].map(|pitch| word(pitch, 100));
        let off = [60, 64, 67].map(|pitch| word(pitch, 0));
        for _ in 0..40 {
            let patch = catalog::choose(&loaded.candidates, Choice::All, None, &mut rng).unwrap();
            let settings = Settings {
                instrument: Some(patch.prepare().unwrap()),
                ..Settings::default()
            };
            let chain = Chain::open(RATE, &settings).unwrap();
            // SAFETY: only this thread renders, and the chain outlives the reference.
            let mut processor = unsafe { chain.audio_ref() };
            gain.forget();
            let (mut before, mut after) = (vec![], vec![]);
            for n in 0..BLOCKS {
                let words: &[u32] = match n {
                    0 => &on,
                    HELD => &off,
                    _ => &[],
                };
                let mut block = [0.0f32; FRAMES * 2];
                assert!(processor.process(words, &mut block, 2));
                before.extend_from_slice(block.as_chunks::<2>().0);
                gain.process(&mut block, 2, words.iter().copied(), false);
                limiter.process(&mut block, 2);
                after.extend_from_slice(block.as_chunks::<2>().0);
            }
            assert!(peak(&after) <= 0.892, "{}", patch.display);
            raw.push(loudness(&before));
            heard.push(loudness(&after));
        }
        let ((raw, raw_loudest), (heard, loudest)) = (spread(raw), spread(heard));
        println!("spread {raw:.1} -> {heard:.1} dB, loudest {raw_loudest:.1} -> {loudest:.1} dB");
        assert!(heard < raw * 0.75, "{raw} dB became {heard} dB");
        assert!(loudest < raw_loudest - 6.0);
    });
}
