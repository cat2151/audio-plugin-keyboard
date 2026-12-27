//! `layout-presets.toml`: named layouts in the form of `layout-auto.toml`. One that does not
//! read stays in the list with its error, so the others can still be chosen.
use crate::keyboard::dock::{GAP, Layout, Pane, Resize, file};
use eframe::egui;
use egui_tiles::{Container, LinearDir, Tile, TileId, Tiles};
use std::path::PathBuf;
use std::sync::OnceLock;

const FILE: &str = "layout-presets.toml";
const EMBEDDED: &str = include_str!("../../../../layout-presets.toml");

pub(in crate::keyboard) struct Preset {
    pub(super) name: String,
    layout: Result<toml::Table, String>,
}

impl Preset {
    /// `layout` is the preset's table without `name`, or why it cannot be read.
    #[cfg(test)]
    pub(in crate::keyboard) fn new(name: String, layout: Result<toml::Table, String>) -> Self {
        Self { name, layout }
    }

    /// The preset's layout; without `[main]` the main window keeps its place and takes the
    /// size its panes need.
    pub(super) fn read(&self) -> Result<Layout, String> {
        let mut layout = (self.layout.clone())
            .and_then(file::read_table)
            .map_err(|error| format!("{}: {error}", self.name))?;
        if layout.main.is_none()
            && let Some(root) = layout.tree.root
        {
            let size = room(&layout.tree.tiles, root);
            layout.resize.push(Resize::To(size));
        }
        Ok(layout)
    }
}

/// What `tile` takes with each pane at least at its room under the shares of its splits.
fn room(tiles: &Tiles<Pane>, tile: TileId) -> egui::Vec2 {
    let gaps = |count: usize| GAP * count.saturating_sub(1) as f32;
    match tiles.get(tile) {
        Some(Tile::Pane(pane)) => pane.room(),
        Some(Tile::Container(Container::Tabs(tabs))) => (tabs.children.iter())
            .map(|&child| room(tiles, child))
            .fold(egui::Vec2::ZERO, egui::Vec2::max),
        Some(Tile::Container(Container::Linear(linear))) => {
            let children = &linear.children;
            let total: f32 = children.iter().map(|&c| linear.shares[c]).sum();
            let mut size = egui::Vec2::ZERO;
            for &child in children {
                let need = room(tiles, child);
                let part = linear.shares[child] / total;
                size = match linear.dir {
                    LinearDir::Horizontal => size.max(egui::vec2(need.x / part, need.y)),
                    LinearDir::Vertical => size.max(egui::vec2(need.x, need.y / part)),
                };
            }
            match linear.dir {
                LinearDir::Horizontal => size + egui::vec2(gaps(children.len()), 0.0),
                LinearDir::Vertical => size + egui::vec2(0.0, gaps(children.len())),
            }
        }
        // As many columns as the square root of the cells, in equal cells.
        Some(Tile::Container(Container::Grid(grid))) => {
            let cells: Vec<_> = grid.children().map(|&c| room(tiles, c)).collect();
            let columns = (cells.len() as f32).sqrt().ceil().max(1.0) as usize;
            let rows = cells.len().div_ceil(columns);
            let cell = cells.into_iter().fold(egui::Vec2::ZERO, egui::Vec2::max);
            egui::vec2(
                cell.x * columns as f32 + gaps(columns),
                cell.y * rows as f32 + gaps(rows),
            )
        }
        None => egui::Vec2::ZERO,
    }
}

/// The presets of the file: an exe built in this repository reads the source tree's file, once,
/// so an edit needs only a restart; any other exe has the copy built into it.
pub(in crate::keyboard) fn load() -> Result<Vec<Preset>, String> {
    static TEXT: OnceLock<Result<String, String>> = OnceLock::new();
    let text = TEXT.get_or_init(|| match source_root() {
        Some(root) => {
            let path = root.join(FILE);
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
        }
        None => Ok(EMBEDDED.to_owned()),
    });
    parse(text.as_deref().map_err(Clone::clone)?)
}

/// The repository that built this exe: the first folder above it whose `Cargo.toml` names this
/// package.
pub(in crate::keyboard) fn source_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().find_map(|dir| {
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
        let manifest: toml::Table = toml::from_str(&manifest).ok()?;
        let name = manifest.get("package")?.get("name")?.as_str()?;
        (name == env!("CARGO_PKG_NAME")).then(|| dir.to_owned())
    })
}

/// The presets of the text of `layout-presets.toml`; a preset without a name is listed by its
/// number, with the error.
pub(in crate::keyboard) fn parse(text: &str) -> Result<Vec<Preset>, String> {
    let error = |error: String| format!("{FILE}: {error}");
    let root: toml::Table = toml::from_str(text).map_err(|e| error(e.to_string()))?;
    let mut presets = vec![];
    for (key, value) in root {
        match (key.as_str(), value) {
            ("preset", toml::Value::Array(items)) => presets = items,
            _ => return Err(error(file::misplaced(&key))),
        }
    }
    let read = |(index, preset)| {
        let toml::Value::Table(mut layout) = preset else {
            return Err(error(file::misplaced("preset")));
        };
        Ok(match layout.remove("name") {
            Some(toml::Value::String(name)) if !name.trim().is_empty() => Preset {
                name,
                layout: Ok(layout),
            },
            _ => Preset {
                name: format!("#{}", index + 1),
                layout: Err(crate::i18n::t("picker_no_name").into()),
            },
        })
    };
    presets.into_iter().enumerate().map(read).collect()
}
