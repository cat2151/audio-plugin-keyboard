//! The list of presets: the selected one shows at once and is not written until it is chosen;
//! Esc and the app's exit bring back the layout the list opened with.
use super::super::{
    dock::group,
    effect_row::{CHORUS, chain, provide, settle, shown},
};
use super::*;
use crate::keyboard::dock::picker::preset::{self, Preset};

fn preset(name: &str, layout: &str) -> Preset {
    Preset::new(name.into(), Ok(toml::from_str(layout).unwrap()))
}

/// The keyboard alone, then the keyboard beside the settings.
fn presets() -> Vec<Preset> {
    vec![
        preset("鍵盤だけ", "root = { view = \"keyboard\" }"),
        preset(
            "鍵盤と設定",
            "root = { row = [{ width = 3, view = \"keyboard\" }, { width = 2, view = \"settings\" }] }",
        ),
    ]
}

/// The text on screen once the list of `presets` is drawn.
fn open_presets(ctx: &egui::Context, s: &mut Session, presets: Vec<Preset>) -> Vec<String> {
    dock::picker::open(s, Some(presets)).unwrap();
    run(ctx, s, vec![], true);
    let output = run(ctx, s, vec![], true);
    texts(&output).into_iter().map(|(text, _)| text).collect()
}

#[test]
fn typing_layout_lists_layout_presets() {
    let dir = directory("layout-preset-palette");
    let (ctx, mut s) = with_piano(&dir);
    for pane in [Pane::Keyboard, Pane::Settings, Pane::History, Pane::Piano] {
        dock::open(&mut s, pane, true);
        run(&ctx, &mut s, vec![], true);
        assert_eq!(s.dock.focused(), Some(pane));
        search(&ctx, &mut s, "layout");
        assert!(lists(&ctx, &s, "Layout presets"), "{pane:?}");
        key(&ctx, &mut s, Key::Escape);
    }
}

#[test]
fn choosing_layout_presets_opens_the_list_window() {
    let dir = directory("layout-preset-choose");
    let (ctx, mut s) = with_piano(&dir);
    choose(&ctx, &mut s, "layout presets");
    run(&ctx, &mut s, vec![], true);
    assert!(s.picker.active());
    let output = run(&ctx, &mut s, vec![], true);
    let listed: Vec<String> = texts(&output).into_iter().map(|(t, _)| t).collect();
    for row in ["開いたときの配置", "鍵盤だけ"] {
        assert!(listed.iter().any(|t| t == row), "{row}: {listed:?}");
    }
    assert!(!listed.iter().any(|t| t == "初期レイアウト"), "{listed:?}");
}

#[test]
fn a_preset_preview_is_not_written_and_escape_brings_the_layout_back() {
    let dir = directory("layout-preset-preview");
    let (ctx, mut s) = with_piano(&dir);
    let written = text(&dir);
    let listed = open_presets(&ctx, &mut s, presets());
    for row in ["開いたときの配置", "鍵盤だけ", "鍵盤と設定"] {
        assert!(listed.iter().any(|t| t == row), "{row}: {listed:?}");
    }
    // Neither the history's rows nor its naming.
    for absent in ["初期レイアウト", "名前を編集"] {
        assert!(!listed.iter().any(|t| t == absent), "{absent}: {listed:?}");
    }

    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), [Pane::Keyboard]);
    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), [Pane::Keyboard, Pane::Settings]);
    // The last row stays selected.
    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), [Pane::Keyboard, Pane::Settings]);
    poll(&ctx, &mut s);
    poll(&ctx, &mut s);
    assert_eq!(text(&dir), written);

    key(&ctx, &mut s, Key::Escape);
    assert!(!s.picker.active());
    assert_eq!(s.dock.panes(), WITH_PIANO);
    poll(&ctx, &mut s);
    assert_eq!(text(&dir), written);
}

#[test]
fn closing_the_app_while_previewing_a_preset_keeps_the_layout_before_preview() {
    let dir = directory("layout-preset-exit");
    let (ctx, mut s) = with_piano(&dir);
    open_presets(&ctx, &mut s, presets());
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), [Pane::Keyboard, Pane::Settings]);

    s.save_layout();
    assert!(!s.picker.active());
    assert_eq!(s.dock.panes(), WITH_PIANO);
    let (_, r) = kept(&dir);
    assert_eq!(r.dock.panes(), WITH_PIANO);
}

#[test]
fn enter_keeps_the_previewed_preset_in_the_file() {
    let dir = directory("layout-preset-enter");
    let (ctx, mut s) = with_piano(&dir);
    open_presets(&ctx, &mut s, presets());
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::Enter);
    assert!(!s.picker.active());
    assert!(text(&dir).contains("view = \"settings\""), "{}", text(&dir));
    let (_, r) = kept(&dir);
    assert_eq!(r.dock.panes(), [Pane::Keyboard, Pane::Settings]);
}

const BROKEN: &str = r#"
[[preset]]
name = "設定だけ"
[preset.root]
view = "settings"

