//! What was played, one SMF file per day: each phrase or take is a track of its own, named
//! with its number in the day and its kind, with the container's name and chain beside its
//! notes and CC1.
use crate::{
    chain_settings::{self, Settings as Patch},
    i18n,
    smf::{
        self,
        model::{Event, Music, Track},
    },
    workspace,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const DIRECTORY: &str = "history";
const PINS: &str = "pins.json";
const DIVISION: u16 = 480;
const TRACK_NAME: u8 = 0x03;
const INSTRUMENT_NAME: u8 = 0x04;
const END_OF_TRACK: u8 = 0x2f;
const TEMPO: u8 = 0x51;
/// The file header up to its track count, and the count's place in it.
const HEADER: usize = 14;
const TRACKS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Keys played, recording or not, up to a silence or another container's key.
    Phrase,
    /// One lap of a recording started with Rec.
    Take,
    /// A phrase loop's measure: one replaced by the next, or one kept with `to song`.
    Loop,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Phrase => "Phrase",
            Self::Take => "Take",
            Self::Loop => "Loop",
        }
    }
}

/// One phrase or take as its track holds it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub kind: Kind,
    /// The name of the container it was played on.
    pub container: String,
    pub patch: Patch,
    /// Microseconds per quarter note.
    pub tempo: u32,
    /// Ticks from its start to its end.
    pub length: u64,
    /// Notes and CC1 at ticks from its start, ordered by tick.
    pub events: Vec<Event>,
}

pub fn directory(dir: &Path) -> PathBuf {
    dir.join(DIRECTORY)
}

/// An entry kept at the top of the history, by its day file and number there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    /// `YYYY-MM-DD`, as the day file is named.
    pub date: String,
    pub number: u64,
}

/// The pins in the order they are shown.
pub fn pins_path(dir: &Path) -> PathBuf {
    directory(dir).join(PINS)
}

/// The pins of the file at `path`, none when it is missing.
pub fn read_pins(path: &Path) -> Result<Vec<Pin>, String> {
    let shown = |e: String| format!("{}: {e}", path.display());
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| shown(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(shown(e.to_string())),
    }
}

/// Adds `pin` after the others; a file that does not hold pins is left as it is.
pub fn pin(path: &Path, pin: Pin) -> Result<(), String> {
    let mut pins = read_pins(path)?;
    if !pins.contains(&pin) {
        pins.push(pin);
        write_pins(path, &pins)?;
    }
    Ok(())
}

/// Replaces the pins of the file at `path` with `pins`, in their order.
pub fn write_pins(path: &Path, pins: &[Pin]) -> Result<(), String> {
    workspace::replace(path, &workspace::encode_json(&pins)?)
}

/// The dates of the day files under `dir`, oldest first; none when there is no history yet.
pub fn days(dir: &Path) -> Result<Vec<String>, String> {
    let directory = directory(dir);
    let listed = match std::fs::read_dir(&directory) {
        Ok(listed) => listed,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("{}: {e}", directory.display())),
    };
    let mut days: Vec<String> = listed
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".mid").map(str::to_owned))
        .filter(|date| is_date(date))
        .collect();
    days.sort();
    Ok(days)
}

/// `YYYY-MM-DD`, as `today` writes it.
fn is_date(name: &str) -> bool {
    name.len() == 10
        && name.char_indices().all(|(i, c)| match i {
            4 | 7 => c == '-',
            _ => c.is_ascii_digit(),
        })
}

/// The file of `date`, written `YYYY-MM-DD`.
pub fn day_path(dir: &Path, date: &str) -> PathBuf {
    directory(dir).join(format!("{date}.mid"))
}

/// Today in local time, `YYYY-MM-DD`.
pub fn today() -> String {
    let t = local_time();
    format!("{:04}-{:02}-{:02}", t[0], t[1], t[3])
}

/// Now in local time to the second, `YYYY-MM-DD_hh-mm-ss`.
pub fn timestamp() -> String {
    let t = local_time();
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t[0], t[1], t[3], t[4], t[5], t[6]
    )
}

/// The WORDs of SYSTEMTIME: year, month, day of the week, day, hour, minute, second, ms.
fn local_time() -> [u16; 8] {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(time: *mut u16);
    }
    let mut local = [0u16; 8];
    // SAFETY: this aligned buffer holds all eight WORDs of SYSTEMTIME.
    unsafe { GetLocalTime(local.as_mut_ptr()) };
    local
}

fn meta(tick: u64, meta_type: u8, data: Vec<u8>) -> Event {
    Event {
        tick,
        delta: 0,
        status: 0xff,
        meta_type,
        data,
    }
}

