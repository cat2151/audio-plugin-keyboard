//! One frame of a tree: the panes drawn through `egui_tiles`, and what was clicked on them.
use super::{
    GAP, Host, Later, Pane, Session, TAB_BAR, close, collapse, float, freed, open, reset,
    simplification, toggle,
};
use crate::i18n::t;
use crate::keyboard::{
    analysis_panes, arpeggio, effects, history_window, piano, settings_window, window,
};
use eframe::egui;
use egui_tiles::{Tile, TileId, Tiles, UiResponse};

/// Borrows the session for one frame of `Tree::ui`.
pub(super) struct Panes<'a> {
    pub(super) s: &'a mut Session,
    /// The window of the tree.
    host: Host,
    /// The pane tile pressed on this frame, its tab or its contents.
    touched: Option<TileId>,
    /// The pane tiles whose tabs' close button was clicked on this frame.
    closed: Vec<TileId>,
    /// The pane tile whose tab menu asked for a window of its own.
    float: Option<TileId>,
    pub(super) collapse: collapse::Frame,
}

/// The name on the pane's tab.
pub(super) fn title(s: &Session, pane: Pane) -> String {
    match pane {
        Pane::Keyboard => t("pane_keyboard").into(),
        Pane::Settings => t("pane_settings").into(),
        Pane::Piano => t("pane_piano").into(),
        Pane::History => history_window::title(s),
        Pane::Oscilloscope => t("pane_oscilloscope").into(),
        Pane::Lissajous => t("pane_lissajous").into(),
        Pane::Spectrum => t("pane_spectrum").into(),
        Pane::Chain => t("pane_chain").into(),
        Pane::Arpeggio => t("pane_arpeggio").into(),
    }
}

impl egui_tiles::Behavior<Pane> for Panes<'_> {
    fn pane_ui(&mut self, ui: &mut egui::Ui, tile: TileId, pane: &mut Pane) -> UiResponse {
        if self.strip(ui, tile, *pane) {
            return UiResponse::None;
        }
        if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(ui.max_rect()) {
            self.touched = Some(tile);
        }
        let s = &mut *self.s;
        let frame = match pane {
            Pane::Keyboard => window::frame(ui.style(), s),
            _ => egui::Frame::central_panel(ui.style()),
        };
        frame.show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            match pane {
                Pane::Keyboard => window::pane(ui, s, self.host),
                Pane::Settings => {
                    egui::ScrollArea::both()
                        .auto_shrink(false)
                        .show(ui, |ui| settings_window::rows(ui, s));
                }
                Pane::Piano => piano::show(ui, s),
                Pane::History => history_window::pane(ui, s),
                Pane::Oscilloscope => analysis_panes::oscilloscope(ui, s),
                Pane::Lissajous => analysis_panes::lissajous(ui, s),
                Pane::Spectrum => analysis_panes::spectrum(ui, s),
                Pane::Chain => effects::show(ui, s),
                Pane::Arpeggio => arpeggio::show(ui, s),
            }
        });
        UiResponse::None
    }

    fn tab_title_for_pane(&mut self, pane: &Pane) -> egui::WidgetText {
        title(self.s, *pane).into()
    }

    /// The keyboard holds ☰, the only way to open the others again.
    fn is_tab_closable(&self, tiles: &Tiles<Pane>, tile: TileId) -> bool {
        matches!(tiles.get(tile), Some(Tile::Pane(p)) if *p != Pane::Keyboard)
    }

    /// The tabs are out of `tiles` while they are drawn, so what the close frees is seen after.
    fn on_tab_close(&mut self, _: &mut Tiles<Pane>, tile: TileId) -> bool {
        self.closed.push(tile);
        true
    }

    /// A tab of the main window floats from its menu.
    fn on_tab_button(
        &mut self,
        _: &mut Tiles<Pane>,
        tile: TileId,
        response: egui::Response,
    ) -> egui::Response {
        if response.clicked() || response.drag_started() {
            self.touched = Some(tile);
        }
        if self.host == Host::Main {
            let mut asked = false;
            float::menu(&response, &mut asked);
            if asked {
                self.float = Some(tile);
            }
        }
        response
    }

    fn tab_bar_height(&self, _: &egui::Style) -> f32 {
        TAB_BAR
    }

    fn gap_width(&self, _: &egui::Style) -> f32 {
        GAP
    }

    fn simplification_options(&self) -> egui_tiles::SimplificationOptions {
        simplification()
    }

    fn is_tab_bar_visible(&self, tile: TileId, _: &egui_tiles::Tabs) -> bool {
        !self.collapse.folded(tile)
    }

    fn tab_bar_left_ui(
        &mut self,
        tiles: &Tiles<Pane>,
        ui: &mut egui::Ui,
        tile: TileId,
        _: &egui_tiles::Tabs,
    ) {
        self.fold_control(tiles, ui, tile);
    }

    fn is_container_resizable(&self, _: &Tiles<Pane>, tile: TileId) -> bool {
        self.collapse.resizable(tile)
    }

    fn cycle_tabs_with_keyboard(&self) -> bool {
        self.collapse.cycle_tabs()
    }
}

