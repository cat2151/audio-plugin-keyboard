//! Opt-in output diagnostics: the audio callback stores records in a fixed ring of atomics,
//! and the UI thread drains them into the file named by `ENV`.
use eframe::egui;
use std::{
    io::Write,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

pub const ENV: &str = "AUDIO_PLUGIN_KEYBOARD_PROBE";
const CAPACITY: usize = 1 << 14;
const PEAK: u64 = 0;
const WORD: u64 = 1;
const MACRO: u64 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Record {
    /// The largest absolute sample of one callback.
    Peak { micros: u64, peak: f32 },
    /// A UMP word handed to a lane's chain.
    Word { micros: u64, lane: usize, word: u32 },
    /// A Macro value handed to a lane's instrument parameter, recorded when it changes.
    Macro {
        micros: u64,
        lane: usize,
        number: usize,
        level: u8,
    },
    /// Records overwritten before they were drained.
    Lost(u64),
}

/// One writer (the audio callback) and one reader (the UI thread).
pub struct Probe {
    epoch: Instant,
    /// Microseconds since `epoch`, then kind, lane and payload; see `store`.
    ring: Box<[[AtomicU64; 2]]>,
    written: AtomicU64,
}

impl Default for Probe {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            ring: (0..CAPACITY).map(|_| Default::default()).collect(),
            written: AtomicU64::new(0),
        }
    }
}

impl Probe {
    pub fn peak(&self, now: Instant, peak: f32) {
        self.store(now, PEAK << 56 | u64::from(peak.to_bits()));
    }

    pub fn word(&self, now: Instant, lane: usize, word: u32) {
        self.store(
            now,
            WORD << 56 | (lane as u64 & 0xff_ffff) << 32 | u64::from(word),
        );
    }

    pub fn macro_level(&self, now: Instant, lane: usize, number: usize, level: u8) {
        self.store(
            now,
            MACRO << 56
                | (lane as u64 & 0xff_ffff) << 32
                | (number as u64 & 0xff) << 8
                | u64::from(level),
        );
    }

    fn store(&self, now: Instant, record: u64) {
        let written = self.written.load(Ordering::Relaxed);
        let slot = &self.ring[written as usize % CAPACITY];
        let micros = now.saturating_duration_since(self.epoch).as_micros() as u64;
        slot[0].store(micros, Ordering::Relaxed);
        slot[1].store(record, Ordering::Relaxed);
        self.written.store(written + 1, Ordering::Release);
    }

    /// Hands every record after `*read` to `each`, oldest first, and advances `*read`.
    pub fn drain(&self, read: &mut u64, mut each: impl FnMut(Record)) {
        let written = self.written.load(Ordering::Acquire);
        let oldest = written.saturating_sub(CAPACITY as u64);
        if *read < oldest {
            each(Record::Lost(oldest - *read));
            *read = oldest;
        }
        for n in *read..written {
            let slot = &self.ring[n as usize % CAPACITY];
            let micros = slot[0].load(Ordering::Relaxed);
            let record = slot[1].load(Ordering::Relaxed);
            each(match record >> 56 {
                PEAK => Record::Peak {
                    micros,
                    peak: f32::from_bits(record as u32),
                },
                MACRO => Record::Macro {
                    micros,
                    lane: (record >> 32 & 0xff_ffff) as usize,
                    number: (record >> 8 & 0xff) as usize,
                    level: record as u8,
                },
                _ => Record::Word {
                    micros,
                    lane: (record >> 32 & 0xff_ffff) as usize,
                    word: record as u32,
                },
            });
        }
        *read = written;
    }
}

/// The UI thread's side: the file and how far it has been written.
pub struct ProbeFile {
    probe: std::sync::Arc<Probe>,
    file: std::io::BufWriter<std::fs::File>,
    read: u64,
    /// The places last written, by name.
    places: Vec<(&'static str, egui::Pos2)>,
    /// What `settled` was last told.
    settled: bool,
}

impl ProbeFile {
    /// `None` unless `ENV` names a file; the file starts with the output sample rate.
    pub fn from_env(rate: u32) -> Option<Result<Self, String>> {
        let path = std::env::var_os(ENV).filter(|p| !p.is_empty())?;
        Some((|| {
            let mut file = std::io::BufWriter::new(
                std::fs::File::create(&path).map_err(|e| format!("probe file: {e}"))?,
            );
            writeln!(file, "rate {rate}").map_err(|e| format!("probe file: {e}"))?;
            Ok(Self {
                probe: Default::default(),
                file,
                read: 0,
                places: vec![],
                settled: false,
            })
        })())
    }

