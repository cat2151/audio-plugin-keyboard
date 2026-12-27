//! The keyboard resumes where it was left: containers and settings are saved as they change
//! and at exit, and read back at startup.
use super::{
    DIVISION, Session, arpeggio, phrase,
    setup::MEASURES,
    sounds::{self, Sound},
    view::View,
};
use crate::{
    recording::{Recorder, Settings, Voicing},
    workspace::{self, Container},
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// Moving the help window changes it every frame; this is how often the changes are written.
const INTERVAL: Duration = Duration::from_secs(1);

/// Everything but the containers, as `status.json` holds it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    selected: usize,
    settings: Settings,
    measures: u16,
    /// The phrase loop switch was on; every container waits for a key again.
    phrase_loop: bool,
    /// The help window's outer position and inner size.
    help: Option<[f32; 4]>,
    /// A file without it opens as a new keyboard does.
    #[serde(default)]
    view: View,
    /// Milliseconds of the repeat's rest; a file without it rests as a new keyboard does.
    #[serde(default = "rest")]
    rest: u16,
    /// A file without it has the arpeggio of a new keyboard.
    #[serde(default)]
    arpeggio: arpeggio::Settings,
}

fn rest() -> u16 {
    super::repeat::REST
}

impl Session {
    /// Takes what was saved; a part that is missing or does not fit stays as it starts.
    pub fn restore(&mut self, containers: Option<Vec<Container>>, status: Option<Status>) {
        let status = status.filter(|t| MEASURES.contains(&i32::from(t.measures)));
        // Simple has no switch to stop the Loops with.
        let on = status
            .as_ref()
            .is_some_and(|t| t.phrase_loop && t.view == View::Full);
        self.phrase_loop = on;
        match containers.filter(|c| !c.is_empty()) {
            Some(containers) => {
                let restored = containers.into_iter().map(|c| Sound::restored(c, on));
                self.sounds = restored.collect();
            }
            None => self.sounds[0].looper = phrase::initial(on),
        }
        if let Some(t) = status
            && let Ok(recorder) = Recorder::new(DIVISION, t.settings)
        {
            self.recorder = recorder;
            self.selected = if t.selected < self.sounds.len() {
                t.selected
            } else {
                0
            };
            self.measures = t.measures;
            self.help.place = t.help;
            self.view = t.view;
            self.rest = t.rest.min(super::repeat::REST_MAX);
            self.arpeggio.settings = t.arpeggio.fitted();
        }
        sounds::start(self);
    }

    pub fn status(&self) -> Status {
        Status {
            selected: self.selected,
            settings: *self.settings(),
            measures: self.measures,
            phrase_loop: self.phrase_loop,
            help: self.help.place,
            view: self.view,
            rest: self.rest,
            arpeggio: self.arpeggio.settings,
        }
    }

    fn saved(&self, index: usize) -> Container {
        let sound = &self.sounds[index];
        Container {
            name: sound.name.clone(),
            drums: sound.drums,
            patch: sound.patch.clone(),
            kit: sound.kit.clone(),
            voicing: self.saved_voicing(index),
            loop_events: sound.loop_events.clone(),
        }
    }

    pub fn saved_containers(&self) -> Vec<Container> {
        (0..self.sounds.len()).map(|i| self.saved(i)).collect()
    }

    /// Compares in place, so the plugin states are copied only when they change.
    fn containers_are(&self, saved: &[Container]) -> bool {
        saved.len() == self.sounds.len()
            && saved.iter().enumerate().all(|(i, c)| {
                let sound = &self.sounds[i];
                c.name == sound.name
                    && c.drums == sound.drums
                    && c.patch == sound.patch
                    && c.kit == sound.kit
                    && c.voicing == self.saved_voicing(i)
                    && workspace::same_events(&c.loop_events, &sound.loop_events)
            })
    }

    /// The selected container's pads are in the settings, not yet in its `Sound`.
    fn saved_voicing(&self, index: usize) -> Option<Voicing> {
        if index == self.selected {
            Some(self.settings().voicing())
        } else {
            self.sounds[index].voicing
        }
    }
}

/// Writes each file of the workspace when what it holds has changed.
pub struct Autosave {
    dir: PathBuf,
    status: Option<Status>,
    containers: Option<Vec<Container>>,
    checked: Option<Instant>,
}

impl Autosave {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            status: None,
            containers: None,
            checked: None,
        }
    }

    /// Saves what changed, at most once an `INTERVAL` unless `now`.
    pub fn follow(&mut self, s: &mut Session, now: bool) {
        if !now && self.checked.is_some_and(|t| t.elapsed() < INTERVAL) {
            return;
        }
        self.checked = Some(Instant::now());
        if let Err(error) = self.save(s) {
            s.fail(crate::i18n::with_error("error_workspace_unsaved", error));
        }
    }

    fn save(&mut self, s: &Session) -> Result<(), String> {
        let status = s.status();
        if self.status.as_ref() != Some(&status) {
            let path = workspace::status_path(&self.dir);
            workspace::replace(&path, &workspace::encode_json(&status)?)?;
            self.status = Some(status);
        }
        if !self
            .containers
            .as_ref()
            .is_some_and(|c| s.containers_are(c))
        {
            let containers = s.saved_containers();
            let path = workspace::containers_path(&self.dir);
            workspace::replace(&path, &workspace::encode_containers(&containers)?)?;
            self.containers = Some(containers);
        }
        Ok(())
    }
}
