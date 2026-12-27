//! cmrt's patch catalog, read once on a worker after the keyboard sounds: the patches a random
//! patch is chosen from, and the drum container's four rows. States are prepared on workers
//! too; no host of the keyboard's crosses to them.
use crate::{
    chain_settings::{PluginState, Settings},
    host::PluginKey,
    patch_reference::{PatchReference, Source},
};
use cmrt_patches::{PatchRole, PatchRoleIndex, PatchRoleInput};
use rand::{Rng, seq::SliceRandom};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
};

pub mod drums;

/// One patch of an instrument the player can prepare a state for.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub plugin_id: String,
    pub plugin_name: String,
    pub display: String,
    pub normalized_display: String,
    pub selector_category: Option<String>,
    /// What the patch is for, as cmrt and the player's patch browser sort it.
    pub role: PatchRole,
    /// The catalog path, with Dexed's program selector.
    pub path: PathBuf,
    pub bundle_path: PathBuf,
}

impl Candidate {
    /// The file the patch is read from: the plugin itself for a patch built into it, whose
    /// catalog path lies under the bundle and is no file; Dexed's cartridge; or the patch.
    fn file(&self) -> Result<PathBuf, String> {
        if self.path.starts_with(&self.bundle_path) {
            return Ok(self.bundle_path.clone());
        }
        if self.plugin_id != cmrt_core::DEXED_PLUGIN_ID {
            return Ok(self.path.clone());
        }
        let path = self.path.to_str().ok_or("Patch path is not UTF-8")?;
        let parsed = cmrt_core::parse_cartridge_patch_path(path).map_err(|e| e.to_string())?;
        Ok(PathBuf::from(parsed.cartridge_path))
    }

    /// The plugin and the patch file are on this machine.
    pub fn installed(&self) -> bool {
        self.bundle_path.exists() && self.file().is_ok_and(|file| file.is_file())
    }

    /// The instrument slot playing this patch. Slow for some plugins: call it on a worker.
    pub fn prepare(&self) -> Result<PluginState, String> {
        let state = cmrt_patches::prepare_catalog_clap_patch_state(
            &self.plugin_id,
            &self.bundle_path,
            &self.path,
        )
        .map_err(|e| e.to_string())?;
        let plugin = PluginKey {
            format: "CLAP".into(),
            id: self.plugin_id.clone(),
            name: self.plugin_name.clone(),
            // The catalog does not name vendors; the player's default drum kit leaves it empty too.
            vendor: String::new(),
            bundle_path: self.bundle_path.to_string_lossy().into(),
        };
        let reference = PatchReference {
            plugin: plugin.clone(),
            source: Source::Catalog {
                path: self.path.clone(),
                file: self.file()?,
            },
            display: self.display.clone(),
        };
        Ok(PluginState {
            reference: Some(reference),
            plugin,
            state,
            preset_name: Some(self.display.clone()),
            bypass: false,
        })
    }
}

/// The distinct `plugin_id`s of `candidates`, in the order they first appear.
pub fn plugins<'a>(candidates: impl IntoIterator<Item = &'a Candidate>) -> Vec<&'a str> {
    let mut ids: Vec<&str> = vec![];
    for candidate in candidates {
        if !ids.contains(&candidate.plugin_id.as_str()) {
            ids.push(&candidate.plugin_id);
        }
    }
    ids
}

/// The patches a random patch is chosen from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    All,
    /// The chord role only, for pads that play chords.
    Chord,
}

impl Choice {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Chord => "chord",
        }
    }

    fn includes(self, candidate: &Candidate) -> bool {
        self == Self::All || candidate.role == PatchRole::Chord
    }
}

/// What a random patch waits for, shown over the pads.
pub enum Wait<'a> {
    /// The spare chain's patch being prepared.
    Spare,
    Catalog,
    /// The plugin of this name opening on no chain yet.
    Starting(&'a str),
    /// A patch of the plugin of this name, on a chain already open.
    Loading(&'a str),
}

impl Wait<'_> {
    pub fn text(&self) -> String {
        let plugin = |key, name: &str| crate::i18n::render(key, &[("plugin", name.into())]);
        match self {
            Self::Spare => crate::i18n::t("wait_spare").into(),
            Self::Catalog => crate::i18n::t("wait_catalog").into(),
            Self::Starting(name) => plugin("wait_plugin_start", name),
            Self::Loading(name) => plugin("wait_patch_load", name),
        }
    }
}

/// Every plugin with a patch in `choice` is equally likely, then every such patch of it; `None`
/// without a patch. `playing`, the display of the patch to replace, is left out: choosing it
/// again would look as if nothing had happened.
pub fn choose<'a>(
    candidates: &'a [Candidate],
    choice: Choice,
    playing: Option<&str>,
    rng: &mut impl Rng,
) -> Option<&'a Candidate> {
    let included: Vec<_> = candidates
        .iter()
        .filter(|c| choice.includes(c) && Some(c.display.as_str()) != playing)
        .collect();
    let plugin = *plugins(included.iter().copied()).choose(rng)?;
    let patches: Vec<_> = included
        .into_iter()
        .filter(|c| c.plugin_id == plugin)
        .collect();
    patches.choose(rng).copied()
}

