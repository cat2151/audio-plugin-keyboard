//! The window as `egui_tiles`: the instrument with its effects, the keyboard, the settings, the
//! piano and the history are tabs that can be split, moved, folded and floated in OS windows of
//! their own. Keys go to the active pane of the focused tabs of the focused window.
use super::{Session, analysis_panes, arpeggio, effects, history_window, piano, window};
use eframe::egui;
use egui_tiles::{Container, Linear, LinearDir, Tile, TileId, Tiles, Tree};
use std::collections::{HashMap, HashSet};

mod collapse;
mod file;
mod finder;
mod float;
mod geometry;
pub(super) mod layout_history;
mod panes;
mod persist;
pub(super) mod picker;

pub(super) use float::Host;
pub(super) use panes::show;
use panes::{Panes, draw, title};
pub(super) use persist::LayoutFile;
pub(super) use picker::Picker;

/// The height of each tab bar.
pub(super) const TAB_BAR: f32 = 24.0;
/// Between two tabs side by side.
const GAP: f32 = 1.0;
/// The window with the keyboard alone.
const KEYBOARD_ALONE: egui::Vec2 = egui::vec2(window::PANE.x, window::PANE.y + TAB_BAR);
/// The window with the default layout.
pub const SIZE: egui::Vec2 = egui::vec2(
    window::PANE.x,
    effects::PANE.y + TAB_BAR + GAP + KEYBOARD_ALONE.y,
);
/// Until the settings rows are first measured.
const SETTINGS: egui::Vec2 = egui::vec2(420.0, 380.0);
const HISTORY: egui::Vec2 = egui::vec2(560.0, 420.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Pane {
    Keyboard,
    Settings,
    Piano,
    History,
    Oscilloscope,
    Lissajous,
    Spectrum,
    /// The instrument and its effects.
    Chain,
    Arpeggio,
}

impl Pane {
    /// What a new tab group of the pane takes, its tab bar included.
    pub(super) fn room(self) -> egui::Vec2 {
        let inner = match self {
            Self::Keyboard => window::PANE,
            Self::Settings => SETTINGS,
            Self::Piano => piano::SIZE,
            Self::History => HISTORY,
            Self::Oscilloscope => analysis_panes::OSCILLOSCOPE,
            Self::Lissajous => analysis_panes::LISSAJOUS,
            Self::Spectrum => analysis_panes::SPECTRUM,
            Self::Chain => effects::PANE,
            Self::Arpeggio => arpeggio::SIZE,
        };
        inner + egui::vec2(0.0, TAB_BAR)
    }

    /// Its keys play the pads.
    pub(super) fn plays(self) -> bool {
        !matches!(self, Self::Settings | Self::History)
    }

    /// Opened beside the keyboard: the instrument and its effects above it, the piano and the
    /// arpeggio below it, the others to its right.
    fn side(self) -> LinearDir {
        match self {
            Self::Piano | Self::Chain | Self::Arpeggio => LinearDir::Vertical,
            Self::Keyboard
            | Self::Settings
            | Self::History
            | Self::Oscilloscope
            | Self::Lissajous
            | Self::Spectrum => LinearDir::Horizontal,
        }
    }
}

/// A change of the window's inner size.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Resize {
    /// Grown or shrunk by `add`, and at least `min`.
    By {
        add: egui::Vec2,
        min: egui::Vec2,
    },
    To(egui::Vec2),
}

impl Resize {
    fn apply(self, size: egui::Vec2) -> egui::Vec2 {
        match self {
            Self::By { add, min } => (size + add).max(min),
            Self::To(size) => size,
        }
    }
}

/// What is asked of the layout while a tree is out to be drawn; done once it is back.
#[derive(Clone, Copy)]
enum Later {
    Open(Pane, bool),
    Close(Pane),
    Toggle(Pane, bool),
    Reset,
}

