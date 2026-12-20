//! Metronome clicks synthesized on the audio thread, which also fixes the loop origin.
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

const LENGTH: Duration = Duration::from_millis(30);
const AMPLITUDE: f32 = 0.3;
const BEATS_PER_MEASURE: u64 = 4;
/// Frames are counted only after the first click.
const IDLE: u64 = u64::MAX;

pub struct Click {
    /// What `origin` counts from.
    epoch: Instant,
    /// Microseconds per quarter note, set with the request.
    tempo: AtomicU32,
    requested: AtomicBool,
    /// Requests so far; a new one starts a new count-in.
    requests: AtomicU64,
    /// The request the audio thread clicks for; written by the audio thread only.
    clicking: AtomicU64,
    /// Frames since the first click; written by the audio thread only.
    position: AtomicU64,
    /// Nanoseconds from `epoch` to the end of the count-in, as seen by the audio thread;
    /// 0 until it has played the first click.
    origin: AtomicU64,
}

impl Default for Click {
    fn default() -> Self {
        Self::new()
    }
}

impl Click {
    pub fn new() -> Self {
        Self {
            epoch: Instant::now(),
            tempo: AtomicU32::new(0),
            requested: AtomicBool::new(false),
            requests: AtomicU64::new(0),
            clicking: AtomicU64::new(0),
            position: AtomicU64::new(IDLE),
            origin: AtomicU64::new(0),
        }
    }

    /// The next audio block starts one measure of count-in, then keeps the beat until `stop`.
    pub fn request(&self, tempo: u32) {
        if self.requested.load(Ordering::Acquire) {
            return;
        }
        self.origin.store(0, Ordering::Relaxed);
        self.tempo.store(tempo, Ordering::Relaxed);
        self.requests.fetch_add(1, Ordering::Release);
        self.requested.store(true, Ordering::Release);
    }

    /// Silences the beat; the next request counts in again.
    pub fn stop(&self) {
        self.requested.store(false, Ordering::Release);
        self.origin.store(0, Ordering::Relaxed);
    }

    pub fn requested(&self) -> bool {
        self.requested.load(Ordering::Acquire)
    }

    /// The end of the count-in, once the audio thread has played its first click.
    pub fn origin(&self) -> Option<Instant> {
        if !self.requested() {
            return None;
        }
        match self.origin.load(Ordering::Acquire) {
            0 => None,
            nanos => Some(self.epoch + Duration::from_nanos(nanos)),
        }
    }

    /// Adds clicks to interleaved `out`, whose first frame is rendered at `now`.
    pub fn render(&self, out: &mut [f32], channels: usize, rate: u32, now: Instant) {
        if !self.requested.load(Ordering::Acquire) {
            self.position.store(IDLE, Ordering::Relaxed);
            return;
        }
        let tempo = self.tempo.load(Ordering::Relaxed);
        let requests = self.requests.load(Ordering::Acquire);
        let mut position = self.position.load(Ordering::Relaxed);
        if position == IDLE || requests != self.clicking.load(Ordering::Relaxed) {
            if tempo == 0 {
                return;
            }
            // Output latency is not compensated.
            let measure = Duration::from_micros(u64::from(tempo) * BEATS_PER_MEASURE);
            let origin = (now + measure).saturating_duration_since(self.epoch);
            self.origin
                .store((origin.as_nanos() as u64).max(1), Ordering::Release);
            self.clicking.store(requests, Ordering::Relaxed);
            position = 0;
        }
        let beat = f64::from(tempo) * f64::from(rate) / 1e6;
        let length = (LENGTH.as_secs_f64() * f64::from(rate)) as u64;
        let channels = channels.max(1);
        for (n, frame) in out.chunks_mut(channels).enumerate() {
            let p = position + n as u64;
            let mut k = (p as f64 / beat).floor() as u64;
            if ((k as f64) * beat).round() as u64 > p {
                k -= 1;
            } else if (((k + 1) as f64) * beat).round() as u64 <= p {
                k += 1;
            }
            let offset = p - ((k as f64) * beat).round() as u64;
            if offset >= length {
                continue;
            }
            let pitch = if k.is_multiple_of(BEATS_PER_MEASURE) {
                1760.0
            } else {
                880.0
            };
            let t = (offset + 1) as f32 / rate as f32;
            let envelope = 1.0 - offset as f32 / length as f32;
            let sample = AMPLITUDE * envelope * (std::f32::consts::TAU * pitch * t).sin();
            for s in frame {
                *s += sample;
            }
        }
        self.position
            .store(position + (out.len() / channels) as u64, Ordering::Relaxed);
    }
}

#[cfg(test)]
#[path = "click_tests.rs"]
mod tests;
