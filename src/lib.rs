#[path = "../../cat-plugin-player/shared/auto_gain.rs"]
mod auto_gain;
pub mod catalog;
pub mod command_palette;
pub mod default_kit;
pub mod engine;
pub mod first_instrument;
pub mod history;
pub mod i18n;
#[path = "../../cat-plugin-player/shared/instrument_macros.rs"]
pub mod instrument_macros;
pub mod keyboard;
#[path = "../../cat-plugin-player/shared/native_library.rs"]
pub mod native_library;
pub mod pads;
pub mod recording;
pub mod resident;
pub mod startup;
pub mod storage_paths;
#[path = "../../cat-plugin-player/shared/surge_data_home.rs"]
pub mod surge_data_home;
#[path = "../../cat-plugin-player/shared/surge_macros.rs"]
pub mod surge_macros;
pub mod workspace;

#[path = "../../cat-plugin-player/shared/chain.rs"]
pub mod chain;
#[path = "../../cat-plugin-player/shared/chain_settings.rs"]
pub mod chain_settings;
#[path = "../../cat-plugin-player/shared/drum_kit.rs"]
pub mod drum_kit;
#[path = "../../cat-plugin-player/shared/ffi.rs"]
pub mod host;
#[path = "../../cat-plugin-player/shared/master_effects.rs"]
pub mod master_effects;
#[path = "../../cat-plugin-player/shared/patch_identity.rs"]
pub mod patch_identity;
#[path = "../../cat-plugin-player/shared/patch_reference.rs"]
pub mod patch_reference;
#[path = "../../cat-plugin-player/shared/resident_ipc.rs"]
pub mod resident_ipc;
#[path = "../../cat-plugin-player/shared/smf.rs"]
pub mod smf;

#[path = "../../cat-plugin-player/shared/correlation.rs"]
pub mod correlation;
#[path = "../../cat-plugin-player/shared/correlation_ui.rs"]
mod correlation_ui;
#[path = "../../cat-plugin-player/shared/lissajous.rs"]
pub mod lissajous;
#[path = "../../cat-plugin-player/shared/lissajous_ui.rs"]
mod lissajous_ui;
#[path = "../../cat-plugin-player/src/scope.rs"]
pub mod scope;
#[path = "../../cat-plugin-player/src/scope_boundary.rs"]
pub mod scope_boundary;
#[path = "../../cat-plugin-player/src/scope_capture.rs"]
pub mod scope_capture;
#[path = "../../cat-plugin-player/src/scope_drift.rs"]
pub mod scope_drift;
#[path = "../../cat-plugin-player/src/scope_stream.rs"]
pub mod scope_stream;
#[path = "../../cat-plugin-player/src/scope_trigger.rs"]
pub mod scope_trigger;
#[cfg(test)]
mod seq;
#[path = "../../cat-plugin-player/shared/spectrum.rs"]
pub mod spectrum;
#[path = "../../cat-plugin-player/shared/spectrum_ui.rs"]
mod spectrum_ui;

#[cfg(test)]
mod effects_native_tests;
#[cfg(test)]
#[path = "../../cat-plugin-player/shared/egui_frame.rs"]
mod egui_frame;
#[cfg(test)]
mod font_tests;
#[cfg(test)]
mod native_test;
#[cfg(test)]
mod sound_test;

/// Adds the Japanese font from the next frame, once per context.
pub fn add_japanese_font(ctx: &eframe::egui::Context) {
    first_instrument::japanese_font::add(ctx);
}
