//! One output stream that renders every container's chain, brings each to the same loudness,
//! sums them, adds the metronome, and limits the sum.
//! The UI thread owns the chains; the audio callback holds only their processor handles.
pub mod analysis;
pub mod arpeggio;
pub mod click;
pub mod keys;
pub mod layers;
pub mod macro_parameters;
mod output;
pub mod phrase;
pub mod probe;
mod retune;
pub mod spares;

use crate::auto_gain::{AutoGain, Limiter};
use crate::chain::Chain;
use cpal::traits::{DeviceTrait, StreamTrait};
use keys::{Keys, Queue};
use layers::LAYERS;
use macro_parameters::Bindings;
pub use output::Output;
use probe::Probe;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicI32, AtomicU64, Ordering},
    mpsc,
};

/// The largest block handed to a plugin at once. Longer callbacks render in several blocks.
pub const MAX_BLOCK_FRAMES: usize = 1024;
/// Lanes the callback can hold without allocating.
pub const MAX_LANES: usize = 32;
/// UMP words one lane takes per block; the rest wait for the next block.
const WORDS_PER_BLOCK: usize = 128;

/// How long `retune` waits for the callback to let go of a chain it reloads.
const RELEASE_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// What the callback renders for one lane's chains; none while a chain is being reloaded.
type Renders = [Option<crate::host::ProcessorRef>; LAYERS];

/// The callback's handles of `chains`.
fn renders(chains: &[Chain]) -> Renders {
    // SAFETY: the stream, the only renderer, is dropped before the slots and `retired`.
    std::array::from_fn(|i| chains.get(i).map(|chain| unsafe { chain.audio_ref() }))
}

struct Lane {
    index: usize,
    renders: Renders,
    /// Each chain plays one drum row (`layers::route`); otherwise the one chain plays all.
    drums: bool,
    queue: Queue,
    bindings: Bindings,
    /// The parameter Macros' values last taken from `queue`.
    levels: [Option<u8>; crate::keyboard::macros::MACROS],
    /// `Keys::percussion`, last taken from `queue`.
    percussion: bool,
    gain: AutoGain,
    /// The code of a parameter send that failed, for the UI thread; 0 for none.
    failure: Arc<AtomicI32>,
}

/// A change the callback picks up at the start of its next run.
enum Change {
    Add(Lane),
    Render {
        index: usize,
        renders: Renders,
        drums: bool,
        bindings: Bindings,
    },
    /// Where the played frames go for the analysis panes; none stops recording them.
    Capture(Option<crate::scope_capture::Capture>),
}

struct Slot {
    /// One instrument, or the drum rows; empty only inside `retune`, while the chain reloads.
    chains: Vec<Chain>,
    drums: bool,
    queue: Queue,
    /// The chain's Macro parameters; `None` until a parameter sweep first needs them.
    bindings: Option<Bindings>,
    failure: Arc<AtomicI32>,
}

const STOPPED: &str = "the audio stream has stopped";

/// Field order matters: the stream stops before the chains it renders are destroyed.
pub struct Engine {
    _stream: cpal::Stream,
    rate: u32,
    changes: mpsc::Sender<Change>,
    slots: Vec<Slot>,
    /// Chains replaced on their lanes, kept until the callback count passes theirs.
    retired: Vec<spares::Retired>,
    /// Open chains no lane plays, with what each plays.
    spares: Vec<(crate::chain_settings::Settings, Chain)>,
    /// Callbacks finished so far.
    callbacks: Arc<AtomicU64>,
    /// What the analysis panes read while one is open.
    analysis: Option<crate::scope::Scope>,
    /// Stopped analyses, kept until the callback count passes theirs so that their queue,
    /// which the callback held, is freed here and not on the audio thread.
    retired_analyses: Vec<(u64, crate::scope::Scope)>,
}