fn track(number: u64, entry: &Entry) -> Result<Track, String> {
    if entry.events.iter().any(|e| e.tick > entry.length) {
        return Err(i18n::t("error_history_after_end").into());
    }
    let name = format!("#{number} {}", entry.kind.name());
    let mut events = vec![
        meta(0, TRACK_NAME, name.into_bytes()),
        meta(0, INSTRUMENT_NAME, entry.container.clone().into_bytes()),
        meta(0, TEMPO, entry.tempo.to_be_bytes()[1..].to_vec()),
    ];
    events.extend(entry.events.iter().cloned());
    events.push(meta(entry.length, END_OF_TRACK, vec![]));
    let mut track = Track { events };
    chain_settings::write(&mut track, &entry.patch)?;
    Ok(track)
}

fn encode(tracks: Vec<Track>) -> Result<Vec<u8>, String> {
    smf::io::encode(&Music {
        format: 1,
        division: DIVISION,
        tracks,
    })
}

/// Adds `entry` after the others in the day file at `path`, creating it; returns its number.
/// The tracks already there are copied as they are, not read.
pub fn append(path: &Path, entry: &Entry) -> Result<u64, String> {
    let shown = |e: String| format!("{}: {e}", path.display());
    let mut bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            workspace::replace(path, &encode(vec![track(1, entry)?])?)?;
            return Ok(1);
        }
        Err(e) => return Err(shown(e.to_string())),
    };
    let header = bytes
        .get(..HEADER)
        .filter(|h| {
            h[..8] == *b"MThd\0\0\0\x06" && h[8..10] == [0, 1] && h[12..] == DIVISION.to_be_bytes()
        })
        .ok_or_else(|| shown(i18n::t("error_history_not_file").into()))?;
    let count = u16::from_be_bytes([header[TRACKS], header[TRACKS + 1]]);
    let next = count
        .checked_add(1)
        .filter(|&n| n <= 32767)
        .ok_or_else(|| shown(i18n::t("error_history_full").into()))?;
    let one = encode(vec![track(u64::from(next), entry)?])?;
    bytes.extend_from_slice(&one[HEADER..]);
    bytes[TRACKS..TRACKS + 2].copy_from_slice(&next.to_be_bytes());
    workspace::replace(path, &bytes)?;
    Ok(u64::from(next))
}

fn not_named(name: &str) -> String {
    i18n::render("error_history_track_name", &[("name", name.into())])
}

fn entry(track: &Track) -> Result<(u64, Entry), String> {
    let name = track
        .name()
        .ok_or_else(|| i18n::t("error_history_unnamed"))?;
    let (number, kind) = name
        .strip_prefix('#')
        .and_then(|n| n.split_once(' '))
        .ok_or_else(|| not_named(&name))?;
    let number = number.parse().map_err(|_| not_named(&name))?;
    let kind = [Kind::Phrase, Kind::Take, Kind::Loop]
        .into_iter()
        .find(|k| k.name() == kind)
        .ok_or_else(|| i18n::render("error_history_kind", &[("kind", kind.into())]))?;
    let find = |meta_type: u8| {
        track
            .events
            .iter()
            .find(|e| e.status == 0xff && e.meta_type == meta_type)
    };
    let container = find(INSTRUMENT_NAME).map_or(String::new(), |e| {
        String::from_utf8_lossy(&e.data).into_owned()
    });
    let tempo = find(TEMPO)
        .filter(|e| e.data.len() == 3)
        .map(|e| u32::from_be_bytes([0, e.data[0], e.data[1], e.data[2]]))
        .ok_or_else(|| i18n::t("error_history_no_tempo"))?;
    let events: Vec<Event> = track
        .events
        .iter()
        .filter(|e| (0x80..0xf0).contains(&e.status))
        .cloned()
        .collect();
    let last = events.iter().map(|e| e.tick).max().unwrap_or(0);
    let length = find(END_OF_TRACK).map_or(last, |e| e.tick.max(last));
    Ok((
        number,
        Entry {
            kind,
            container,
            patch: chain_settings::read(track)?,
            tempo,
            length,
            events,
        },
    ))
}

/// The entries of the day file at `path`, with their numbers, in the order they were played.
pub fn read(path: &Path) -> Result<Vec<(u64, Entry)>, String> {
    let music = smf::io::load(path)?;
    if music.division != DIVISION {
        let not_history = i18n::t("error_history_not_file");
        return Err(format!("{}: {not_history}", path.display()));
    }
    music.tracks.iter().map(entry).collect()
}

#[cfg(test)]
mod tests;