/// Where every pane is: in the main window's tree, or in the tree of an OS window of its own.
pub(super) struct Layout {
    pub(super) tree: Tree<Pane>,
    /// The main window's tabs the keys go to while it has them; see `focused_group_in`.
    focus: Option<TileId>,
    floating: Vec<float::Float>,
    /// The window the keys go to; see `keys`.
    host: Host,
    /// Windows brought to the front on the next frame.
    fresh: Vec<egui::ViewportId>,
    /// The main tree's pane tile asked to float; it does once every window of the frame is
    /// drawn, so no widget of it is drawn twice in a frame.
    floated: Option<TileId>,
    /// Asked for since the last frame applied them.
    resize: Vec<Resize>,
    /// The folded groups, each by its panes sorted.
    folded: HashSet<Vec<Pane>>,
    /// The finder of Ctrl+Shift+F6, over the groups of a window.
    finder: Option<(Host, finder::Finder)>,
    /// The panes of the tree out to be drawn.
    lent: Vec<Pane>,
    later: Vec<Later>,
    /// Where an OS window is asked to be: outer position, inner size.
    placed: HashMap<egui::ViewportId, egui::Rect>,
    /// Where a window, the main one included, was last drawn, in the same terms.
    seen: HashMap<egui::ViewportId, egui::Rect>,
    /// The main window's place as `[main]` of the file had it.
    pub(super) main: Option<egui::Rect>,
    /// Frames left in which the main window may not yet be where it was asked to be.
    main_hold: u8,
}

fn simplification() -> egui_tiles::SimplificationOptions {
    egui_tiles::SimplificationOptions {
        all_panes_must_have_tabs: true,
        ..Default::default()
    }
}

impl Default for Layout {
    /// The instrument and its effects above the keyboard, which has the keys.
    fn default() -> Self {
        let mut tiles = Tiles::default();
        let groups = [Pane::Chain, Pane::Keyboard].map(|pane| {
            let child = tiles.insert_pane(pane);
            (tiles.insert_tab_tile(vec![child]), pane.room().y)
        });
        let mut column = Linear::new(LinearDir::Vertical, groups.map(|(g, _)| g).to_vec());
        for (group, height) in groups {
            column.shares.set_share(group, height);
        }
        let root = tiles.insert_container(column);
        Self {
            tree: Tree::new(egui::Id::unique("keyboard-dock"), root, tiles),
            focus: None,
            floating: vec![],
            host: Host::Main,
            fresh: vec![],
            floated: None,
            resize: vec![],
            folded: HashSet::new(),
            finder: None,
            lent: vec![],
            later: vec![],
            placed: HashMap::new(),
            seen: HashMap::new(),
            main: None,
            main_hold: 0,
        }
    }
}

impl Layout {
    /// Whether `pane` is in some window.
    pub(super) fn has(&self, pane: Pane) -> bool {
        self.lent.contains(&pane) || self.host_of(pane).is_some()
    }

    /// The tabs holding `pane` in the main window.
    pub(super) fn group(&self, pane: Pane) -> Option<TileId> {
        self.group_in(Host::Main, pane)
    }

    /// The tabs holding `pane` in `host`.
    fn group_in(&self, host: Host, pane: Pane) -> Option<TileId> {
        let tiles = &self.tree_of(host)?.tiles;
        tiles.parent_of(tiles.find_pane(&pane)?)
    }

    /// The pane the keys go to; none while every group of the window is folded.
    #[cfg(test)]
    pub(super) fn focused(&self) -> Option<Pane> {
        self.focused_in(self.keys())
    }

    /// The pane the keys of `host` go to.
    pub(super) fn focused_in(&self, host: Host) -> Option<Pane> {
        let tiles = &self.tree_of(host)?.tiles;
        let Some(Tile::Container(Container::Tabs(tabs))) = tiles.get(self.focused_group_in(host)?)
        else {
            return None;
        };
        let active = tabs.active.or(tabs.children.first().copied())?;
        tiles.get_pane(&active).copied()
    }

    /// Whether the finder of Ctrl+Shift+F6 has the keys.
    pub(super) fn finding(&self) -> bool {
        self.finder.is_some()
    }

