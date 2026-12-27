//! Offers to install Surge XT when a container needs it, and plays it without a restart.
use super::{Keyboard, Lane};
use audio_plugin_keyboard::{
    catalog::{Catalog, drums::SURGE_ID},
    chain::default_instrument,
    chain_settings::Settings,
    engine::spares::plays,
    first_instrument::{self, FirstInstrument},
};
use eframe::egui;

#[derive(Default)]
pub(super) struct Install {
    installer: FirstInstrument,
    /// The containers waiting for Surge XT are being opened.
    opening: bool,
    /// The catalog was read before Surge XT was there, and is read again once no state is
    /// being prepared.
    pub(super) reread: bool,
}

/// Surge XT is missing and one of `patches` plays it.
fn needed<'a>(installed: bool, mut patches: impl Iterator<Item = &'a Settings>) -> bool {
    !installed && patches.any(|patch| plays(patch, SURGE_ID))
}

impl Keyboard {
    /// Opens the dialog when a container cannot play without Surge XT.
    pub(super) fn offer_surge(&mut self) {
        let patches = (0..self.session.containers()).map(|c| self.session.patch(c));
        if needed(default_instrument().is_ok(), patches) {
            self.install.installer.offer();
        }
    }

    /// Draws the dialog and follows the installation. `true` while the dialog has the window:
    /// the keyboard is not drawn then, so that no key reaches it.
    pub(super) fn install_dialog(&mut self, ctx: &egui::Context) -> bool {
        if self.install.opening && !self.lanes.contains(&Lane::Waiting) {
            self.install.opening = false;
            self.install.installer.finish_loading();
        }
        let open = self.install.installer.dialog_open();
        // The dialog shows why an installation failed.
        if let Some(Ok(())) = first_instrument::show(&mut self.install.installer, ctx) {
            self.surge_installed();
        }
        let opened = !open && self.install.installer.dialog_open();
        if opened {
            // The keyboard will not see the held keys go up.
            self.session.release_pads();
        }
        open || opened
    }

    /// Lets the containers that failed without Surge XT open again.
    fn surge_installed(&mut self) {
        for (container, lane) in self.lanes.iter_mut().enumerate() {
            if *lane == Lane::Failed && plays(self.session.patch(container), SURGE_ID) {
                *lane = Lane::Waiting;
            }
        }
        // Without a stream nothing plays yet, and the error says why.
        if self.engine.is_some() {
            self.session.clear_error();
        }
        self.install.opening = true;
        self.install.reread = true;
    }

    /// Drops the catalog read before the installation, for `Catalog::start` to read it again.
    /// Reading it prepares states, and two prepared at once crash the process.
    pub(super) fn reread_catalog(&mut self) {
        if !self.install.reread || self.random.preparing() || self.catalog.get().is_none() {
            return;
        }
        self.install.reread = false;
        self.catalog = Catalog::default();
        self.random.retry_spares();
        self.rows.clear();
        self.rows_failed = false;
    }
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "install_native_tests.rs"]
mod install_native_tests;
