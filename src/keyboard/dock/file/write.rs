//! The layout as the text of `layout-auto.toml`.
use super::{FOLDED, Layout, Pane, foldable, view_name};
use eframe::egui;
use egui_tiles::{Container, LinearDir, Tile, TileId, Tiles};

/// `folded_tabs` first, as keys of the top table must come before its tables.
pub(in crate::keyboard::dock) fn write(layout: &Layout) -> String {
    let folded: Vec<_> = foldable(layout)
        .filter(|(members, _)| layout.folded.contains(members))
        .map(|(_, identity)| identity)
        .collect();
    let mut text = String::new();
    if !folded.is_empty() {
        text += &format!("{FOLDED} = {}\n", toml::Value::Array(folded));
    }
    let views: Vec<_> = super::VIEWS.iter().map(|(name, _)| *name).collect();
    text += &format!("# view: {}\n", views.join(", "));
    let main = (layout.seen.get(&egui::ViewportId::ROOT).copied()).or(layout.main);
    if let Some(rect) = main {
        text += &format!("\n[main]\n{}", place(rect));
    }
    let tiles = &layout.tree.tiles;
    if let Some(root) = layout.tree.root.and_then(|root| node(tiles, root)) {
        text += &format!("\n[root]\n{root}\n");
    }
    for float in &layout.floating {
        let tiles = &float.tree.tiles;
        let Some(body) = float.tree.root.and_then(|root| node(tiles, root)) else {
            continue;
        };
        text += &format!("\n[[window]]\n{body}\n");
        if let Some(rect) = layout.seen.get(&float.id).or(layout.placed.get(&float.id)) {
            text += &place(*rect);
        }
    }
    text
}

fn place(rect: egui::Rect) -> String {
    format!(
        "x = {}\ny = {}\nwidth = {}\nheight = {}\n",
        rect.min.x.round(),
        rect.min.y.round(),
        rect.width().round(),
        rect.height().round()
    )
}

/// One tile as the keys of a table (`view = ...`, `row = [...]`); tabs of one pane are
/// written as the pane.
fn node(tiles: &Tiles<Pane>, id: TileId) -> Option<String> {
    let entry =
        |child: TileId, extra: String| node(tiles, child).map(|b| format!("{{ {extra}{b} }}"));
    Some(match tiles.get(id)? {
        Tile::Pane(pane) => format!("view = {}", toml::Value::String(view_name(*pane).into())),
        Tile::Container(Container::Tabs(tabs)) => {
            if let [only] = tabs.children[..] {
                return node(tiles, only);
            }
            let children: Vec<_> = (tabs.children.iter())
                .filter_map(|&child| {
                    let active = tabs.active == Some(child);
                    entry(child, if active { "active = true, " } else { "" }.into())
                })
                .collect();
            list("tabs", &children)?
        }
        Tile::Container(Container::Linear(linear)) => {
            let (key, share) = match linear.dir {
                LinearDir::Horizontal => ("row", "width"),
                LinearDir::Vertical => ("column", "height"),
            };
            let children: Vec<_> = (linear.children.iter())
                .filter_map(|&child| {
                    let value = (linear.shares[child] * 100.0).round() / 100.0;
                    entry(child, format!("{share} = {value}, "))
                })
                .collect();
            list(key, &children)?
        }
        Tile::Container(Container::Grid(grid)) => {
            let children: Vec<_> = (grid.children())
                .filter_map(|&child| entry(child, String::new()))
                .collect();
            list("grid", &children)?
        }
    })
}

/// `key = [...]`, one child a line; none without children.
fn list(key: &str, children: &[String]) -> Option<String> {
    if children.is_empty() {
        return None;
    }
    let lines: Vec<_> = (children.iter())
        .map(|child| format!("  {},\n", child.replace('\n', "\n  ")))
        .collect();
    Some(format!("{key} = [\n{}]", lines.concat()))
}