    /// The panes of the main window in tree order.
    #[cfg(test)]
    pub(super) fn panes(&self) -> Vec<Pane> {
        let mut panes = vec![];
        if let Some(root) = self.tree.root {
            collect_panes(&self.tree.tiles, root, &mut panes);
        }
        panes
    }

    /// Makes `pane` the active tab of its tabs, in the window it is in.
    fn reveal(&mut self, pane: Pane) -> Option<(Host, TileId)> {
        let host = self.host_of(pane)?;
        let tiles = &mut self.tree_mut(host)?.tiles;
        let tile = tiles.find_pane(&pane)?;
        let group = tiles.parent_of(tile)?;
        if let Some(Tile::Container(Container::Tabs(tabs))) = tiles.get_mut(group) {
            tabs.set_active(tile);
        }
        Some((host, group))
    }

    /// Puts `pane` in new tabs beside the keyboard's, or the main window's focused tabs while
    /// the keyboard is elsewhere, and grows the main window by what the new tabs take.
    fn split(&mut self, pane: Pane) -> TileId {
        let anchor = (self.group(Pane::Keyboard)).or_else(|| self.focused_group_in(Host::Main));
        let tiles = &mut self.tree.tiles;
        let child = tiles.insert_pane(pane);
        let group = tiles.insert_tab_tile(vec![child]);
        let Some(anchor) = anchor else {
            self.tree.root = Some(group);
            return group;
        };
        let dir = pane.side();
        let after = usize::from(pane != Pane::Chain);
        let along = |v: egui::Vec2| match dir {
            LinearDir::Horizontal => v.x,
            LinearDir::Vertical => v.y,
        };
        let room = pane.room();
        // Shares in points, so the tabs there keep their size once the window grows.
        let extent =
            |tiles: &Tiles<Pane>, t: TileId| tiles.rect(t).map_or(1.0, |r| along(r.size()));
        let parent = tiles.parent_of(anchor);
        match parent.and_then(|p| tiles.get(p)) {
            Some(Tile::Container(Container::Linear(l))) if l.dir == dir => {
                let mut l = l.clone();
                for &c in &l.children.clone() {
                    l.shares.set_share(c, extent(tiles, c));
                }
                let at = l.children.iter().position(|&c| c == anchor).unwrap_or(0);
                l.children.insert(at + after, group);
                l.shares.set_share(group, along(room));
                *tiles.get_mut(parent.unwrap()).unwrap() = Tile::Container(Container::Linear(l));
            }
            _ => {
                let mut children = vec![anchor];
                children.insert(after, group);
                let mut l = Linear::new(dir, children);
                l.shares.set_share(anchor, extent(tiles, anchor));
                l.shares.set_share(group, along(room));
                let linear = tiles.insert_container(Container::Linear(l));
                match parent.and_then(|p| tiles.get_mut(p)) {
                    Some(Tile::Container(c)) => {
                        let _ = c.replace_child(anchor, linear);
                    }
                    _ => self.tree.root = Some(linear),
                }
            }
        }
        let (add, min) = match dir {
            LinearDir::Horizontal => (egui::vec2(room.x + GAP, 0.0), egui::vec2(0.0, room.y)),
            LinearDir::Vertical => (egui::vec2(0.0, room.y + GAP), egui::vec2(room.x, 0.0)),
        };
        self.resize.push(Resize::By { add, min });
        group
    }

    /// Takes `pane` out; the keyboard stays. A window of its own left empty goes.
    fn remove(&mut self, pane: Pane) {
        let Some(host) = self.host_of(pane).filter(|_| pane != Pane::Keyboard) else {
            return;
        };
        let tree = self.tree_mut(host).unwrap();
        let tile = tree.tiles.find_pane(&pane).unwrap();
        let freed = freed(&tree.tiles, tile).filter(|_| host == Host::Main);
        tree.remove_recursively(tile);
        tree.simplify(&simplification());
        self.resize.extend(freed);
        self.prune();
    }

