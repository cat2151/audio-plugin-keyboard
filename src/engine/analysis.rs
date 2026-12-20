//! What the analysis panes see of the output: the callback records every frame it plays, after
//! the chains and the metronome are summed, into cat-plugin-player's oscilloscope queue, and
//! its worker thread turns them into the oscilloscope, Lissajous and spectrum displays.
use super::{Change, Engine, STOPPED};
use crate::scope_capture::Capture;

/// The last Note On of `words`, which the oscilloscope sizes its window to; the words of a
/// block all start at its first frame, so earlier ones would be replaced at once.
pub fn last_note_on(words: &[u32]) -> Option<u32> {
    words
        .iter()
        .rev()
        .copied()
        .find(|word| word & 0xFFF0_0000 == 0x2090_0000 && word & 0x7F != 0)
}

/// Adds `frames` of `channels` to `capture`, with `note_on` heard at their first frame.
pub fn record(capture: &mut Capture, frames: &[f32], channels: usize, note_on: Option<u32>) {
    capture.record(frames, channels, note_on.as_slice());
}

impl Engine {
    /// Starts recording what the stream plays for the analysis panes, or stops it; the
    /// panes read the result from `analysis`.
    pub fn analyze(&mut self, on: bool) -> Result<(), String> {
        if on == self.analysis.is_some() {
            return Ok(());
        }
        if on {
            let (capture, scope) = crate::scope::Scope::start(self.rate)?;
            self.changes
                .send(Change::Capture(Some(capture)))
                .map_err(|_| STOPPED)?;
            self.analysis = Some(scope);
        } else if let Some(scope) = self.analysis.take() {
            let released = self.released_after();
            // A stopped stream holds no capture, so the scope can go with the others.
            let _ = self.changes.send(Change::Capture(None));
            self.retired_analyses.push((released, scope));
        }
        Ok(())
    }

    /// What the analysis panes show, while `analyze` has it on.
    pub fn analysis(&self) -> Option<&crate::scope::Scope> {
        self.analysis.as_ref()
    }
}

#[cfg(test)]
#[path = "analysis_tests.rs"]
mod tests;
