//! Factory presets of Surge XT Effects as effect slots, for the native tests of the library
//! and of the app; each declares this file with the two types in scope.
use super::{PluginKey, PluginState};
use cmrt_core::{AudioEffectCatalog, audio_effect::PresetLocation, effect::EffectRenderer};

/// The preset whose file is `file`, its state read at `rate`.
pub fn preset(catalog: &AudioEffectCatalog, file: &str, rate: u32) -> PluginState {
    let preset = catalog
        .presets()
        .iter()
        .find(|p| p.json_key == "Surge XT Effects preset" && p.path.ends_with(file))
        .unwrap_or_else(|| panic!("{file} is not installed"));
    let plugin = catalog.plugin(&preset.plugin).unwrap();
    let location = PresetLocation {
        path: preset.path.clone(),
        value: preset.value.clone(),
        display: preset.display.clone(),
    };
    let entry = cmrt_core::load_entry(&plugin.plugin_path).unwrap();
    let mut renderer =
        EffectRenderer::new(&entry, &plugin.plugin_id, f64::from(rate), 1024).unwrap();
    renderer.load_preset(&location).unwrap();
    PluginState {
        reference: None,
        plugin: PluginKey {
            format: "CLAP".into(),
            id: plugin.plugin_id.clone(),
            name: plugin.name.clone(),
            vendor: "Surge Synth Team".into(),
            bundle_path: plugin.plugin_path.clone(),
        },
        state: renderer.save_state().unwrap(),
        preset_name: Some(preset.name.clone()),
        bypass: false,
    }
}