    /// Takes the tree of `host` out to be drawn; what is asked meanwhile waits for `give_back`.
    fn lend(&mut self, host: Host) -> Option<Tree<Pane>> {
        let tree = self.tree_mut(host)?;
        let empty = Tree::empty(tree.id());
        let tree = std::mem::replace(tree, empty);
        if let Some(root) = tree.root {
            collect_panes(&tree.tiles, root, &mut self.lent);
        }
        Some(tree)
    }

    fn give_back(&mut self, host: Host, tree: Tree<Pane>) {
        if let Some(lent) = self.tree_mut(host) {
            *lent = tree;
        }
        self.lent.clear();
    }

    /// Waits with `later` while a tree is out to be drawn.
    fn wait(&mut self, later: Later) -> bool {
        let lent = !self.lent.is_empty();
        if lent {
            self.later.push(later);
        }
        lent
    }
}

/// The panes under `tile`, in tree order.
fn collect_panes(tiles: &Tiles<Pane>, tile: TileId, panes: &mut Vec<Pane>) {
    match tiles.get(tile) {
        Some(Tile::Pane(pane)) => panes.push(*pane),
        Some(Tile::Container(c)) => c.children().for_each(|&t| collect_panes(tiles, t, panes)),
        None => {}
    }
}

/// The window shrinks by the tabs that go with the last pane in them, along their split.
fn freed(tiles: &Tiles<Pane>, tile: TileId) -> Option<Resize> {
    let group = tiles.parent_of(tile)?;
    let Some(Tile::Container(Container::Tabs(tabs))) = tiles.get(group) else {
        return None;
    };
    if tabs.children.len() > 1 {
        return None;
    }
    let Some(Tile::Container(Container::Linear(l))) = tiles.get(tiles.parent_of(group)?) else {
        return None;
    };
    let size = tiles.rect(group)?.size();
    let add = match l.dir {
        LinearDir::Horizontal => egui::vec2(-(size.x + GAP), 0.0),
        LinearDir::Vertical => egui::vec2(0.0, -(size.y + GAP)),
    };
    Some(Resize::By {
        add,
        min: KEYBOARD_ALONE,
    })
}

/// Brings `pane` to the front, opening it beside the keyboard if it is closed; `focus` sends
/// the keys to it.
pub(super) fn open(s: &mut Session, pane: Pane, focus: bool) {
    if s.dock.wait(Later::Open(pane, focus)) {
        return;
    }
    s.dock.unfold(pane);
    let (host, group) = match s.dock.reveal(pane) {
        Some(found) => found,
        None => (Host::Main, s.dock.split(pane)),
    };
    if focus {
        s.dock.set_focus(host, Some(group));
        s.dock.raise(host);
    }
    history_window::follow(s);
}

/// Closes `pane`; the keys go to the tabs left where it was, else to the keyboard's.
pub(super) fn close(s: &mut Session, pane: Pane) {
    if s.dock.wait(Later::Close(pane)) {
        return;
    }
    s.dock.remove(pane);
    history_window::follow(s);
}

pub(super) fn toggle(s: &mut Session, pane: Pane, focus: bool) {
    if s.dock.wait(Later::Toggle(pane, focus)) {
        return;
    }
    if s.dock.has(pane) {
        close(s, pane);
    } else {
        open(s, pane, focus);
    }
}

/// Back to the default layout, in a window of its size, once the layout it replaces is kept in the
/// layout history; while the layout file does not read, without keeping it.
pub(super) fn reset(s: &mut Session) {
    if s.dock.wait(Later::Reset) {
        return;
    }
    if let Some(file) = s.layout_file.as_ref().filter(|f| f.error.is_empty())
        && let Err(error) = file.archive(&s.dock)
    {
        s.fail(error);
        return;
    }
    s.dock = Layout::default();
    s.dock.resize.push(Resize::To(SIZE));
    history_window::follow(s);
}
