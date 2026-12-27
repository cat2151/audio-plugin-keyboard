//! The text the windows draw has glyphs once the app has added the Japanese font.
use crate::{egui_frame::headless, first_instrument::japanese_font};
use eframe::egui;

#[test]
fn menu_symbol_and_japanese_labels_have_glyphs() {
    let windows = std::env::var_os("WINDIR").unwrap_or_else(|| "C:/Windows".into());
    let fonts = std::path::Path::new(&windows).join("Fonts");
    if !["meiryo.ttc", "msgothic.ttc"]
        .iter()
        .any(|f| fonts.join(f).is_file())
    {
        return;
    }
    let ctx = egui::Context::default();
    let _ = headless(ctx.run_ui(egui::RawInput::default(), |ui| {
        let font = egui::FontId::proportional(14.0);
        for c in ['☰', '設'] {
            assert!(!ui.ctx().fonts_mut(|f| f.has_glyph(&font, c)));
        }
        japanese_font::add(ui.ctx());
    }));
    let _ = headless(ctx.run_ui(egui::RawInput::default(), |ui| {
        for font in [
            egui::FontId::proportional(14.0),
            egui::FontId::monospace(14.0),
        ] {
            for c in "☰設定録音範囲配置をリセット履歴ヘルプ移動折りたたみ検索·←→↑↓".chars()
            {
                let has = ui.ctx().fonts_mut(|f| f.has_glyph(&font, c));
                assert!(has, "{c} ({:?}) is drawn as tofu", font.family);
            }
        }
    }));
}
