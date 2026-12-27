//! Putting a layout on screen in place of the one there.
use crate::keyboard::dock::{Layout, Resize, SIZE};
use crate::keyboard::{Session, history_window};
use eframe::egui;

/// The default layout, in a window of its size, as the settings' reset leaves it.
pub(super) fn initial() -> Layout {
    let mut layout = Layout::default();
    layout.resize.push(Resize::To(SIZE));
    layout
}

/// `original` with every window where it was last seen.
pub(super) fn restored(original: &Layout) -> Layout {
    let mut layout = copy(original);
    layout
        .placed
        .extend(layout.seen.iter().map(|(&id, &rect)| (id, rect)));
    layout.main = (layout.seen.get(&egui::ViewportId::ROOT).copied()).or(layout.main);
    layout
}

/// Puts `next` on screen; the main window moves to its place unless it is there.
pub(super) fn switch(s: &mut Session, ctx: Option<&egui::Context>, mut next: Layout) {
    let root = egui::ViewportId::ROOT;
    let current = s.dock.seen.get(&root).copied();
    if let Some(rect) = current {
        next.seen.insert(root, rect);
    }
    if let (Some(ctx), Some(rect)) = (ctx, next.main)
        && current != Some(rect)
    {
        next.move_main(ctx, rect);
    }
    s.dock = next;
    history_window::follow(s);
    if let Some(ctx) = ctx {
        ctx.request_repaint();
    }
}

/// What `layout` holds, without what it was in the middle of: no finder, no tree out to be
/// drawn, nothing asked.
pub(super) fn copy(layout: &Layout) -> Layout {
    Layout {
        tree: layout.tree.clone(),
        focus: layout.focus,
        floating: layout
            .floating
            .iter()
            .map(crate::keyboard::dock::float::Float::copy)
            .collect(),
        host: layout.host,
        fresh: vec![],
        floated: None,
        resize: vec![],
        folded: layout.folded.clone(),
        finder: None,
        lent: vec![],
        later: vec![],
        placed: layout.placed.clone(),
        seen: layout.seen.clone(),
        main: layout.main,
        main_hold: 0,
    }
}
