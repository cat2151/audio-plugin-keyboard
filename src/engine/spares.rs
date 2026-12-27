//! Chains no lane plays, one for each instrument, so a random patch only has to load its state:
//! opening an instrument blocks the UI thread, the only one that may, for up to seconds.
//!
//! Nothing is evicted: a lane that takes a spare gives back the chain it played, so there are
//! never more chains of an instrument than lanes and one spare.
use super::{Engine, RELEASE_TIMEOUT, keys};
use crate::{catalog::drums::SURGE_ID, chain::Chain, chain_settings::Settings};
use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

/// A chain taken off its lane.
pub(super) struct Retired {
    /// The callback count from which the callback no longer renders it.
    pub(super) released: u64,
    pub(super) chain: Chain,
    /// What it plays, for a chain that becomes a spare; any other is destroyed.
    pub(super) spare: Option<Settings>,
}

/// The instrument's plugin; none is Init Saw.
fn plugin_id(settings: &Settings) -> &str {
    settings
        .instrument
        .as_ref()
        .map_or(SURGE_ID, |slot| &slot.plugin.id)
}

/// How long `silence` renders for the reverb to fade.
const FADE: Duration = Duration::from_millis(100);
/// A block this quiet has faded.
const FADED: f32 = 0.0001;

/// Ends every note and the modulation in `chain`, which nothing else renders: it never hears the
/// Note Offs of the keys held when it left its lane. Its reverb fades here, or it would sound
/// when the chain plays again. `false` when it cannot render.
fn silence(chain: &Chain) -> bool {
    /// All Sound Off, which also ends released voices.
    const ALL_SOUND_OFF: u8 = 120;
    // SAFETY: the callback has let go of the chain, and it outlives the reference.
    let mut processor = unsafe { chain.audio_ref() };
    let mut block = [0.0f32; 2048];
    let off: Vec<u32> = (0..128).map(|pitch| keys::word(pitch, 0)).collect();
    let end = [keys::cc(ALL_SOUND_OFF, 0), keys::cc1(0)];
    let ended = [&off[..], &end]
        .iter()
        .all(|words| processor.process(words, &mut block, 2));
    let started = Instant::now();
    let mut faded = 0;
    // An echo is quiet between its repeats.
    while ended && faded < 8 && started.elapsed() < FADE {
        if !processor.process(&[], &mut block, 2) {
            return false;
        }
        let quiet = block.iter().all(|sample| sample.abs() < FADED);
        faded = if quiet { faded + 1 } else { 0 };
    }
    ended
}

impl Engine {
    /// Destroys the retired chains the callback has let go of, or keeps them as spares.
    pub(super) fn collect(&mut self) {
        let callbacks = self.callbacks.load(Ordering::Acquire);
        let (done, waiting) = std::mem::take(&mut self.retired)
            .into_iter()
            .partition(|retired| retired.released <= callbacks);
        self.retired = waiting;
        for Retired { chain, spare, .. } in done {
            if let Some(settings) = spare
                && silence(&chain)
            {
                self.spares.push((settings, chain));
            }
        }
    }

    /// A chain with the plugins of `settings`, waiting for the callback to let go of one that
    /// has just left its lane.
    pub(super) fn take_spare(&mut self, settings: &Settings) -> Option<Chain> {
        let deadline = Instant::now() + RELEASE_TIMEOUT;
        loop {
            self.collect();
            let found = self
                .spares
                .iter()
                .position(|(s, _)| s.same_plugins(settings));
            if let Some(index) = found {
                return Some(self.spares.swap_remove(index).1);
            }
            let leaving = self
                .retired
                .iter()
                .any(|r| r.spare.as_ref().is_some_and(|s| s.same_plugins(settings)));
            if !leaving || Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Opens a spare chain of `settings`, an instrument without effects.
    pub fn add_spare(&mut self, settings: Settings) -> Result<(), String> {
        let chain = Chain::open(self.rate, &settings)?;
        self.spares.push((settings, chain));
        Ok(())
    }

    /// A spare chain of the instrument is open.
    pub fn has_spare(&self, plugin: &str) -> bool {
        let retired = self.retired.iter().filter_map(|r| r.spare.as_ref());
        (self.spares.iter().map(|(settings, _)| settings))
            .chain(retired)
            .any(|settings| plugin_id(settings) == plugin)
    }
}

/// `retune` from `current` to the instrument `plugin` opens no chain. A spare has no effects, so
/// it cannot take the place of a chain with some.
pub fn ready(engine: &Engine, current: &Settings, plugin: &str) -> bool {
    plays(current, plugin) || (current.effects.is_empty() && engine.has_spare(plugin))
}

/// `settings` plays the instrument `plugin`.
pub fn plays(settings: &Settings, plugin: &str) -> bool {
    plugin_id(settings) == plugin
}

#[cfg(test)]
mod native_tests;