    pub fn probe(&self) -> std::sync::Arc<Probe> {
        self.probe.clone()
    }

    /// `<name> <x> <y>`: where the center of a control is, in physical pixels from the window's
    /// client area; written when it moves.
    pub fn place(&mut self, name: &'static str, at: egui::Pos2) -> std::io::Result<()> {
        if self.places.contains(&(name, at)) {
            return Ok(());
        }
        self.places.retain(|(n, _)| *n != name);
        self.places.push((name, at));
        writeln!(self.file, "{name} {} {}", at.x, at.y)
    }

    /// `settled`: no instrument is left to open, which would block the keys; written each
    /// time `settled` becomes true.
    pub fn settled(&mut self, settled: bool) -> std::io::Result<()> {
        let before = std::mem::replace(&mut self.settled, settled);
        if settled && !before {
            writeln!(self.file, "settled")?;
        }
        Ok(())
    }

    /// `random <plugins> <plugin id>`: a random patch of `plugin_id` plays, chosen among
    /// `plugins` plugins.
    pub fn random(&mut self, plugins: usize, plugin_id: &str) -> std::io::Result<()> {
        writeln!(self.file, "random {plugins} {plugin_id}")
    }

    /// One line per record: `peak <micros> <value>`, `word <micros> <lane> <hex>`,
    /// `macro <lane> <number> <level>`, `lost <count>`.
    pub fn write(&mut self) -> std::io::Result<()> {
        let mut result = Ok(());
        let file = &mut self.file;
        self.probe.drain(&mut self.read, |record| {
            if result.is_ok() {
                result = match record {
                    Record::Peak { micros, peak } => writeln!(file, "peak {micros} {peak}"),
                    Record::Word { micros, lane, word } => {
                        writeln!(file, "word {micros} {lane} {word:08x}")
                    }
                    Record::Macro {
                        lane,
                        number,
                        level,
                        ..
                    } => writeln!(file, "macro {lane} {number} {level}"),
                    Record::Lost(count) => writeln!(file, "lost {count}"),
                };
            }
        });
        result?;
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drains_records_in_order_once() {
        let probe = Probe::default();
        let now = Instant::now();
        probe.word(now, 3, 0x2090_3c64);
        probe.peak(now, 0.25);
        probe.macro_level(now, 2, 4, 127);
        let mut read = 0;
        let mut seen = vec![];
        probe.drain(&mut read, |r| seen.push(r));
        assert!(matches!(
            seen[0],
            Record::Word {
                lane: 3,
                word: 0x2090_3c64,
                ..
            }
        ));
        assert!(matches!(seen[1], Record::Peak { peak: 0.25, .. }));
        assert!(matches!(
            seen[2],
            Record::Macro {
                lane: 2,
                number: 4,
                level: 127,
                ..
            }
        ));
        seen.clear();
        probe.drain(&mut read, |r| seen.push(r));
        assert!(seen.is_empty());
    }

    #[test]
    fn settled_is_written_each_time_it_becomes_true() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/unit-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("probe-settled.txt");
        let mut file = ProbeFile {
            probe: Default::default(),
            file: std::io::BufWriter::new(std::fs::File::create(&path).unwrap()),
            read: 0,
            places: vec![],
            settled: false,
        };
        for (settled, lines) in [(false, 0), (true, 1), (true, 1), (false, 1), (true, 2)] {
            file.settled(settled).unwrap();
            file.write().unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(text, "settled\n".repeat(lines));
        }
    }

    #[test]
    fn a_place_is_written_when_it_moves() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/unit-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("probe-places.txt");
        let mut file = ProbeFile {
            probe: Default::default(),
            file: std::io::BufWriter::new(std::fs::File::create(&path).unwrap()),
            read: 0,
            places: vec![],
            settled: false,
        };
        for (name, x) in [("pad", 1.5), ("hold", 1.5), ("pad", 1.5), ("pad", 2.0)] {
            file.place(name, egui::pos2(x, 3.0)).unwrap();
        }
        file.write().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, "pad 1.5 3\nhold 1.5 3\npad 2 3\n");
    }

    #[test]
    fn overwritten_records_are_reported_as_lost() {
        let probe = Probe::default();
        let now = Instant::now();
        for _ in 0..CAPACITY + 5 {
            probe.peak(now, 0.0);
        }
        let mut read = 0;
        let mut seen = vec![];
        probe.drain(&mut read, |r| seen.push(r));
        assert_eq!(seen[0], Record::Lost(5));
        assert_eq!(seen.len(), CAPACITY + 1);
    }
}
