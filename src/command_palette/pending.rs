//! The chosen command between Enter and its keys, for a caller that first moves the keys to
//! the pane the command runs in, as cat-plugin-player's `prepare` does between screens.
use super::{Command, claim_owner, frame_token, history, save, state};
use eframe::egui;

/// A command chosen in a viewport's palette whose keys have not run yet.
pub struct Pending {
    label: &'static str,
    screen: &'static str,
    query: String,
    target: Option<String>,
}

impl Pending {
    /// `command` is the chosen one and can still run on what it was chosen for.
    pub fn runs(&self, command: &Command) -> bool {
        command.label == self.label
            && command.screen == self.screen
            && command.enabled
            && command.target == self.target
    }

    /// Acts on `to` instead, when it was chosen to act on `from`.
    pub fn retarget(&mut self, from: Option<String>, to: Option<String>) {
        if self.target == from {
            self.target = to;
        }
    }
}

/// Takes the command chosen in this viewport, unless this frame already looked at it.
pub fn take(ctx: &egui::Context) -> Option<Pending> {
    let mut state = state(ctx);
    if state.handled == Some(frame_token(ctx)) {
        return None;
    }
    let label = state.pending.take()?;
    let pending = Pending {
        label,
        screen: state.pending_screen,
        query: state.pending_query.clone(),
        target: state.pending_target.take(),
    };
    save(ctx, state);
    Some(pending)
}

/// Hands `pending` to this viewport's palette, whose `begin` runs its keys or opens again.
pub fn dispatch(ctx: &egui::Context, pending: Pending) {
    let mut state = state(ctx);
    state.pending = Some(pending.label);
    state.pending_screen = pending.screen;
    state.pending_query = pending.query;
    state.pending_target = pending.target;
    save(ctx, state);
}

/// Opens this viewport's palette again on `pending`'s query, without running it.
pub fn reopen(ctx: &egui::Context, pending: Pending) {
    let mut state = state(ctx);
    state.open = true;
    state.selected = 0;
    state.query = pending.query;
    state.history = history::load(ctx);
    save(ctx, state);
    claim_owner(ctx, ctx.viewport_id());
    ctx.request_repaint();
}
