//! `layout-auto.toml` as text: the main tree in `[root]` and each OS window's tree in a
//! `[[window]]`, in the `row`/`column`/`tabs`/`view` form of repl-plugin-player's
//! `layout-auto.toml`, with the windows' places and the folded groups in `folded_tabs`.
//! A pane the text leaves out is closed; a text without a tree has the default layout.
use super::{Layout, Pane, float::Float, geometry};
use crate::i18n::{render, t};
use eframe::egui;
use egui_tiles::{LinearDir, TileId, Tiles, Tree};

mod write;
pub(super) use write::write;

/// The view name of each pane.
const VIEWS: [(&str, Pane); 9] = [
    ("keyboard", Pane::Keyboard),
    ("settings", Pane::Settings),
    ("piano", Pane::Piano),
    ("history", Pane::History),
    ("oscilloscope", Pane::Oscilloscope),
    ("lissajous", Pane::Lissajous),
    ("spectrum", Pane::Spectrum),
    ("chain", Pane::Chain),
    ("arpeggio", Pane::Arpeggio),
];
const FOLDED: &str = "folded_tabs";
/// The keys of a window's place: the outer position and the inner size.
const PLACE: [&str; 4] = ["x", "y", "width", "height"];
/// The keys a tabs container reads from its children.
const TAB_KEYS: &[&str] = &["active"];
const KINDS: [&str; 5] = ["view", "row", "column", "tabs", "grid"];

fn view_name(pane: Pane) -> &'static str {
    VIEWS
        .iter()
        .find(|(_, p)| *p == pane)
        .map_or("", |(n, _)| n)
}

pub(super) fn misplaced(key: &str) -> String {
    render("layout_misplaced", &[("key", key.into())])
}

fn node_error() -> String {
    let kinds = KINDS.join(t("layout_separator"));
    render("layout_node", &[("kinds", kinds)])
}

/// The error of the view `name`, with `key` saying what is wrong with it.
fn view_error(key: &str, name: &str) -> String {
    render(key, &[("name", name.into())])
}

/// The layout the text describes.
pub(super) fn read(text: &str) -> Result<Layout, String> {
    read_table(toml::from_str(text).map_err(|e| e.to_string())?)
}

/// The layout the parsed text describes.
pub(super) fn read_table(mut root: toml::Table) -> Result<Layout, String> {
    let folded = root.remove(FOLDED);
    let main = match root.remove("main") {
        None => None,
        Some(toml::Value::Table(main)) => {
            if let Some(key) = main.keys().find(|k| !PLACE.contains(&k.as_str())) {
                return Err(misplaced(key));
            }
            rect(&main)?
        }
        Some(_) => return Err(misplaced("main")),
    };
    let mut layout = Layout::default();
    if root.contains_key("root") || root.contains_key("window") {
        layout.tree = Tree::empty(layout.tree.id());
        let mut seen = vec![];
        for (key, value) in &root {
            match (key.as_str(), value) {
                ("root", toml::Value::Table(table)) => {
                    let mut tiles = Tiles::default();
                    let root = build(&mut tiles, table, &[], &mut seen)?;
                    layout.tree = Tree::new(layout.tree.id(), root, tiles);
                }
                ("window", toml::Value::Array(windows)) => {
                    for window in windows {
                        let window = window.as_table().ok_or_else(|| misplaced("window"))?;
                        let first = seen.len();
                        let mut tiles = Tiles::default();
                        let root = build(&mut tiles, window, &PLACE, &mut seen)?;
                        let first = *seen.get(first).ok_or_else(node_error)?;
                        let float = Float::new(first, root, tiles);
                        if let Some(rect) = rect(window)? {
                            layout.placed.insert(float.id, rect);
                        }
                        layout.floating.push(float);
                    }
                }
                _ => return Err(misplaced(key)),
            }
        }
        if !seen.contains(&Pane::Keyboard) {
            let keyboard = view_name(Pane::Keyboard);
            return Err(view_error("layout_no_keyboard", keyboard));
        }
    } else if let Some(key) = root.keys().next() {
        return Err(misplaced(key));
    }
    layout.main = main;
    match folded {
        None => {}
        Some(toml::Value::Array(saved)) => {
            layout.folded = foldable(&layout)
                .filter(|(_, identity)| saved.contains(identity))
                .map(|(members, _)| members)
                .collect();
        }
        Some(_) => return Err(misplaced(FOLDED)),
    }
    Ok(layout)
}

