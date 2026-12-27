//! The dialog that installs Surge XT, shared with cat-plugin-player, in the app's language.
use crate::{host as ffi, i18n};
use eframe::egui;

#[path = "../../cat-plugin-player/shared/first_instrument_install.rs"]
mod shared;
pub use shared::FirstInstrument;
pub(crate) use shared::japanese_font;

/// Draws the dialog while it is open; the result of the installation once it has ended, also
/// after the dialog was closed.
pub fn show(installer: &mut FirstInstrument, ctx: &egui::Context) -> Option<Result<(), String>> {
    installer.set_japanese(i18n::language() == "ja");
    // The caller opens the instrument and ends the last step with `finish_loading`.
    installer.show(ctx, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(shape: &egui::Shape, found: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => found.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, found)),
            _ => {}
        }
    }

    fn offered() -> Vec<String> {
        let ctx = egui::Context::default();
        let mut installer = FirstInstrument::default();
        installer.offer();
        let mut found = vec![];
        // A modal is measured on its first frame and painted on the second.
        for _ in 0..2 {
            let output = crate::egui_frame::headless(ctx.run_ui(Default::default(), |ui| {
                assert!(show(&mut installer, ui.ctx()).is_none());
            }));
            found.clear();
            for clipped in &output.shapes {
                texts(&clipped.shape, &mut found);
            }
        }
        found
    }

    #[test]
    fn the_dialog_is_in_the_apps_language_only() {
        let english = i18n::with_language("en", offered);
        assert!(english.iter().any(|t| t == "Later"), "{english:?}");
        assert!(english.iter().all(|t| t.is_ascii()), "{english:?}");
        let japanese = i18n::with_language("ja", offered);
        assert!(japanese.iter().any(|t| t == "あとで"), "{japanese:?}");
        assert!(!japanese.iter().any(|t| english.contains(t)));
    }
}
