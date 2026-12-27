//! Replaces what a lane plays while the other lanes play on.
use super::{Engine, RELEASE_TIMEOUT, layers::LAYERS, macro_parameters::Bindings, renders, spares};
use crate::chain::Chain;
use crate::i18n;
use std::sync::atomic::Ordering;

impl Engine {
    /// Plays `settings` on `lane`, whose chain plays `current`; the other lanes play on.
    /// The same plugins reload their states in place, others take a spare chain or open a new
    /// one; the chain they replace becomes a spare when it has no effects. On failure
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
            return Err(i18n::t("error_drum_retune").into());
        }
        if current.same_plugins(settings)
            && self.slots[lane].chains.len() == 1
            && self.release(lane)
            && let Some(chain) = self.slots[lane].chains.pop()
        {
            return match chain.reload(self.rate, settings) {
                Ok(chain) => self.place(lane, chain, None),
                // A failed reload has destroyed the chain; `current` plays again.
                Err(error) => {
                    let chain = Chain::open(self.rate, current)
                        .map_err(|reopen| format!("{error}; {reopen}"))?;
                    self.place(lane, chain, None).and(Err(error))
                }
            };
        }
        let spare = self
            .take_spare(settings)
            .map(|chain| chain.reload(self.rate, settings));
        let chain = match spare {
            Some(Ok(chain)) => chain,
            // A failed reload has destroyed the spare.
            Some(Err(_)) | None => Chain::open(self.rate, settings)?,
        };
        let old = current.effects.is_empty().then(|| current.clone());
        self.place(lane, chain, old)
    }

    /// Silences `lane` and waits until no callback renders its chain; `false` when the stream
    /// did not get that far in time, with the lane still rendering.
    pub(super) fn release(&mut self, lane: usize) -> bool {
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

    /// Renders `chain` on `lane`; once released, the chain it replaces becomes a spare of `old`,
    /// what it plays, or is destroyed without it.
    fn place(
        &mut self,
        lane: usize,
        chain: Chain,
        old: Option<crate::chain_settings::Settings>,
    ) -> Result<(), String> {
        self.place_all(lane, vec![chain], false, old)
    }

    /// Renders `chains` on `lane`, as drum rows with `drums`; the chains they replace become
    /// spares of `spare` once released, or are destroyed without it.
    fn place_all(
        &mut self,
        lane: usize,
        chains: Vec<Chain>,
        drums: bool,
        spare: Option<crate::chain_settings::Settings>,
    ) -> Result<(), String> {
        // A new chain has new parameters: the next parameter sweep binds them.
        self.render(lane, renders(&chains), drums, Bindings::default())?;
        let released = self.released_after();
        let slot = &mut self.slots[lane];
        let old = std::mem::replace(&mut slot.chains, chains);
        slot.drums = drums;
        slot.bindings = None;
        slot.failure.store(0, Ordering::Release);
        self.retired
            .extend(old.into_iter().map(|chain| spares::Retired {
                released,
                chain,
                spare: spare.clone(),
            }));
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
        self.place_all(lane, chains, true, None)
    }
}