/// The groups of every window that can fold, by their sorted panes and by the text
/// `folded_tabs` names them with.
fn foldable(layout: &Layout) -> impl Iterator<Item = (Vec<Pane>, toml::Value)> + '_ {
    std::iter::once(&layout.tree)
        .chain(layout.floating.iter().map(|f| &f.tree))
        .flat_map(|tree| {
            let groups = geometry::groups(tree);
            let foldable = groups.len() > 1;
            groups.into_iter().filter(move |_| foldable).map(|group| {
                let identity = group.members.iter().map(|&pane| {
                    let mut id = toml::Table::new();
                    id.insert("view".into(), toml::Value::String(view_name(pane).into()));
                    toml::Value::Table(id)
                });
                let identity = toml::Value::Array(identity.collect());
                (group.members, identity)
            })
        })
}

/// `x`, `y`, `width`, `height` together, or none of them.
fn rect(window: &toml::Table) -> Result<Option<egui::Rect>, String> {
    let values: Vec<_> = (PLACE.iter())
        .filter_map(|key| number(window.get(*key)?))
        .collect();
    match values[..] {
        [] if PLACE.iter().all(|key| !window.contains_key(*key)) => Ok(None),
        [x, y, width, height] if width > 0.0 && height > 0.0 => Ok(Some(
            egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(width, height)),
        )),
        _ => Err(t("layout_place").into()),
    }
}

fn number(value: &toml::Value) -> Option<f32> {
    match value {
        toml::Value::Integer(value) => Some(*value as f32),
        toml::Value::Float(value) if value.is_finite() => Some(*value as f32),
        _ => None,
    }
}

/// One node table into `tiles`; `allowed` are the keys its parent reads from it. A view
/// outside tabs gets tabs of its own, as `all_panes_must_have_tabs` wants.
fn build(
    tiles: &mut Tiles<Pane>,
    table: &toml::Table,
    allowed: &[&str],
    seen: &mut Vec<Pane>,
) -> Result<TileId, String> {
    if let Some(key) =
        (table.keys()).find(|k| !KINDS.contains(&k.as_str()) && !allowed.contains(&k.as_str()))
    {
        return Err(misplaced(key));
    }
    let mut found = KINDS
        .iter()
        .filter_map(|kind| Some((*kind, table.get(*kind)?)));
    let (Some((kind, value)), None) = (found.next(), found.next()) else {
        return Err(node_error());
    };
    if kind == "view" {
        let name = value.as_str().unwrap_or("");
        let Some(&(_, pane)) = VIEWS.iter().find(|(view, _)| *view == name) else {
            return Err(view_error("layout_unknown_view", name));
        };
        if seen.contains(&pane) {
            return Err(view_error("layout_view_twice", name));
        }
        seen.push(pane);
        let pane = tiles.insert_pane(pane);
        return Ok(if allowed == TAB_KEYS {
            pane
        } else {
            tiles.insert_tab_tile(vec![pane])
        });
    }
    let children = value.as_array().ok_or_else(node_error)?;
    let child_keys: &[&str] = match kind {
        "row" => &["width"],
        "column" => &["height"],
        "tabs" => TAB_KEYS,
        _ => &[],
    };
    let mut ids = vec![];
    for child in children {
        let child = child.as_table().ok_or_else(node_error)?;
        ids.push((build(tiles, child, child_keys, seen)?, child));
    }
    let only: Vec<_> = ids.iter().map(|(id, _)| *id).collect();
    Ok(match kind {
        "row" | "column" => {
            let dir = if kind == "row" {
                LinearDir::Horizontal
            } else {
                LinearDir::Vertical
            };
            let mut linear = egui_tiles::Linear::new(dir, only);
            for (id, child) in &ids {
                if let Some(share) = child.get(child_keys[0]).and_then(number) {
                    linear.shares.set_share(*id, share);
                }
            }
            tiles.insert_container(linear)
        }
        "tabs" => {
            let mut tabs = egui_tiles::Tabs::new(only);
            let active = (ids.iter()).find(|(_, child)| {
                child.get("active").and_then(toml::Value::as_bool) == Some(true)
            });
            if let Some((id, _)) = active {
                tabs.set_active(*id);
            }
            tiles.insert_container(tabs)
        }
        _ => tiles.insert_container(egui_tiles::Grid::new(only)),
    })
}
