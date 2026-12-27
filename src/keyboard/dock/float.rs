//! Panes outside the main window, in the trees of OS windows of their own; each window is an
//! immediate viewport (an OS window under eframe, an embedded `egui::Window` headless).
use super::{Layout, Pane, TAB_BAR, collect_panes, freed, simplification, title};
use crate::i18n::t;
use crate::keyboard::{Session, owner, palette, play, window};
use eframe::egui;
use egui_tiles::{Container, Tile, TileId, Tiles, Tree};

/// A window the panes are drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::keyboard) enum Host {
    Main,
    Float(egui::ViewportId),
}

impl Host {
    fn viewport(self) -> egui::ViewportId {
        match self {
            Self::Main => egui::ViewportId::ROOT,
            Self::Float(id) => id,
        }
    }
}

/// An OS window outside the main window, with a tree of its own.
pub(in crate::keyboard) struct Float {
    pub(in crate::keyboard) id: egui::ViewportId,
    pub(in crate::keyboard) tree: Tree<Pane>,
    /// The tabs the keys go to while the window has them.
    pub(super) focus: Option<TileId>,
    /// The main window owns the native window.
    owned: bool,
}

impl Float {
    /// A window of `pane` alone.
    fn single(pane: Pane) -> Self {
        let mut tiles = Tiles::default();
        let child = tiles.insert_pane(pane);
        let root = tiles.insert_tab_tile(vec![child]);
        Self::new(pane, root, tiles)
    }

    /// A window of the tree `root` of `tiles`, by an id of its `first` pane, so the same pane
    /// gets the same window and its place.
    pub(super) fn new(first: Pane, root: TileId, tiles: Tiles<Pane>) -> Self {
        let id = egui::ViewportId::from_hash_of(("keyboard-dock", first));
        Self {
            id,
            // Not the main tree's id: its tiles of the same number would share widget ids.
            tree: Tree::new(id.0.with("dock"), root, tiles),
            focus: None,
            owned: false,
        }
    }

    /// The same window, to be adopted again once it is drawn.
    pub(super) fn copy(&self) -> Self {
        Self {
            id: self.id,
            tree: self.tree.clone(),
            focus: self.focus,
            owned: false,
        }
    }

    pub(super) fn panes(&self) -> Vec<Pane> {
        let mut panes = vec![];
        if let Some(root) = self.tree.root {
            collect_panes(&self.tree.tiles, root, &mut panes);
        }
        panes
    }
}

impl Layout {
    /// The window the keys go to: the one last focused while it is still there, else the main.
    pub(in crate::keyboard) fn keys(&self) -> Host {
        match self.host {
            Host::Float(id) if self.floating.iter().any(|f| f.id == id) => self.host,
            _ => Host::Main,
        }
    }

    /// The keys go to `host`: it has the OS focus, or was clicked.
    pub(in crate::keyboard) fn enter(&mut self, host: Host) {
        self.host = host;
    }

    pub(super) fn tree_of(&self, host: Host) -> Option<&Tree<Pane>> {
        match host {
            Host::Main => Some(&self.tree),
            Host::Float(id) => self.floating.iter().find(|f| f.id == id).map(|f| &f.tree),
        }
    }

    pub(super) fn tree_mut(&mut self, host: Host) -> Option<&mut Tree<Pane>> {
        match host {
            Host::Main => Some(&mut self.tree),
            Host::Float(id) => (self.floating.iter_mut())
                .find(|f| f.id == id)
                .map(|f| &mut f.tree),
        }
    }

    pub(super) fn focus_of(&self, host: Host) -> Option<TileId> {
        match host {
            Host::Main => self.focus,
            Host::Float(id) => self.floating.iter().find(|f| f.id == id)?.focus,
        }
    }

    pub(super) fn set_focus(&mut self, host: Host, tabs: Option<TileId>) {
        match host {
            Host::Main => self.focus = tabs,
            Host::Float(id) => {
                if let Some(float) = self.floating.iter_mut().find(|f| f.id == id) {
                    float.focus = tabs;
                }
            }
        }
    }

    /// The window holding `pane`.
    pub(in crate::keyboard) fn host_of(&self, pane: Pane) -> Option<Host> {
        let floats = self.floating.iter().map(|f| (Host::Float(f.id), &f.tree));
        ([(Host::Main, &self.tree)].into_iter().chain(floats))
            .find(|(_, tree)| tree.tiles.find_pane(&pane).is_some())
            .map(|(host, _)| host)
    }

    /// The panes of every OS window, window by window.
    #[cfg(test)]
    pub(in crate::keyboard) fn floating_panes(&self) -> Vec<Pane> {
        self.floating.iter().flat_map(Float::panes).collect()
    }

    /// Sends the keys to `host`, bringing its window to the front when they were elsewhere.
    pub(super) fn raise(&mut self, host: Host) {
        if self.keys() != host {
            self.fresh.push(host.viewport());
        }
        self.host = host;
    }

