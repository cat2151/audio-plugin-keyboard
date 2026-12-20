//! Candidates of every pane in one list, and a chosen candidate of another pane run there: the
//! pane opens and gets the keys first, and its keys run on the next frame once it has them.
use super::{
    super::{
        Session,
        dock::{self, Host, Pane},
    },
    catalog,
};
use crate::command_palette::{Command, Pending, pending};
use eframe::egui;
use std::collections::HashSet;

/// A chosen candidate waiting for its pane to get the keys of `host`.
pub(in crate::keyboard) struct Route {
    pending: Pending,
    host: Host,
    pane: Pane,
    /// The pane was closed when the candidate was chosen, so it had no rows to act on yet.
    opened: bool,
    /// A frame has begun since the pane was opened.
    ready: bool,
}

/// The candidates of the window `host`, each with the pane to move the keys to before it runs:
/// the focused pane's first, then the keyboard's, the settings', the history's and the
/// piano's. A candidate of the same id as one listed before is left out, and so is closing a
/// pane from another one. With every group folded, the window keys run where they are and
/// every pane's own keys are another pane's.
pub(super) fn routes(s: &Session, host: Host) -> Vec<(Command, Option<Pane>)> {
    let current = s.dock.focused_in(host);
    let order = [Pane::Keyboard, Pane::Settings, Pane::History, Pane::Piano];
    let mut seen = HashSet::new();
    let mut result = vec![];
    for pane in current.into_iter().chain(order) {
        let here = current == Some(pane);
        let (shared, own) = catalog::of(s, host, pane);
        let shared = shared.into_iter().map(|c| (c, here || current.is_none()));
        for (c, here) in shared.chain(own.into_iter().map(|c| (c, here))) {
            if !c.enabled() || (!here && c.id().starts_with("close-")) {
                continue;
            }
            if seen.insert(c.id()) {
                result.push((c, (!here).then_some(pane)));
            }
        }
    }
    result
}

/// Starts each frame: a route not taken in the frame after it was made is dropped, as its
/// window went.
pub(in crate::keyboard) fn advance(s: &mut Session) {
    match &mut s.route {
        Some(route) if route.ready => s.route = None,
        Some(route) => route.ready = true,
        None => {}
    }
}

/// Before the palette of the window `host` begins: hands it the candidate to run now, or
/// opens the pane of a chosen candidate of another pane.
pub(super) fn prepare(ctx: &egui::Context, s: &mut Session, host: Host) {
    if let Some(mut route) = s.route.take_if(|r| r.ready && r.host == host) {
        // The keys of another pane would sound the pads or do something else there.
        if s.dock.focused_in(host) == Some(route.pane) {
            if route.opened {
                let from = catalog::unopened_target(s, route.pane);
                let to = catalog::target(s, route.pane);
                route.pending.retarget(Some(from), Some(to));
            }
            pending::dispatch(ctx, route.pending);
        } else {
            pending::reopen(ctx, route.pending);
        }
        return;
    }
    let Some(chosen) = pending::take(ctx) else {
        return;
    };
    let pane = routes(s, host)
        .into_iter()
        .find(|(c, _)| chosen.runs(c))
        .and_then(|(_, pane)| pane);
    let Some(pane) = pane else {
        // Here, or no longer runnable: `begin` runs it or opens again.
        return pending::dispatch(ctx, chosen);
    };
    let opened = !s.dock.has(pane);
    dock::open(s, pane, true);
    match s.dock.host_of(pane) {
        Some(host) => {
            s.route = Some(Route {
                pending: chosen,
                host,
                pane,
                opened,
                ready: false,
            });
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
        None => pending::reopen(ctx, chosen),
    }
}
