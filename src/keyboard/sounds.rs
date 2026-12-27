//! Containers: each keeps what its pads played, and another one plays without cutting the
//! instruments of the others.
use super::{
    DIVISION, Session,
    phrase::{self, Looper},
    play, setup,
};
use crate::{
    chain_settings::{PluginState, Settings},
    drum_kit::Kit,
    i18n,
    recording::{Mode, Recorder, Voicing},
    resident_ipc::Open,
    smf::model::Event,
    workspace::Container,
};

/// A container: the instrument and effects the pads play.
pub(super) struct Sound {
    pub(super) name: String,
    /// The pads play the four drum lanes.
    pub(super) drums: bool,
    /// The instrument and effects; no instrument is Init Saw.
    pub(super) patch: Settings,
    /// The instrument is this drum kit, whose notes the pads play.
    pub(super) kit: Option<Kit>,
    /// The page of the kit's rows the pads play.
    pub(super) kit_bank: usize,
    /// The lowest note of the chromatic kit pads.
    pub(super) kit_base: u8,
    /// What the pads played when another container was chosen, restored on its return.
    pub(super) voicing: Option<Voicing>,
    pub(super) looper: Looper,
    /// The Loop: notes and CC1 of one measure at ticks from its start; empty before the first.
    pub(super) loop_events: Vec<Event>,
    /// The Loop is in the history already, so replacing it does not add it again.
    pub(super) loop_kept: bool,
}

impl Sound {
    pub(super) fn new(name: String, drums: bool, phrase_loop: bool) -> Self {
        Self {
            name,
            drums,
            patch: Settings::default(),
            kit: None,
            kit_bank: 0,
            kit_base: super::kit::BASE,
            voicing: None,
            looper: phrase::initial(phrase_loop),
            loop_events: vec![],
            loop_kept: false,
        }
    }

    pub(super) fn restored(c: Container, phrase_loop: bool) -> Self {
        Self {
            name: c.name,
            drums: c.drums,
            patch: c.patch,
            kit: c.kit,
            kit_bank: 0,
            kit_base: super::kit::BASE,
            voicing: c.voicing,
            looper: phrase::initial(phrase_loop),
            loop_events: c.loop_events,
            loop_kept: false,
        }
    }
}

/// `base`, numbered when another container has it, so the menu can tell containers apart.
fn numbered(sounds: &[Sound], base: &str) -> String {
    let taken = |n: &str| sounds.iter().any(|s| s.name == n);
    std::iter::once(base.to_owned())
        .chain((2..).map(|i| format!("{base} {i}")))
        .find(|n| !taken(n))
        .unwrap()
}

/// Plays another container; the instruments of the one left go on.
pub(super) fn select(s: &mut Session, index: usize) {
    play::leave(s);
    let voicing = s.settings().voicing();
    s.sounds[s.selected].voicing = Some(voicing);
    s.selected = index;
    start(s);
}

/// A new recorder for the selected container, with its pads as they were left.
pub(super) fn start(s: &mut Session) {
    s.effect_keys.leave();
    let mut settings = *s.settings();
    if let Some(v) = s.sound().voicing {
        settings.set_voicing(v);
    }
    let kit = s.sound().kit.is_some();
    settings.drums = s.sound().drums || kit;
    // Only a kit plays chromatic pads, and a kit plays only its own modes.
    if (!kit && settings.mode == Mode::Chromatic) || (kit && !Mode::KIT.contains(&settings.mode)) {
        settings.mode = Mode::Note;
    }
    match Recorder::new(DIVISION, settings) {
        Ok(r) => s.recorder = r,
        Err(error) => {
            s.error = Some(error);
            super::dock::open(s, super::dock::Pane::Settings, false);
        }
    }
    super::kit::sync(s);
    super::macros::forget(s);
    if !setup::enabled(s, s.item) {
        s.item = setup::first(s);
    }
}

/// Adds a container after the others and plays it.
pub(super) fn create(s: &mut Session, drums: bool) {
    let name = numbered(&s.sounds, if drums { "Drums" } else { "Init Saw" });
    s.sounds.push(Sound::new(name, drums, s.phrase_loop));
    select(s, s.sounds.len() - 1);
}

/// Adds a container playing `kit` with `instrument`, and plays it.
pub(super) fn create_kit(s: &mut Session, instrument: PluginState, kit: Kit) {
    let mut sound = Sound::new(numbered(&s.sounds, "Drum kit"), false, s.phrase_loop);
    sound.patch.instrument = Some(instrument);
    sound.kit = Some(kit);
    s.sounds.push(sound);
    select(s, s.sounds.len() - 1);
}

/// Opens the dialog that chooses the new container's instrument, with the pads released.
pub(super) fn ask(s: &mut Session) {
    if s.armed() {
        return;
    }
    play::leave(s);
    s.new_sound = Some(0);
}

/// The container's chain with `slot` placed where the browser for `target` puts it.
pub(super) fn chosen(
    s: &Session,
    target: Open,
    slot: PluginState,
) -> Result<(usize, Settings), String> {
    let (Open::Patch { track } | Open::Effect { track, .. }) = target else {
        return Err(i18n::t("error_browser_unusable").into());
    };
    let sound = s
        .sounds
        .get(track)
        .ok_or_else(|| i18n::t("error_no_container"))?;
    if sound.drums {
        return Err(i18n::t(super::DRUM_PATCHES).into());
    }
    // A kit's instrument comes with its notes, from the kit browser only.
    if sound.kit.is_some() && matches!(target, Open::Patch { .. }) {
        return Err(i18n::t(super::KIT_PATCHES).into());
    }
    let mut patch = sound.patch.clone();
    match target {
        Open::Effect { slot: at, .. } => place(&mut patch.effects, at, slot)?,
        _ => patch.instrument = Some(slot),
    }
    // Effects need an instrument; Init Saw becomes the plugin it is opened from.
    if patch.instrument.is_none() {
        return Err(i18n::t("error_effect_needs_patch").into());
    }
    patch.validate()?;
    Ok((track, patch))
}

/// `None` targets the last effect, or adds the first one. One past the end adds.
fn place(
    effects: &mut Vec<PluginState>,
    at: Option<usize>,
    slot: PluginState,
) -> Result<(), String> {
    let at = at.unwrap_or(effects.len().saturating_sub(1));
    match at.cmp(&effects.len()) {
        std::cmp::Ordering::Less => effects[at] = slot,
        std::cmp::Ordering::Equal => effects.push(slot),
        std::cmp::Ordering::Greater => return Err(i18n::t("error_no_effect_slot").into()),
    }
    Ok(())
}

mod creation;
pub(super) use creation::{keys as creation_keys, show as creation};