impl Engine {
    /// Starts the stream with no lanes; `add` hands chains to it while it plays. `metronome`
    /// is mixed in after them.
    pub fn start(
        output: &Output,
        probe: Option<Arc<Probe>>,
        metronome: Arc<click::Click>,
    ) -> Result<Self, String> {
        let rate = output.sample_rate();
        let channels = usize::from(output.config.channels);
        let (sender, receiver) = mpsc::channel::<Change>();
        let callbacks = Arc::new(AtomicU64::new(0));
        let finished = callbacks.clone();
        let mut lanes: Vec<Lane> = Vec::with_capacity(MAX_LANES);
        let mut scratch = vec![0.0f32; MAX_BLOCK_FRAMES * channels];
        let mut played = vec![0.0f32; MAX_BLOCK_FRAMES * channels];
        let mut limiter = Limiter::new(rate);
        let mut words = [0u32; WORDS_PER_BLOCK];
        let mut routed = [0u32; WORDS_PER_BLOCK];
        let mut ticks = arpeggio::Ticks::default();
        // Frames rendered so far.
        let mut frame = 0u64;
        let mut capture: Option<crate::scope_capture::Capture> = None;
        let mut parameters = [Default::default(); crate::keyboard::macros::MACROS];
        let stream = output
            .device
            .build_output_stream(
                &output.config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    // Audio thread: no allocation and no blocking lock.
                    while let Ok(change) = receiver.try_recv() {
                        match change {
                            // `add` keeps the count within the capacity.
                            Change::Add(lane) if lanes.len() < MAX_LANES => lanes.push(lane),
                            Change::Add(_) => {}
                            Change::Render {
                                index,
                                renders,
                                drums,
                                bindings,
                            } => {
                                if let Some(lane) = lanes.get_mut(index) {
                                    (lane.renders, lane.drums) = (renders, drums);
                                    lane.bindings = bindings;
                                    lane.gain.forget();
                                }
                            }
                            // The one replaced keeps its queue alive: `analyze` retires it.
                            Change::Capture(next) => capture = next,
                        }
                    }
                    crate::startup::mark(crate::startup::Stage::FirstAudioCallback);
                    if !lanes.is_empty() {
                        crate::startup::mark(crate::startup::Stage::FirstChainRendered);
                    }
                    let now = std::time::Instant::now();
                    let begin = frame;
                    for chunk in data.chunks_mut(MAX_BLOCK_FRAMES * channels) {
                        chunk.fill(0.0);
                        let block = arpeggio::Block {
                            frame,
                            frames: chunk.len() / channels,
                            rate,
                            now,
                        };
                        let mut note_on = None;
                        for lane in &mut lanes {
                            let (index, bindings) = (lane.index, &lane.bindings);
                            let count = match lane.queue.try_lock() {
                                Ok(mut keys) => {
                                    lane.percussion = keys.percussion;
                                    if bindings.iter().any(Option::is_some) {
                                        lane.levels = keys.parameter_levels(now, |n, level| {
                                            if let Some(probe) = &probe
                                                && bindings[n - 1].is_some()
                                            {
                                                probe.macro_level(now, index, n, level);
                                            }
                                        });
                                    }
                                    keys.block(&block, &mut words, &mut ticks)
                                }
                                Err(_) => {
                                    ticks.clear();
                                    0
                                }
                            };
                            note_on = analysis::last_note_on(&words[..count]).or(note_on);
                            for (at, word) in ticks.later() {
                                note_on = analysis::last_note_on(&[word]).or(note_on);
                                if let Some(probe) = &probe {
                                    let past = frame - begin + at as u64;
                                    let at = now + arpeggio::length(past, rate);
                                    probe.word(at, lane.index, word);
                                }
                            }
                            if let Some(probe) = &probe {
                                for &word in &words[..count] {
                                    probe.word(now, lane.index, word);
                                }
                            }
                            let played = &mut played[..chunk.len()];
                            played.fill(0.0);
                            for (row, render) in lane.renders.iter_mut().enumerate() {
                                let Some(render) = render else {
                                    continue;
                                };
                                if let Err(code) = macro_parameters::send(
                                    render,
                                    &lane.bindings,
                                    lane.levels,
                                    &mut parameters,
                                ) {
                                    // The lane plays on without its Macros.
                                    lane.bindings = Default::default();
                                    lane.failure.store(code, Ordering::Release);
                                }
                                for (part, words) in ticks.cut(&words[..count], block.frames) {
                                    let words = if lane.drums {
                                        let n = layers::route(words, row, &mut routed);
                                        &routed[..n]
                                    } else {
                                        words
                                    };
                                    let part = part.start * channels..part.end * channels;
                                    let scratch = &mut scratch[..part.len()];
                                    if render.process(words, scratch, channels) {
                                        for (sum, sample) in played[part].iter_mut().zip(scratch) {
                                            *sum += *sample;
                                        }
                                    }
                                }
                            }
                            let words = words[..count].iter().copied();
                            let words = words.chain(ticks.later().map(|(_, word)| word));
                            lane.gain.process(played, channels, words, lane.percussion);
                            for (sum, sample) in chunk.iter_mut().zip(played) {
                                *sum += *sample;
                            }
                        }
                        metronome.render(chunk, channels, rate, now);
                        limiter.process(chunk, channels);
                        if let Some(capture) = &mut capture {
                            analysis::record(capture, chunk, channels, note_on);
                        }
                        frame += block.frames as u64;
                    }
                    if let Some(probe) = &probe {
                        let peak = data.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
                        probe.peak(now, peak);
                    }
                    finished.fetch_add(1, Ordering::Release);
                },
                |err| eprintln!("audio stream error: {err}"),
                None,
            )
            .map_err(|e| format!("cannot open the audio stream: {e}"))?;
        stream
            .play()
            .map_err(|e| format!("cannot start the audio stream: {e}"))?;
        Ok(Self {
            _stream: stream,
            rate,
            changes: sender,
            slots: Vec::new(),
            retired: Vec::new(),
            spares: Vec::new(),
            callbacks,
            analysis: None,
            retired_analyses: Vec::new(),
        })
    }

    /// Hands `chain` to the running stream without interrupting the other lanes; returns
    /// the lane that `send` addresses.
    pub fn add(&mut self, chain: Chain) -> Result<usize, String> {
        if self.slots.len() >= MAX_LANES {
            return Err(format!("at most {MAX_LANES} instruments can play at once"));
        }
        let index = self.slots.len();
        let queue: Queue = Arc::new(Mutex::new(Keys::default()));
        let failure = Arc::new(AtomicI32::new(0));
        let chains = vec![chain];
        self.changes
            .send(Change::Add(Lane {
                index,
                renders: renders(&chains),
                drums: false,
                queue: queue.clone(),
                bindings: Default::default(),
                levels: Default::default(),
                percussion: false,
                gain: AutoGain::new(self.rate),
                failure: failure.clone(),
            }))
            .map_err(|_| STOPPED)?;
        self.slots.push(Slot {
            chains,
            drums: false,
            queue,
            bindings: None,
            failure,
        });
        Ok(index)
    }

    /// The callback count after which no callback can still hold what it held before now:
    /// the one running may finish with it, and the next picks up the change first.
    fn released_after(&self) -> u64 {
        self.callbacks.load(Ordering::Acquire) + 2
    }

    /// Hands `renders` to `lane` in the callback.
    fn render(
        &self,
        lane: usize,
        renders: Renders,
        drums: bool,
        bindings: Bindings,
    ) -> Result<(), String> {
        self.changes
            .send(Change::Render {
                index: lane,
                renders,
                drums,
                bindings,
            })
            .map_err(|_| STOPPED.into())
    }

    /// Opens a chain at the stream's rate, to hand to `drums`.
    pub fn open_chain(&self, settings: &crate::chain_settings::Settings) -> Result<Chain, String> {
        Chain::open(self.rate, settings)
    }

    /// Opens a chain at the stream's rate and adds it; the other lanes play on meanwhile.
    pub fn open(&mut self, settings: &crate::chain_settings::Settings) -> Result<usize, String> {
        let chain = Chain::open(self.rate, settings)?;
        self.add(chain)
    }

    /// Switches the effects' bypasses of `settings`, which the chain of `lane` plays otherwise,
    /// without cutting what sounds.
    pub fn set_bypass(
        &self,
        lane: usize,
        settings: &crate::chain_settings::Settings,
    ) -> Result<(), String> {
        match self.slots.get(lane).map(|slot| slot.chains.as_slice()) {
            Some([chain]) => chain.set_bypass(settings),
            _ => Err(format!("no effects on lane {lane}")),
        }
    }

    /// Queues UMP words for `lane`'s next block; unknown lanes drop them.
    pub fn send(&self, lane: usize, words: &[u32]) {
        if let Some(slot) = self.slots.get(lane) {
            slot.queue.lock().unwrap().words.extend(words);
        }
    }

    /// Changes the phrase `lane` repeats; unknown lanes ignore it.
    pub fn phrase(&self, lane: usize, command: phrase::Command) {
        if let Some(slot) = self.slots.get(lane) {
            slot.queue.lock().unwrap().phrase(command);
        }
    }

    /// Changes the history entry `lane` auditions beside its phrase; unknown lanes ignore it.
    pub fn audition(&self, lane: usize, command: phrase::Command) {
        if let Some(slot) = self.slots.get(lane) {
            slot.queue.lock().unwrap().audition(command);
        }
    }

    /// Plays `modulation` on `lane`'s CC1, its sweep started at `sweep`; unknown lanes ignore it.
    pub fn modulate(
        &self,
        lane: usize,
        sweep: Option<std::time::Instant>,
        modulation: crate::recording::Modulation,
    ) {
        if let Some(slot) = self.slots.get(lane) {
            slot.queue.lock().unwrap().modulate(sweep, modulation);
        }
    }

    /// The notes of `lane` are different drums, whose balance its auto gain keeps; unknown lanes
    /// ignore it.
    pub fn percussion(&self, lane: usize, on: bool) {
        if let Some(slot) = self.slots.get(lane) {
            slot.queue.lock().unwrap().percussion = on;
        }
    }

    /// Call once per UI frame: plugin main-thread callbacks are delivered from here.
    /// Also collects the replaced chains the callback has let go of.
    pub fn pump(&mut self) {
        for chain in self.slots.iter().flat_map(|slot| &slot.chains) {
            chain.pump();
        }
        for (_, chain) in &self.spares {
            chain.pump();
        }
        self.collect();
        let callbacks = self.callbacks.load(Ordering::Acquire);
        self.retired_analyses
            .retain(|(released, _)| *released > callbacks);
    }
}

#[cfg(test)]
mod auto_gain_native_tests;
#[cfg(test)]
mod native_tests;

#[cfg(test)]
mod jc303_native_tests;
