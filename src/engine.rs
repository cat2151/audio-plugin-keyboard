//! One output stream that renders every container's chain, sums them, and adds the metronome.
//! The UI thread owns the chains; the audio callback holds only their processor handles.
pub mod analysis;
pub mod click;
pub mod keys;
pub mod layers;
pub mod macro_parameters;
mod output;
pub mod phrase;
pub mod probe;

use crate::{chain::Chain, plugin_module::open_chain};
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
    retired: Vec<(u64, Chain)>,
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
        let mut words = [0u32; WORDS_PER_BLOCK];
        let mut routed = [0u32; WORDS_PER_BLOCK];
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
                    for chunk in data.chunks_mut(MAX_BLOCK_FRAMES * channels) {
                        chunk.fill(0.0);
                        let scratch = &mut scratch[..chunk.len()];
                        let mut note_on = None;
                        for lane in &mut lanes {
                            let (index, bindings) = (lane.index, &lane.bindings);
                            let count = match lane.queue.try_lock() {
                                Ok(mut keys) => {
                                    if bindings.iter().any(Option::is_some) {
                                        lane.levels = keys.parameter_levels(now, |n, level| {
                                            if let Some(probe) = &probe
                                                && bindings[n - 1].is_some()
                                            {
                                                probe.macro_level(now, index, n, level);
                                            }
                                        });
                                    }
                                    keys.take(now, &mut words)
                                }
                                Err(_) => 0,
                            };
                            note_on = analysis::last_note_on(&words[..count]).or(note_on);
                            if let Some(probe) = &probe {
                                for &word in &words[..count] {
                                    probe.word(now, lane.index, word);
                                }
                            }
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
                                let words = if lane.drums {
                                    let n = layers::route(&words[..count], row, &mut routed);
                                    &routed[..n]
                                } else {
                                    &words[..count]
                                };
                                if render.process(words, scratch, channels) {
                                    for (sum, sample) in chunk.iter_mut().zip(scratch.iter()) {
                                        *sum += sample;
                                    }
                                }
                            }
                        }
                        metronome.render(chunk, channels, rate, now);
                        if let Some(capture) = &mut capture {
                            analysis::record(capture, chunk, channels, note_on);
                        }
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

    /// Plays `settings` on `lane`, whose chain plays `current`; the other lanes play on.
    /// The same plugins reload their states in place, others open a new chain. On failure
    /// `lane` keeps `current`.
    pub fn retune(
        &mut self,
        lane: usize,
        current: &crate::chain_settings::Settings,
        settings: &crate::chain_settings::Settings,
    ) -> Result<(), String> {
        if lane >= self.slots.len() {
            return Err(format!("no instrument on lane {lane}"));
        }
        if self.slots[lane].drums {
            return Err("drumの行の音色は差し替えられません".into());
        }
        if current.same_plugins(settings)
            && self.slots[lane].chains.len() == 1
            && self.release(lane)
            && let Some(chain) = self.slots[lane].chains.pop()
        {
            return match chain.reload(self.rate, settings) {
                Ok(chain) => self.place(lane, chain),
                // A failed reload has destroyed the chain; `current` plays again.
                Err(error) => {
                    let chain = open_chain(self.rate, current)
                        .map_err(|reopen| format!("{error}; {reopen}"))?;
                    self.place(lane, chain).and(Err(error))
                }
            };
        }
        let chain = open_chain(self.rate, settings)?;
        self.place(lane, chain)
    }

    /// Silences `lane` and waits until no callback renders its chain; `false` when the stream
    /// did not get that far in time, with the lane still rendering.
    fn release(&mut self, lane: usize) -> bool {
        let released = self.released_after();
        let slot = &self.slots[lane];
        let drums = slot.drums;
        if self
            .render(lane, renders(&[]), drums, Bindings::default())
            .is_err()
        {
            return false;
        }
        let deadline = std::time::Instant::now() + RELEASE_TIMEOUT;
        while self.callbacks.load(Ordering::Acquire) < released {
            if std::time::Instant::now() >= deadline {
                let bindings = slot.bindings.unwrap_or_default();
                let _ = self.render(lane, renders(&slot.chains), drums, bindings);
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        true
    }

    /// Renders `chain` on `lane`; the chain it replaces is destroyed once released.
    fn place(&mut self, lane: usize, chain: Chain) -> Result<(), String> {
        self.place_all(lane, vec![chain], false)
    }

    /// Renders `chains` on `lane`, as drum rows with `drums`; the chains they replace are
    /// destroyed once released.
    fn place_all(&mut self, lane: usize, chains: Vec<Chain>, drums: bool) -> Result<(), String> {
        // A new chain has new parameters: the next parameter sweep binds them.
        self.render(lane, renders(&chains), drums, Bindings::default())?;
        let released = self.released_after();
        let slot = &mut self.slots[lane];
        let old = std::mem::replace(&mut slot.chains, chains);
        slot.drums = drums;
        slot.bindings = None;
        slot.failure.store(0, Ordering::Release);
        self.retired
            .extend(old.into_iter().map(|chain| (released, chain)));
        // The new instruments have not heard the CC1 the old ones had.
        slot.queue.lock().unwrap().resend();
        Ok(())
    }

    /// Plays the drum rows on `lane`: each chain of `chains`, Kick to Percussion, plays its
    /// row's note at the row's output pitch. The other lanes play on.
    pub fn drums(&mut self, lane: usize, chains: Vec<Chain>) -> Result<(), String> {
        if lane >= self.slots.len() || chains.len() != LAYERS {
            return Err(format!("no drum rows for lane {lane}"));
        }
        self.place_all(lane, chains, true)
    }

    /// Opens a chain at the stream's rate, to hand to `drums`.
    pub fn open_chain(&self, settings: &crate::chain_settings::Settings) -> Result<Chain, String> {
        open_chain(self.rate, settings)
    }

    /// Opens a chain at the stream's rate and adds it; the other lanes play on meanwhile.
    pub fn open(&mut self, settings: &crate::chain_settings::Settings) -> Result<usize, String> {
        let chain = open_chain(self.rate, settings)?;
        self.add(chain)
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

    /// Call once per UI frame: plugin main-thread callbacks are delivered from here.
    /// Also destroys the replaced chains the callback has let go of.
    pub fn pump(&mut self) {
        for chain in self.slots.iter().flat_map(|slot| &slot.chains) {
            chain.pump();
        }
        let callbacks = self.callbacks.load(Ordering::Acquire);
        self.retired.retain(|(released, _)| *released > callbacks);
        self.retired_analyses
            .retain(|(released, _)| *released > callbacks);
    }
}

#[cfg(test)]
mod native_tests;

#[cfg(test)]
mod jc303_native_tests;
