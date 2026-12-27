//! Writes the keyboard's screens as PNG files, drawn without a window.
//!
//! The session is never given the app's directory, so the author's files are neither read nor
//! written. The plugins' images are the ones cat-plugin-player saved on this machine.
use audio_plugin_keyboard::{
    add_japanese_font,
    chain_settings::{PluginState, Settings as Patch},
    host::PluginKey,
    i18n,
    keyboard::{self, SIZE, Session, Status},
    storage_paths,
    workspace::Container,
};
use eframe::egui;
use plugin_images::Images;
use std::{
    error::Error,
    path::{Path, PathBuf},
};

/// Pixels per point.
const SCALE: f32 = 2.0;
/// About the lowest window that cuts neither the effects' names nor `Rnd`.
const SMALL: egui::Vec2 = egui::vec2(SIZE.x, 436.0);
/// What the window grows by when the arpeggio's pane opens.
const ARPEGGIO: f32 = 67.0;
/// High enough for every key of the help, which scrolls in its window.
const HELP: egui::Vec2 = egui::vec2(620.0, 1290.0);

type Effect = (&'static str, &'static str, &'static str);
const CHORUS: Effect = (
    "org.surge-synth-team.surge-xt-fx",
    "Surge XT Effects",
    "Chorus/Fat",
);
const REVERB: Effect = (CHORUS.0, CHORUS.1, "Reverb 1/Cathedral 1");
const HALL: Effect = (
    "michaelwillis.dragonfly.hall",
    "Dragonfly Hall Reverb",
    "Medium Halls/Medium Clear Hall",
);
const AIR: Effect = (
    "com.airwindows.consolidated",
    "Airwindows Consolidated",
    "Galactic",
);
const SHU: Effect = ("audio.mikey.Shu", "Shu", "Shimmer");

/// A screen: its file's name, its view as `status.json` names it, and what it plays.
struct Screen {
    name: &'static str,
    view: &'static str,
    drums: bool,
    /// Each effect, and whether it is bypassed.
    effects: Vec<(Effect, bool)>,
    size: egui::Vec2,
    /// Where the pointer is.
    pointer: Option<egui::Pos2>,
    /// The effects have the keys, on the one before the last.
    editing: bool,
    /// The pane of the instrument and its effects is folded.
    folded: bool,
    /// The arpeggio's pane is open.
    arpeggio: bool,
    /// The help instead of the keyboard.
    help: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    i18n::initialize(&["--lang".into(), "ja".into()])?;
    let dir = storage_paths::directory()
        .ok_or("LOCALAPPDATA is unavailable")?
        .join("screens");
    std::fs::create_dir_all(&dir)?;
    let player = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("no LOCALAPPDATA")?)
        .join("cat-plugin-player");
    let on = |effects: &[Effect]| effects.iter().map(|&e| (e, false)).collect::<Vec<_>>();
    let screen = |name, effects| Screen {
        name,
        view: "Simple",
        drums: false,
        effects,
        size: SIZE,
        pointer: None,
        editing: false,
        folded: false,
        arpeggio: false,
        help: false,
    };
    // A renamed screen leaves its old file behind.
    let screens = [
        screen("1 effectなし", vec![]),
        Screen {
            // On the effect, whose buttons show.
            pointer: Some(egui::pos2(196.0, 68.0)),
            ..screen("2 effect 1つ", on(&[CHORUS]))
        },
        screen(
            "3 effect 3つ（2つ目は切っている）",
            vec![(CHORUS, false), (HALL, true), (AIR, false)],
        ),
        screen("4 同じpluginを2つ", on(&[CHORUS, REVERB])),
        screen("5 画像がないplugin", on(&[SHU, REVERB])),
        screen(
            "6 effect 8つ",
            on(&[CHORUS, HALL, AIR, SHU, REVERB, HALL, AIR, REVERB]),
        ),
        Screen {
            view: "Full",
            ..screen("7 Full表示", on(&[CHORUS, REVERB]))
        },
        Screen {
            view: "Full",
            drums: true,
            ..screen("8 Drums", vec![])
        },
        Screen {
            size: SMALL,
            ..screen("9 小さい窓", on(&[CHORUS]))
        },
        Screen {
            editing: true,
            ..screen("10 effectを操作中", on(&[CHORUS, HALL, REVERB]))
        },
        Screen {
            help: true,
            size: HELP,
            ..screen("11 help", vec![])
        },
        Screen {
            folded: true,
            ..screen("12 音源とエフェクトを折りたたみ", on(&[CHORUS, REVERB]))
        },
        Screen {
            arpeggio: true,
            size: SIZE + egui::vec2(0.0, ARPEGGIO),
            ..screen("13 アルペジオ", on(&[CHORUS]))
        },
    ];
    for screen in screens {
        write(&dir, &player, screen)?;
    }
    Ok(())
}

fn slot((id, name, preset): Effect, bypass: bool) -> PluginState {
    PluginState {
        reference: None,
        plugin: PluginKey {
            format: "CLAP".into(),
            id: id.into(),
            name: name.into(),
            vendor: String::new(),
            bundle_path: String::new(),
        },
        state: vec![],
        preset_name: Some(preset.into()),
        bypass,
    }
}

/// A new keyboard playing what `screen` shows.
fn session(screen: &Screen) -> Result<Session, Box<dyn Error>> {
    let surge = (
        "org.surge-synth-team.surge-xt",
        "Surge XT",
        "Patches/Basses/Bass 1.fxp",
    );
    let effects = screen.effects.iter();
    let container = Container {
        name: if screen.drums { "Drums" } else { "Bass" }.into(),
        drums: screen.drums,
        patch: Patch {
            instrument: (!screen.drums).then(|| slot(surge, false)),
            effects: effects.map(|&(e, bypass)| slot(e, bypass)).collect(),
            ..Patch::default()
        },
        kit: None,
        voicing: None,
        loop_events: vec![],
    };
    let mut session = Session::new(|_| false);
    let mut status = serde_json::to_value(session.status())?;
    status["view"] = screen.view.into();
    let status = serde_json::from_value::<Status>(status)?;
    session.restore(Some(vec![container]), Some(status));
    Ok(session)
}

/// Draws `screen` in a window of its size, into its file in `dir`; `player` is
/// cat-plugin-player's directory.
fn write(dir: &Path, player: &Path, screen: Screen) -> Result<(), Box<dyn Error>> {
    let mut session = session(&screen)?;
    let images = Images::load(player);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(screen.size)
        .with_pixels_per_point(SCALE)
        .with_theme(egui::Theme::Dark)
        .with_context_setup(|ctx| {
            add_japanese_font(ctx);
            plugin_images::provide(ctx, images);
        })
        .wgpu()
        .build_ui(move |ui| {
            // The harness puts a margin around its contents, which the app's window does not have.
            let window = egui::UiBuilder::new().max_rect(ui.ctx().content_rect());
            ui.scope_builder(window, |ui| {
                if screen.help {
                    keyboard::help_contents(ui, &session);
                } else {
                    keyboard::frame(ui, &mut session);
                }
            });
        });
    if let Some(at) = screen.pointer {
        harness.hover_at(at);
    }
    if screen.editing {
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::X);
        harness.key_press(egui::Key::K);
    }
    if screen.arpeggio {
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::A);
    }
    if screen.folded {
        // The keyboard has the keys first.
        harness.key_press(egui::Key::F6);
        harness.run();
        harness.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::F6);
    }
    harness.run();
    let path = dir.join(format!("{}.png", screen.name));
    harness.render()?.save(&path)?;
    println!("{}", path.display());
    Ok(())
}
