use super::*;
use crate::{
    chain_settings::PluginState,
    host::PluginKey,
    recording::{Mode, Voicing},
};

/// An empty directory of its own under target/, for one test.
pub(crate) fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("unit-test")
        .join(name);
    for file in [CONTAINERS, STATUS] {
        let _ = std::fs::remove_file(dir.join(file));
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(crate) fn instrument() -> PluginState {
    PluginState {
        reference: None,
        plugin: PluginKey {
            format: "CLAP".into(),
            id: "org.example.synth".into(),
            name: "Synth".into(),
            vendor: "Vendor".into(),
            bundle_path: "Synth.clap".into(),
        },
        state: vec![1, 2, 3],
        preset_name: Some("Bass".into()),
        bypass: false,
    }
}

pub(crate) fn kit() -> Kit {
    Kit {
        layer: 1,
        muted: vec![],
        swing: Default::default(),
        notes: [(36, "Kick"), (38, "Snare"), (42, "Hat")]
            .into_iter()
            .map(|(note, name)| crate::drum_kit::Note {
                note,
                name: name.into(),
                velocity: 100,
            })
            .collect(),
        rows: Some(vec![None, Some(42), Some(38), Some(36)]),
    }
}

fn event(tick: u64, status: u8, data: [u8; 2]) -> Event {
    Event {
        tick,
        delta: 0,
        status,
        meta_type: 0,
        data: data.to_vec(),
    }
}

fn containers() -> Vec<Container> {
    vec![
        Container {
            name: "Init Saw".into(),
            drums: false,
            patch: Patch::default(),
            kit: None,
            voicing: None,
            loop_events: vec![],
        },
        Container {
            name: "Bass".into(),
            drums: false,
            patch: Patch {
                instrument: Some(instrument()),
                ..Patch::default()
            },
            kit: None,
            voicing: Some(Voicing {
                mode: Mode::Triad,
                note_base: 48,
                chord_base: 36,
                tritones: true,
            }),
            loop_events: vec![
                event(0, 0xb0, [1, 64]),
                event(0, 0x90, [60, 100]),
                event(480, 0x80, [60, 0]),
            ],
        },
        Container {
            name: "Drums".into(),
            drums: true,
            patch: Patch::default(),
            kit: None,
            voicing: None,
            loop_events: vec![],
        },
        Container {
            name: "Drum kit".into(),
            drums: false,
            patch: Patch {
                instrument: Some(instrument()),
                ..Patch::default()
            },
            kit: Some(kit()),
            voicing: None,
            loop_events: vec![],
        },
    ]
}

#[test]
fn containers_read_back_as_written() {
    let path = containers_path(&scratch("workspace-round-trip"));
    replace(&path, &encode_containers(&containers()).unwrap()).unwrap();
    assert_eq!(read_containers(&path), Some(containers()));
    // Other tools read one named track per container.
    let music = smf::io::load(&path).unwrap();
    let names: Vec<_> = music.tracks.iter().filter_map(Track::name).collect();
    assert_eq!(names, ["Init Saw", "Bass", "Drums", "Drum kit"]);
}

#[test]
fn edited_effects_come_back_in_their_order_with_their_bypasses() {
    use crate::keyboard::{EffectEdit, Session};
    let effect = |name: &str| PluginState {
        preset_name: Some(name.into()),
        ..instrument()
    };
    let mut saved = containers();
    saved[1].patch.effects = ["Chorus", "Delay", "Reverb"].map(effect).to_vec();
    let mut session = Session::new(|_| false);
    session.restore(Some(saved), None);
    for edit in [
        EffectEdit::Bypass(2),
        EffectEdit::Move { from: 2, to: 0 },
        EffectEdit::Remove(1),
    ] {
        let patch = session.edited(1, edit).unwrap();
        session.set_patch(1, patch);
    }
    let path = containers_path(&scratch("workspace-effects"));
    replace(
        &path,
        &encode_containers(&session.saved_containers()).unwrap(),
    )
    .unwrap();
    let mut reopened = Session::new(|_| false);
    reopened.restore(read_containers(&path), None);
    let bypassed = PluginState {
        bypass: true,
        ..effect("Reverb")
    };
    assert_eq!(reopened.patch(1).effects, [bypassed, effect("Delay")]);
}

#[test]
fn a_missing_or_foreign_file_reads_as_nothing() {
    let dir = scratch("workspace-foreign");
    assert_eq!(read_containers(&containers_path(&dir)), None);
    std::fs::write(containers_path(&dir), b"not a midi file").unwrap();
    assert_eq!(read_containers(&containers_path(&dir)), None);
    // An SMF that this app did not write has no container meta.
    let foreign = Music {
        format: 1,
        division: DIVISION,
        tracks: vec![Track {
            events: vec![meta(0x03, b"Piano".to_vec())],
        }],
    };
    replace(&containers_path(&dir), &smf::io::encode(&foreign).unwrap()).unwrap();
    assert_eq!(read_containers(&containers_path(&dir)), None);
    assert_eq!(read_json::<Vec<u8>>(&status_path(&dir)), None);
    std::fs::write(status_path(&dir), b"{").unwrap();
    assert_eq!(read_json::<Vec<u8>>(&status_path(&dir)), None);
}

#[test]
fn replacing_leaves_only_the_new_file() {
    let dir = scratch("workspace-replace");
    let path = status_path(&dir);
    replace(&path, b"[1]").unwrap();
    replace(&path, b"[2]").unwrap();
    assert_eq!(read_json::<Vec<u8>>(&path), Some(vec![2]));
    assert!(!dir.join("status.json.tmp").exists());
}

/// Writes `workspace.mid` of one container with Macros into the directory
/// `AUDIO_PLUGIN_KEYBOARD_FIXTURE`, for `scripts/e2e_macros.py`: Surge XT's `Basses/Bass 4.fxp`,
/// or the first catalog patch with Macros of the instrument `AUDIO_PLUGIN_KEYBOARD_FIXTURE_PATCH`
/// names (`Vaporizer2`, `Six Sines`, `Floe`).
#[test]
#[ignore = "writes an E2E fixture; requires Surge XT, or cmrt's catalog and the named instrument"]
fn e2e_fixture_macros() {
    crate::native_test::native(|| {
        use crate::{catalog, instrument_macros::Instrument};
        let dir = std::env::var_os("AUDIO_PLUGIN_KEYBOARD_FIXTURE").expect("the fixture dir");
        let (name, patch) = match std::env::var("AUDIO_PLUGIN_KEYBOARD_FIXTURE_PATCH") {
            Ok(wanted) => {
                let instrument = [
                    Instrument::Vaporizer2,
                    Instrument::SixSines,
                    Instrument::Floe,
                ]
                .into_iter()
                .find(|i| i.name() == wanted)
                .unwrap_or_else(|| panic!("no instrument named {wanted}"));
                let loaded = catalog::load().unwrap();
                catalog::native_tests::macro_patch(&loaded, instrument)
            }
            Err(_) => {
                let (plugin, state) = crate::sound_test::surge_factory("Basses/Bass 4.fxp");
                let instrument = PluginState {
                    reference: None,
                    plugin,
                    state,
                    preset_name: Some("Bass 4".into()),
                    bypass: false,
                };
                let patch = Patch {
                    instrument: Some(instrument),
                    ..Patch::default()
                };
                ("Bass 4".into(), patch)
            }
        };
        let container = Container {
            name,
            drums: false,
            patch,
            kit: None,
            voicing: None,
            loop_events: vec![],
        };
        let path = containers_path(Path::new(&dir));
        replace(&path, &encode_containers(&[container]).unwrap()).unwrap();
        println!("fixture {}", path.display());
    });
}