/// What the worker read.
pub struct Loaded {
    /// The installed patches a random patch is chosen from.
    pub candidates: Vec<Candidate>,
    /// The distinct plugins of `candidates`.
    pub plugins: Vec<String>,
    /// The drum rows' instruments, Kick to Percussion, or why they cannot play.
    pub drums: Result<Vec<Settings>, String>,
}

/// The catalog's patches of the instruments the player prepares states for.
fn candidates(
    loaded: cmrt_tui_core::patch_catalog_cache::LoadedPatchCatalogCache,
) -> Vec<Candidate> {
    let (snapshot, _) = loaded.into_parts();
    let mut candidates = vec![];
    for patch in snapshot.audio_patches() {
        let Ok(plugin) = snapshot
            .patch_plugins()
            .audio_info_for_ref(&patch.reference)
        else {
            continue;
        };
        let Some(id) = plugin.plugin_id.as_deref() else {
            continue;
        };
        let clap = std::path::Path::new(&plugin.plugin_path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("clap"));
        if !clap || !cmrt_patches::supports_catalog_clap_plugin(id) {
            continue;
        }
        let path = cmrt_core::split_display(&patch.reference.display).0;
        candidates.push(Candidate {
            plugin_id: id.into(),
            plugin_name: plugin.name.clone(),
            display: patch.reference.display.clone(),
            normalized_display: patch.normalized_display.clone(),
            selector_category: patch.selector_category.clone(),
            role: PatchRole::Etc,
            path: plugin.patch_base.resolve(path).into(),
            bundle_path: plugin.plugin_path.clone().into(),
        });
    }
    candidates
}

/// Sets each patch's role by cmrt's own rules.
fn classify(candidates: &mut [Candidate]) {
    let inputs = candidates.iter().map(|c| PatchRoleInput {
        display: &c.display,
        normalized_display: &c.normalized_display,
        selector_category: c.selector_category.as_deref(),
        plugin: Some(&c.plugin_name),
    });
    let index = PatchRoleIndex::build(inputs, &[]);
    for candidate in candidates {
        candidate.role = index.role_of(&candidate.display).unwrap_or(PatchRole::Etc);
    }
}

/// Builds cmrt's catalog from its portable/ files first when it is absent (fetched if needed).
pub(crate) fn load() -> Result<Loaded, String> {
    if let Err(error) = cmrt_catalog_portable::prepare_with_cmrt_config() {
        eprintln!("Patch catalog from portable/ failed: {error:#}");
    }
    let loaded = cmrt_tui_core::patch_catalog_cache::load().map_err(|e| format!("{e:#}"))?;
    let mut installed: Vec<_> = candidates(loaded)
        .into_iter()
        .filter(Candidate::installed)
        .collect();
    classify(&mut installed);
    let drums = drums::kit(&installed);
    Ok(Loaded {
        plugins: plugins(&installed).into_iter().map(String::from).collect(),
        candidates: installed,
        drums,
    })
}

#[derive(Default)]
enum State {
    #[default]
    NotStarted,
    Loading(Receiver<Result<Loaded, String>>),
    Ready(Result<Loaded, String>),
}

/// The catalog, from the first `start`.
#[derive(Default)]
pub struct Catalog {
    state: State,
}

impl Catalog {
    /// Reads the catalog on a worker, once; `done` runs on the worker when it has.
    pub fn start(&mut self, done: impl FnOnce() + Send + 'static) {
        if !matches!(self.state, State::NotStarted) {
            return;
        }
        crate::startup::mark(crate::startup::Stage::CatalogRequested);
        let (tx, rx) = mpsc::channel();
        self.state = State::Loading(rx);
        std::thread::spawn(move || {
            let _ = tx.send(load());
            done();
        });
    }

    /// The catalog once the worker has read it; `None` before.
    pub fn get(&mut self) -> Option<&Result<Loaded, String>> {
        if let State::Loading(rx) = &self.state {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Err("catalog worker disconnected".into()),
            };
            self.state = State::Ready(result);
        }
        match &self.state {
            State::Ready(result) => Some(result),
            _ => None,
        }
    }
}

/// A patch being prepared on a worker.
pub struct Preparing {
    result: Receiver<Result<PluginState, String>>,
}

impl Preparing {
    /// Prepares `candidate` on a worker; `done` runs on the worker when it has.
    pub fn start(candidate: Candidate, done: impl FnOnce() + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(candidate.prepare());
            done();
        });
        Self { result: rx }
    }

    /// The prepared slot once the worker is done.
    pub fn poll(&self) -> Option<Result<PluginState, String>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("preparation worker disconnected".into())),
        }
    }
}

#[cfg(test)]
pub(crate) mod native_tests;
#[cfg(test)]
mod tests;