/// Draws the tree of `host` in `ui`, then follows what changed in it and does what was asked
/// meanwhile.
pub(super) fn draw(ui: &mut egui::Ui, s: &mut Session, host: Host) {
    let Some(mut tree) = s.dock.lend(host) else {
        return;
    };
    if s.picker.active() {
        // The layout the list shows, as it would look, but out of reach.
        ui.visuals_mut().disabled_alpha = 1.0;
        ui.disable();
    }
    let mut panes = Panes {
        s,
        host,
        touched: None,
        closed: vec![],
        float: None,
        collapse: collapse::Frame::default(),
    };
    panes.fold(&mut tree, ui, TAB_BAR, GAP);
    tree.ui(&mut panes, ui);
    let (toggle_fold, header) = panes.unfold_shares(&mut tree);
    let (touched, closed, floated) = (panes.touched, panes.closed, panes.float);
    // Before the emptied tabs are pruned.
    let freed = closed.into_iter().filter_map(|t| freed(&tree.tiles, t));
    if host == Host::Main {
        s.dock.resize.extend(freed);
    }
    tree.simplify(&simplification());
    s.dock.give_back(host, tree);
    let pressed = touched.and_then(|t| s.dock.tree_of(host)?.tiles.parent_of(t));
    if let Some(group) = pressed {
        s.dock.set_focus(host, Some(group));
        s.dock.enter(host);
    }
    if floated.is_some() {
        s.dock.floated = floated;
    }
    collapse::after(ui.ctx(), ui.painter(), s, host, toggle_fold, header);
    s.dock.prune();
    for later in std::mem::take(&mut s.dock.later) {
        match later {
            Later::Open(pane, focus) => open(s, pane, focus),
            Later::Close(pane) => close(s, pane),
            Later::Toggle(pane, focus) => toggle(s, pane, focus),
            Later::Reset => reset(s),
        }
    }
}

/// Draws every window, then applies the asked size of the main one and keeps the layout in
/// its file.
pub(in crate::keyboard) fn show(ui: &mut egui::Ui, s: &mut Session) {
    let ctx = ui.ctx().clone();
    s.dock.see_main(&ctx);
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ui, |ui| draw(ui, s, Host::Main));
    float::windows(&ctx, s);
    if let Some(tile) = s.dock.floated.take() {
        s.dock.float(tile);
    }
    if (s.dock.finder.as_ref()).is_some_and(|(host, _)| s.dock.tree_of(*host).is_none()) {
        s.dock.finder = None;
    }
    history_window::follow(s);
    let resize = std::mem::take(&mut s.dock.resize);
    if !resize.is_empty() {
        let size = resize
            .into_iter()
            .fold(ctx.content_rect().size(), |size, r| r.apply(size));
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::InnerSize(size),
        );
    }
    super::persist::follow(&ctx, s);
}