[[preset]]
[preset.root]
view = "keyboard"
"#;

#[test]
fn a_preset_that_does_not_read_shows_its_error_and_cannot_be_confirmed() {
    let dir = directory("layout-preset-broken");
    let (ctx, mut s) = with_piano(&dir);
    let written = text(&dir);
    let listed = open_presets(&ctx, &mut s, preset::parse(BROKEN).unwrap());
    assert!(listed.iter().any(|t| t == "#2"), "{listed:?}");
    for name in ["設定だけ: ", "#2: "] {
        key(&ctx, &mut s, Key::ArrowDown);
        assert_eq!(s.dock.panes(), WITH_PIANO);
        let error = s.picker.error().unwrap().to_owned();
        assert!(error.starts_with(name), "{error}");
        key(&ctx, &mut s, Key::Enter);
        assert!(s.picker.active());
        poll(&ctx, &mut s);
        assert_eq!(text(&dir), written);
    }
    key(&ctx, &mut s, Key::ArrowUp);
    key(&ctx, &mut s, Key::ArrowUp);
    assert_eq!(s.picker.error(), None);
    key(&ctx, &mut s, Key::Enter);
    assert!(!s.picker.active());
}

#[test]
fn a_file_that_is_not_a_list_of_presets_is_an_error() {
    for text in [
        "[[preset]",
        "preset = 1",
        "preset = [1]",
        "[[presets]]\nname = 'a'",
    ] {
        let error = preset::parse(text).err().expect(text);
        assert!(error.starts_with("layout-presets.toml: "), "{error}");
    }
    assert!(preset::parse("").unwrap().is_empty());
    // A test exe is built in this repository, so the file is read from its source tree.
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(preset::source_root(), Some(root));
    preset::load().unwrap();
}

const ALL: [Pane; 8] = [
    Pane::Keyboard,
    Pane::Settings,
    Pane::Piano,
    Pane::History,
    Pane::Oscilloscope,
    Pane::Lissajous,
    Pane::Spectrum,
    Pane::Chain,
];

/// Every view written below `node`, as its pane.
fn written_panes(node: &toml::Value, panes: &mut Vec<Pane>) {
    match node {
        toml::Value::Table(table) => {
            if let Some(view) = table.get("view").and_then(toml::Value::as_str) {
                let pane = ALL.iter().find(|p| format!("{p:?}").to_lowercase() == view);
                panes.push(*pane.unwrap_or_else(|| panic!("view {view}")));
            }
            (table.values()).for_each(|child| written_panes(child, panes));
        }
        toml::Value::Array(items) => items.iter().for_each(|item| written_panes(item, panes)),
        _ => {}
    }
}

#[test]
fn every_preset_of_the_file_shows_the_panes_it_names() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/layout-presets.toml");
    let file: toml::Table = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let presets = file["preset"].as_array().unwrap();
    assert!(!presets.is_empty());
    let dir = directory("layout-preset-file");
    let (ctx, mut s) = with_piano(&dir);
    choose(&ctx, &mut s, "layout presets");
    run(&ctx, &mut s, vec![], true);
    assert!(s.picker.active());
    for preset in presets {
        key(&ctx, &mut s, Key::ArrowDown);
        assert_eq!(s.picker.error(), None, "{preset}");
        let mut written = vec![];
        written_panes(preset, &mut written);
        written.sort_unstable();
        let shown: Vec<Pane> = ALL.into_iter().filter(|&p| s.dock.has(p)).collect();
        assert_eq!(shown, written, "{preset}");
        // Drawn at the size the frame of the key asked for.
        run(&ctx, &mut s, vec![], true);
        every_pane_has_its_room(&s);
        if s.dock.has(Pane::Chain) {
            let [chain, keyboard] = [Pane::Chain, Pane::Keyboard].map(|p| group(&s, p));
            assert!(chain.bottom() <= keyboard.top(), "{preset}");
            let spare = chain.height() - Pane::Chain.room().y;
            assert!(spare < 1.0, "{spare} under the images: {preset}");
        }
    }
    key(&ctx, &mut s, Key::Enter);
    assert!(!s.picker.active());
}

#[test]
fn the_presets_begin_with_the_default_layout_and_the_keyboard_alone() {
    let dir = directory("layout-preset-first");
    let (ctx, mut s) = with_piano(&dir);
    provide(&ctx);
    s.set_patch(0, chain(&[CHORUS]));
    open_presets(&ctx, &mut s, preset::load().unwrap());
    for (panes, size, images) in [
        (&DEFAULT[..], SIZE, 2),
        (&[Pane::Keyboard], Pane::Keyboard.room(), 0),
    ] {
        key(&ctx, &mut s, Key::ArrowDown);
        assert_eq!(s.dock.panes(), panes);
        settle(&ctx, &mut s);
        // The shares divide it, so it is off by a rounding.
        assert!((window_size(&ctx) - size).length() < 0.01, "{panes:?}");
        assert_eq!(shown(&ctx, &mut s).len(), images);
    }
}

