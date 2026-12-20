//! The work the keyboard resumes from: one SMF track per container, and the rest as JSON.
//! Each file is read on its own, so a file that cannot be read loses only what it holds.
use crate::{
    chain_settings::{self, Settings as Patch},
    drum_kit::Kit,
    recording::Voicing,
    smf::{
        self,
        model::{Event, Music, Track},
    },
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

const CONTAINERS: &str = "workspace.mid";
const STATUS: &str = "status.json";
/// The container's kind and pads, beside the shared chain metadata of its track.
const PREFIX: &[u8] = b"\x7daudio-plugin-keyboard\0container\0";
const DIVISION: u16 = 480;

/// A container as it is kept between runs.
#[derive(Clone, Debug)]
pub struct Container {
    pub name: String,
    pub drums: bool,
    pub patch: Patch,
    /// The drum kit its instrument plays.
    pub kit: Option<Kit>,
    /// What its pads play; `None` plays the keyboard's own settings.
    pub voicing: Option<Voicing>,
    /// Its Loop: notes and CC1 of one measure at ticks from its start.
    pub loop_events: Vec<Event>,
}

impl PartialEq for Container {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.drums == other.drums
            && self.patch == other.patch
            && self.kit == other.kit
            && self.voicing == other.voicing
            && same_events(&self.loop_events, &other.loop_events)
    }
}

/// The same events at the same ticks; the shared `Event` does not compare itself.
pub fn same_events(a: &[Event], b: &[Event]) -> bool {
    let key = |e: &Event| (e.tick, e.status, e.meta_type, e.data.clone());
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| key(a) == key(b))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kind {
    drums: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kit: Option<Kit>,
    voicing: Option<Voicing>,
}

pub fn containers_path(dir: &Path) -> PathBuf {
    dir.join(CONTAINERS)
}

pub fn status_path(dir: &Path) -> PathBuf {
    dir.join(STATUS)
}

fn meta(meta_type: u8, data: Vec<u8>) -> Event {
    Event {
        delta: 0,
        tick: 0,
        status: 0xff,
        meta_type,
        data,
    }
}

fn track(c: &Container) -> Result<Track, String> {
    let kind = Kind {
        drums: c.drums,
        kit: c.kit.clone(),
        voicing: c.voicing,
    };
    let mut data = PREFIX.to_vec();
    data.extend(serde_json::to_vec(&kind).map_err(|e| e.to_string())?);
    let mut events = vec![meta(0x03, c.name.clone().into_bytes()), meta(0x7f, data)];
    events.extend(c.loop_events.iter().cloned());
    let mut track = Track { events };
    chain_settings::write(&mut track, &c.patch)?;
    Ok(track)
}

fn container(track: &Track) -> Result<Container, String> {
    let mut kinds = track
        .events
        .iter()
        .filter(|e| e.status == 0xff && e.meta_type == 0x7f && e.data.starts_with(PREFIX));
    let (Some(kind), None) = (kinds.next(), kinds.next()) else {
        return Err("a track without exactly one container meta".into());
    };
    let kind: Kind =
        serde_json::from_slice(&kind.data[PREFIX.len()..]).map_err(|e| e.to_string())?;
    if let Some(kit) = &kind.kit {
        kit.validate()?;
    }
    Ok(Container {
        name: track.name().ok_or("a track without a name")?,
        drums: kind.drums,
        patch: chain_settings::read(track)?,
        kit: kind.kit,
        voicing: kind.voicing,
        loop_events: (track.events.iter())
            .filter(|e| (0x80..0xf0).contains(&e.status))
            .cloned()
            .collect(),
    })
}

pub fn encode_containers(containers: &[Container]) -> Result<Vec<u8>, String> {
    let tracks = containers.iter().map(track).collect::<Result<_, _>>()?;
    smf::io::encode(&Music {
        format: 1,
        division: DIVISION,
        tracks,
    })
}

/// `None` when the file is missing, unreadable, or holds no container.
pub fn read_containers(path: &Path) -> Option<Vec<Container>> {
    let music = smf::io::load(path).ok()?;
    let containers = music
        .tracks
        .iter()
        .map(container)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    (!containers.is_empty()).then_some(containers)
}

/// `None` when the file is missing or is not a `T`.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

pub fn encode_json<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(value).map_err(|e| e.to_string())
}

/// Writes beside `path` first, so a crash leaves the previous file whole.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let shown = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(shown)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    std::fs::write(&temporary, bytes).map_err(shown)?;
    std::fs::rename(&temporary, path).map_err(shown)
}

#[cfg(test)]
pub(crate) mod tests;
