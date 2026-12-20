//! Opt-in startup measurements, written to the file named by `ENV`. The audio callback only
//! stores a timestamp in an atomic; the UI thread writes the file. Times start at Rust main(),
//! not at process creation, and do not include the output device's latency.
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub const ENV: &str = "AUDIO_PLUGIN_KEYBOARD_STARTUP";
/// A trace still missing a stage is written anyway after this long.
const GIVE_UP: Duration = Duration::from_secs(10);

#[derive(Clone, Copy)]
pub enum Stage {
    Main,
    /// The selected container's chain is open.
    FirstChainReady,
    /// The output stream plays.
    StreamBuilt,
    FirstAudioCallback,
    /// The first callback rendering a chain: a key pressed from now on sounds.
    FirstChainRendered,
    /// The keyboard window has run its first frame, so it can take keys.
    FirstFrame,
    /// No container's chain is still waiting to open.
    AllChainsReady,
    /// Not on the way to the first sound: each is stamped when it first happens.
    CatalogRequested,
    HistoryRead,
    HelpShown,
    ResidentRequested,
}

const NAMES: [&str; 11] = [
    "main",
    "first_chain_ready",
    "stream_built",
    "first_audio_callback",
    "first_chain_rendered",
    "first_frame",
    "all_chains_ready",
    "catalog_requested",
    "history_read",
    "help_shown",
    "resident_requested",
];

/// Written once these are stamped.
const AWAITED: [Stage; 3] = [
    Stage::FirstChainRendered,
    Stage::FirstFrame,
    Stage::AllChainsReady,
];

struct Trace {
    start: Instant,
    path: PathBuf,
    /// Microseconds since `start` plus one; zero is not stamped yet.
    stamps: [AtomicU64; NAMES.len()],
    written: AtomicBool,
}

static TRACE: OnceLock<Trace> = OnceLock::new();

/// Starts the trace at `start` when `ENV` names a file; otherwise every call does nothing.
pub fn init(start: Instant) {
    let Some(path) = std::env::var_os(ENV).filter(|p| !p.is_empty()) else {
        return;
    };
    let _ = TRACE.set(Trace {
        start,
        path: path.into(),
        stamps: std::array::from_fn(|_| AtomicU64::new(0)),
        written: AtomicBool::new(false),
    });
    mark(Stage::Main);
}

/// Stamps `stage` the first time; later calls keep the first stamp. Safe on the audio thread.
pub fn mark(stage: Stage) {
    let Some(trace) = TRACE.get() else { return };
    let stamp = &trace.stamps[stage as usize];
    if stamp.load(Ordering::Relaxed) == 0 {
        let micros = trace.start.elapsed().as_micros() as u64 + 1;
        let _ = stamp.compare_exchange(0, micros, Ordering::Relaxed, Ordering::Relaxed);
    }
}

/// Call from the UI thread each frame: writes the file once the awaited stages are stamped
/// or `GIVE_UP` has passed. `true` while the trace waits to be written.
pub fn flush_if_ready() -> bool {
    let Some(trace) = TRACE.get() else {
        return false;
    };
    if trace.written.load(Ordering::Relaxed) {
        return false;
    }
    let stamped = |s: Stage| trace.stamps[s as usize].load(Ordering::Relaxed) != 0;
    if !AWAITED.into_iter().all(stamped) && trace.start.elapsed() < GIVE_UP {
        return true;
    }
    flush();
    false
}

/// Writes the file now, once: `<ms>,<stage>` lines in time order, then the missing stages.
pub fn flush() {
    let Some(trace) = TRACE.get() else { return };
    if trace.written.swap(true, Ordering::Relaxed) {
        return;
    }
    let stamps: Vec<u64> = trace
        .stamps
        .iter()
        .map(|s| s.load(Ordering::Relaxed))
        .collect();
    if let Err(error) = std::fs::write(&trace.path, report(&stamps)) {
        eprintln!("startup trace {}: {error}", trace.path.display());
    }
}

fn report(stamps: &[u64]) -> String {
    let mut rows: Vec<(u64, &str)> = NAMES
        .iter()
        .zip(stamps)
        .filter(|&(_, &micros)| micros != 0)
        .map(|(name, &micros)| (micros - 1, *name))
        .collect();
    rows.sort_by_key(|row| row.0);
    let mut text = String::from("# Times from Rust main().\nelapsed_ms,stage\n");
    for (micros, name) in rows {
        text.push_str(&format!("{:.3},{name}\n", micros as f64 / 1000.0));
    }
    for (name, _) in NAMES.iter().zip(stamps).filter(|&(_, &m)| m == 0) {
        text.push_str(&format!("# missing: {name}\n"));
    }
    text
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_report_lists_stamped_stages_in_time_order_and_then_the_missing() {
        let mut stamps = [0u64; super::NAMES.len()];
        stamps[super::Stage::Main as usize] = 1;
        stamps[super::Stage::StreamBuilt as usize] = 2_501;
        stamps[super::Stage::FirstChainReady as usize] = 1_001;
        let report = super::report(&stamps);
        let lines: Vec<&str> = report.lines().collect();
        assert_eq!(
            lines[1..5],
            [
                "elapsed_ms,stage",
                "0.000,main",
                "1.000,first_chain_ready",
                "2.500,stream_built"
            ]
        );
        assert!(lines.contains(&"# missing: history_read"));
        assert!(!report.contains("# missing: main"));
    }
}
