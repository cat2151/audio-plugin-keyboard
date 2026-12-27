//! Telling two sounds apart in tests: a chain rendered offline, compared by its spectrogram.
//! Plugins start their oscillators at free phases, so the same patch twice gives waveforms that
//! correlate poorly while their spectra match.
use crate::{chain::Chain, engine::keys::word, spectrum};

pub const RATE: u32 = 48_000;
/// The block the chain was opened for.
const BLOCK: usize = 1024;
/// Bins above this frequency are mostly the noise floor in both sounds, which would make
/// any two sounds look alike.
const TOP_HZ: usize = 10_000;

/// Note On 60 held for one second, stereo, from a chain opened at `RATE`.
pub fn render(chain: &Chain) -> Vec<[f32; 2]> {
    render_after(chain, &[])
}

/// `render`, with `before` sent ahead of the note in its block.
pub fn render_after(chain: &Chain, before: &[u32]) -> Vec<[f32; 2]> {
    let mut first = before.to_vec();
    first.push(word(60, 100));
    render_words(chain, &first, 1)
}

/// `render` with the note released at its end, followed by `seconds` of what rings on.
pub fn render_ringing(chain: &Chain, seconds: u32) -> Vec<[f32; 2]> {
    let mut frames = render(chain);
    frames.extend(render_words(chain, &[word(60, 0)], seconds));
    frames
}

/// `first` sent in the first block, stereo, for `seconds`.
fn render_words(chain: &Chain, first: &[u32], seconds: u32) -> Vec<[f32; 2]> {
    let length = (RATE * seconds) as usize;
    // SAFETY: only this thread renders, and the chain outlives the reference.
    let mut processor = unsafe { chain.audio_ref() };
    let mut block = vec![0.0f32; BLOCK * 2];
    let mut frames = Vec::with_capacity(length);
    while frames.len() < length {
        let words: &[u32] = if frames.is_empty() { first } else { &[] };
        assert!(processor.process(words, &mut block, 2));
        frames.extend(block.chunks(2).map(|frame| [frame[0], frame[1]]));
    }
    frames
}

pub fn peak(frames: &[[f32; 2]]) -> f32 {
    frames
        .iter()
        .flatten()
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}

/// The dB of each bin up to `TOP_HZ`, window after window without overlap.
fn spectrogram(frames: &[[f32; 2]]) -> Vec<f64> {
    let mut analyzer = spectrum::Analyzer::new(RATE);
    let top = TOP_HZ * spectrum::FFT_SIZE / RATE as usize;
    let mut values = vec![];
    for window in frames.as_chunks::<{ spectrum::FFT_SIZE }>().0 {
        for &frame in window {
            analyzer.push(frame);
        }
        let display = analyzer.display().expect("a full window");
        values.extend(
            display.bins[..top]
                .iter()
                .map(|[left, right]| f64::from(left + right) / 2.0),
        );
    }
    values
}

/// Pearson correlation of the two spectrograms: near 1 for the same patch.
pub fn similarity(a: &[[f32; 2]], b: &[[f32; 2]]) -> f64 {
    let (a, b) = (spectrogram(a), spectrogram(b));
    let n = a.len().min(b.len()) as f64;
    let mean = |x: &[f64]| x.iter().sum::<f64>() / n;
    let (ma, mb) = (mean(&a), mean(&b));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(&b) {
        let (x, y) = (x - ma, y - mb);
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    ab / (aa * bb).sqrt()
}

/// A Surge XT factory patch, as the player's catalog prepares it.
pub fn bass() -> (crate::host::PluginKey, Vec<u8>) {
    surge_factory("Basses/Bass 1.fxp")
}

/// The Surge XT factory patch at `path` under its factory folder, as the player's catalog
/// prepares it.
pub fn surge_factory(path: &str) -> (crate::host::PluginKey, Vec<u8>) {
    let surge = crate::chain::default_instrument().unwrap();
    let data = std::env::var_os("ProgramData").expect("ProgramData");
    let patch = std::path::PathBuf::from(data)
        .join("Surge XT/patches_factory")
        .join(path);
    let state = cmrt_patches::prepare_catalog_clap_patch_state(
        &surge.id,
        std::path::Path::new(&surge.bundle_path),
        &patch,
    )
    .unwrap();
    (surge, state)
}