const PRESETS: &str = r#"
[[preset]]
name = "鍵盤と設定"
[preset.root]
row = [{ width = 3, view = "keyboard" }, { width = 2, view = "settings" }]

[[preset]]
name = "録音"
[preset.root]
row = [
    { width = 3, column = [{ view = "keyboard" }, { view = "piano" }] },
    { width = 2, view = "history" },
]

[[preset]]
name = "置き場所つき"
[preset.main]
x = 30
y = 40
width = 900
height = 500
[preset.root]
column = [{ view = "keyboard" }, { view = "piano" }]

[[preset]]
name = "鍵盤だけ"
[preset.root]
view = "keyboard"
"#;

#[test]
fn a_confirmed_preset_is_saved_and_survives_a_restart() {
    let dir = directory("layout-preset-restart");
    let (ctx, mut s) = with_piano(&dir);
    open_presets(&ctx, &mut s, preset::parse(PRESETS).unwrap());
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::Enter);
    assert!(!s.picker.active());
    poll(&ctx, &mut s);
    let saved = text(&dir);
    for view in ["keyboard", "piano", "history"] {
        assert!(saved.contains(&format!("view = \"{view}\"")), "{saved}");
    }
    let (_, r) = kept(&dir);
    assert_eq!(r.dock.panes(), [Pane::Keyboard, Pane::Piano, Pane::History]);
    assert_eq!(r.dock.panes(), s.dock.panes());
}

/// The main window last seen here: outer position, inner size.
const PLACED: egui::Rect =
    egui::Rect::from_min_max(egui::pos2(12.0, 8.0), egui::pos2(812.0, 608.0));

/// A key in the list, and what its frame asked of the main window's place and size.
fn key_moves(ctx: &egui::Context, s: &mut Session, k: Key) -> Vec<egui::ViewportCommand> {
    let output = run(ctx, s, tap(k, Modifiers::NONE).to_vec(), true);
    (output
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .into_iter())
    .flat_map(|v| v.commands.iter().cloned())
    .filter(|c| {
        matches!(
            c,
            egui::ViewportCommand::OuterPosition(_) | egui::ViewportCommand::InnerSize(_)
        )
    })
    .collect()
}

#[test]
fn only_a_preset_with_a_main_window_moves_it() {
    let dir = directory("layout-preset-main");
    let (ctx, mut s) = with_piano(&dir);
    s.dock.see_main_at(PLACED);
    open_presets(&ctx, &mut s, preset::parse(PRESETS).unwrap());
    let moves = key_moves(&ctx, &mut s, Key::ArrowDown);
    assert!(
        (moves.iter()).all(|c| matches!(c, egui::ViewportCommand::InnerSize(_))),
        "{moves:?}"
    );
    key(&ctx, &mut s, Key::ArrowDown);
    let placed = [
        egui::ViewportCommand::OuterPosition(egui::pos2(30.0, 40.0)),
        egui::ViewportCommand::InnerSize(egui::vec2(900.0, 500.0)),
    ];
    assert_eq!(key_moves(&ctx, &mut s, Key::ArrowDown), placed);
    let back = [
        egui::ViewportCommand::OuterPosition(PLACED.min),
        egui::ViewportCommand::InnerSize(PLACED.size()),
    ];
    assert_eq!(key_moves(&ctx, &mut s, Key::Escape), back);
}

/// Each pane of the main window is drawn at least at its room.
fn every_pane_has_its_room(s: &Session) {
    for pane in s.dock.panes() {
        let group = s.dock.group(pane).unwrap();
        let size = s.dock.tree.tiles.rect(group).unwrap().size();
        let room = pane.room();
        assert!(
            size.x + 0.5 >= room.x && size.y + 0.5 >= room.y,
            "{pane:?}: {size:?} < {room:?}"
        );
    }
}

#[test]
fn a_preset_without_main_grows_the_window_to_fit_its_panes() {
    let dir = directory("layout-preset-fit");
    let (ctx, mut s) = kept(&dir);
    assert_eq!(window_size(&ctx), SIZE);
    open_presets(&ctx, &mut s, preset::parse(PRESETS).unwrap());
    for panes in [
        &[Pane::Keyboard, Pane::Settings][..],
        &[Pane::Keyboard, Pane::Piano, Pane::History],
    ] {
        key(&ctx, &mut s, Key::ArrowDown);
        assert_eq!(s.dock.panes(), panes);
        // Drawn at the size the frame of the key asked for.
        run(&ctx, &mut s, vec![], true);
        let size = window_size(&ctx);
        assert!(size.x > SIZE.x, "{panes:?}: {size:?}");
        every_pane_has_its_room(&s);
    }
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowDown);
    assert_eq!(s.dock.panes(), [Pane::Keyboard]);
    assert_eq!(window_size(&ctx), Pane::Keyboard.room());
}
