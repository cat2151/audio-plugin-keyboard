//! The command palette of each window: Ctrl+Shift+P, before the window's keys are read.
use super::{Session, dock::Host, play};
use crate::command_palette::{self, Command, Suspended};
use eframe::egui;

mod catalog;
mod routing;

pub(super) use routing::{Route, advance};

/// The candidates of the window `host`, every pane's.
pub(super) fn commands(s: &Session, host: Host) -> Vec<Command> {
    let routes = routing::routes(s, host).into_iter();
    routes.map(|(command, _)| command).collect()
}

/// Before the keys of the window `host` are read; the keys and the pointer are the palette's
/// while it is open, and the pads they held are released. A chosen candidate without keys
/// runs here. The new container dialog and the
/// finder keep it closed, and drop a chosen candidate.
pub(super) fn begin(ctx: &egui::Context, s: &mut Session, host: Host) -> Option<Suspended> {
    s.handled = false;
    let allowed = s.new_sound.is_none() && !s.dock.finding();
    if allowed {
        routing::prepare(ctx, s, host);
    } else {
        s.route = None;
    }
    let suspended = command_palette::begin(ctx, commands(s, host), allowed);
    if let Some(id) = command_palette::keyless(ctx) {
        s.handled |= super::view::run(s, id) || super::macros::run(s, id);
    }
    if suspended.is_some() {
        play::suspend(s);
    }
    suspended
}

/// After the window is drawn.
pub(super) fn end(ctx: &egui::Context, s: &mut Session, suspended: Option<Suspended>) {
    command_palette::end(ctx, suspended, s.handled);
    if let Some(error) = command_palette::take_error(ctx) {
        s.fail(error);
    }
}
