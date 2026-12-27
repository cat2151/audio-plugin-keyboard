//! When the dialog opens, and what reaches the keyboard behind it, without a stream.
use super::*;
use audio_plugin_keyboard::{
    chain_settings::PluginState, host::PluginKey, i18n, keyboard::Session,
};
use eframe::egui::{Event, Key, Modifiers};

/// The app but its window, and what its last frame drew.
pub(super) struct Rig {
    pub(super) app: Keyboard,
    ctx: egui::Context,
    pub(super) texts: Vec<String>,
}

impl Rig {
    pub(super) fn new(app: Keyboard) -> Self {
        Self {
            app,
            ctx: egui::Context::default(),
            texts: vec![],
        }
    }

    pub(super) fn frame(&mut self, events: Vec<Event>) {
        fn texts(shape: &egui::Shape, found: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => found.push(text.galley.text().to_owned()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, found)),
                _ => {}
            }
        }
        let size = egui::vec2(800.0, 500.0);
        let input = egui::RawInput {
            events,
            focused: true,
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| app.frame(ui));
        output.textures_delta.clear();
        self.texts.clear();
        for clipped in &output.shapes {
            texts(&clipped.shape, &mut self.texts);
        }
    }

    pub(super) fn key(&mut self, key: Key, pressed: bool) {
        self.frame(vec![Event::Key {
            key,
            // The pads go by the place of the key.
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }

    pub(super) fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|t| t.contains(text))
    }
}

fn playing(plugin: &str) -> Settings {
    Settings {
        instrument: Some(PluginState {
            reference: None,
            plugin: PluginKey {
                format: "CLAP".into(),
                id: plugin.into(),
                name: plugin.into(),
                vendor: String::new(),
                bundle_path: String::new(),
            },
            state: vec![0],
            preset_name: None,
            bypass: false,
        }),
        ..Settings::default()
    }
}

#[test]
fn the_dialog_opens_only_when_a_container_misses_surge() {
    let init_saw = Settings::default();
    let (surge, other) = (playing(SURGE_ID), playing("org.example.other"));
    assert!(needed(false, [&init_saw].into_iter()));
    assert!(needed(false, [&other, &surge].into_iter()));
    assert!(!needed(false, [&other].into_iter()));
    assert!(!needed(true, [&init_saw, &surge].into_iter()));
}

/// The rig without a stream. Every frame is its first, so it reads no catalog.
fn silent() -> Rig {
    // The bin's tests see the library without its test catalog; `main` would choose.
    let _ = i18n::initialize(&["--lang".into(), "ja".into()]);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/unit-test/install");
    std::fs::create_dir_all(&dir).unwrap();
    Rig::new(Keyboard::silent(Session::new(|_| false), dir))
}

/// Presses `key`; whether a pad has played, and whether a random patch was asked for.
fn press(rig: &mut Rig, key: Key) -> (bool, bool) {
    rig.app.shown = false;
    rig.key(key, true);
    (!rig.app.session.resting(), rig.app.random.asked())
}

#[test]
fn no_key_reaches_the_keyboard_until_esc_closes_the_dialog() {
    let mut rig = silent();
    rig.app.install.installer.offer();
    // A modal is measured on its first frame and painted on the second.
    for _ in 0..2 {
        rig.app.shown = false;
        rig.frame(vec![]);
    }
    assert!(rig.shows("Surge XT"), "{:?}", rig.texts);
    assert!(!rig.shows("Rnd"), "{:?}", rig.texts);
    for key in [Key::Z, Key::Space] {
        assert_eq!(press(&mut rig, key), (false, false), "{key:?}");
        rig.app.shown = false;
        rig.key(key, false);
    }
    assert!(rig.app.install.installer.dialog_open());

    assert_eq!(press(&mut rig, Key::Escape), (false, false));
    rig.app.shown = false;
    rig.key(Key::Escape, false);
    assert!(rig.shows("Rnd"), "{:?}", rig.texts);
    assert_eq!(press(&mut rig, Key::Z), (true, false));
    assert_eq!(press(&mut rig, Key::Space), (true, true));
}

#[test]
fn a_pad_held_when_the_dialog_opens_is_released() {
    let mut rig = silent();
    assert_eq!(press(&mut rig, Key::Z), (true, false));
    // The frame has taken the Note On.
    rig.app.session.release_pads();
    assert_eq!(rig.app.session.take_sent().len(), 1, "the Note Off");
    rig.app.session.release_pads();
    assert!(rig.app.session.take_sent().is_empty());
}