    /// Moves the pane of `tile` out of the main tree into a window of its own, which gets the
    /// keys; the main window shrinks as when the pane closes.
    pub(super) fn float(&mut self, tile: TileId) {
        let Some(&pane) = self.tree.tiles.get_pane(&tile) else {
            return;
        };
        self.resize.extend(freed(&self.tree.tiles, tile));
        self.tree.remove_recursively(tile);
        self.tree.simplify(&simplification());
        let float = Float::single(pane);
        self.fresh.push(float.id);
        self.host = Host::Float(float.id);
        self.floating.push(float);
    }

    /// Puts every pane of window `id` back in the main tree, as tabs of its focused group.
    pub(super) fn dock_window(&mut self, id: egui::ViewportId) {
        let Some(index) = self.floating.iter().position(|f| f.id == id) else {
            return;
        };
        let float = self.floating.remove(index);
        // The pane floated again opens where its window was.
        if let Some(rect) = self.seen.remove(&id) {
            self.placed.insert(id, rect);
        }
        for pane in float.panes() {
            self.dock(pane);
        }
    }

    /// Puts `pane` as the active tab of the main window's focused group.
    fn dock(&mut self, pane: Pane) {
        let target = self.focused_group_in(Host::Main);
        let tiles = &mut self.tree.tiles;
        let child = tiles.insert_pane(pane);
        if let Some(Tile::Container(Container::Tabs(tabs))) = target.and_then(|t| tiles.get_mut(t))
        {
            tabs.add_child(child);
            tabs.set_active(child);
            return;
        }
        let root = tiles.insert_tab_tile(vec![child]);
        self.tree.root = Some(root);
    }

    /// Drops the windows left without a pane.
    pub(super) fn prune(&mut self) {
        self.floating.retain(|f| !f.tree.is_empty());
    }
}

/// The tab's menu.
pub(super) fn menu(response: &egui::Response, float: &mut bool) {
    response.context_menu(|ui| {
        if ui.button(t("dock_float")).clicked() {
            *float = true;
        }
    });
}

/// The window's title: its panes' names.
fn window_title(s: &Session, float: &Float) -> String {
    let names: Vec<_> = float.panes().into_iter().map(|p| title(s, p)).collect();
    names.join(" / ")
}

/// Inner size of a new window: its first pane's, below the row of the dock button.
fn size(float: &Float) -> egui::Vec2 {
    let room = float.panes().first().map_or(super::SIZE, |p| p.room());
    room + egui::vec2(0.0, TAB_BAR)
}

/// Draws every OS window; one that is closed or docked puts its panes back in the main tree.
/// A native window reads its own keys before its tree is drawn.
pub(super) fn windows(ctx: &egui::Context, s: &mut Session) {
    let ids: Vec<_> = s.dock.floating.iter().map(|f| f.id).collect();
    for id in ids {
        let Some(float) = s.dock.floating.iter().find(|f| f.id == id) else {
            continue;
        };
        let title = window_title(s, float);
        let placed = s.dock.placed.get(&id).copied();
        let mut builder = egui::ViewportBuilder::default()
            .with_title(title.clone())
            .with_inner_size(placed.map_or_else(|| size(float), |r| r.size()));
        if let Some(rect) = placed {
            builder = builder.with_position(rect.min);
        }
        // The list keeps the keys while a previewed layout opens its windows. Only on the frame
        // that creates the window: a changed `active` makes egui create the window again.
        if s.picker.active() && !ctx.input(|i| i.raw.viewports.contains_key(&id)) {
            builder = builder.with_active(false);
        }
        if let Some(at) = s.dock.fresh.iter().position(|&v| v == id) {
            s.dock.fresh.remove(at);
            ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
        }
        let host = Host::Float(id);
        let mut docked = false;
        let native = ctx.show_viewport_immediate(id, builder, |ui, class| {
            let native = class != egui::ViewportClass::EmbeddedWindow;
            let ctx = ui.ctx().clone();
            let suspended = native.then(|| palette::begin(&ctx, s, host)).flatten();
            if native {
                play::process(&ctx, s, host);
                let viewport = ui.input(|i| i.viewport().clone());
                docked = viewport.close_requested();
                if let (Some(outer), Some(inner)) = (viewport.outer_rect, viewport.inner_rect) {
                    let rect = egui::Rect::from_min_size(outer.min, inner.size());
                    s.dock.seen.insert(id, rect);
                }
            }
            let mut contents = |ui: &mut egui::Ui| {
                let row = egui::vec2(ui.available_width(), TAB_BAR);
                let layout = egui::Layout::left_to_right(egui::Align::Center);
                ui.allocate_ui_with_layout(row, layout, |ui| {
                    docked |= ui.button(t("dock_dock")).clicked();
                });
                super::draw(ui, s, host);
            };
            if native {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, contents);
            } else {
                contents(ui);
            }
            if native {
                palette::end(&ctx, s, suspended);
            }
            native
        });
        if docked {
            s.dock.dock_window(id);
            continue;
        }
        if let Some(float) = s.dock.floating.iter_mut().find(|f| f.id == id)
            && native
            && !float.owned
        {
            float.owned = owner::adopt(window::TITLE, &title);
        }
    }
    // The main window's own raise; a window gone before it was drawn needs none.
    if s.dock.fresh.contains(&egui::ViewportId::ROOT) {
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
    }
    s.dock.fresh.clear();
}
