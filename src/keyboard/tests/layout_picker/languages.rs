//! The list of layouts drawn in Japanese and in English: its title, rows, pin, name editor and
//! errors.
use super::super::languages::{drawn, hovering, speaks_both, speaks_both_within};
use super::list::pin_at;
use super::*;
use crate::i18n::with_language;
use crate::keyboard::dock::picker::preset;

/// The second preset has no name.
const UNNAMED: &str = "[[preset]]\nname = \"a\"\nroot = { view = \"keyboard\" }\n\n[[preset]]\nroot = { view = \"keyboard\" }\n";

/// The words of the list of kept layouts and of the presets, the pin's tooltips, and the
/// titles and errors of the lists.
fn picker_texts(language: &str) -> (Vec<String>, Vec<String>) {
    let dir = directory(&format!("layout-picker-languages-{language}"));
    let (ctx, mut s) = with_piano(&dir);
    // The layout with the piano is kept by the reset.
    dock::reset(&mut s);
    poll(&ctx, &mut s);
    dock::picker::open(&mut s, None).unwrap();
    run(&ctx, &mut s, vec![], true);
    let mut all = vec![s.picker.title().to_owned()];
    all.extend(drawn(&ctx, &mut s));
    let at = pin_at(&ctx, &mut s, 0);
    let mut tips = hovering(&ctx, &mut s, at);
    run(&ctx, &mut s, pointer(at, Some(true)), true);
    run(&ctx, &mut s, pointer(at, Some(false)), true);
    assert_eq!(s.picker.listed(), [(None, true)], "{:?}", s.picker.error());
    // Off the pin and back: a clicked button shows no tooltip until the pointer leaves it.
    run(&ctx, &mut s, pointer(egui::Pos2::ZERO, None), true);
    let at = pin_at(&ctx, &mut s, 0);
    tips.extend(hovering(&ctx, &mut s, at));
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::F2);
    assert!(s.picker.editing());
    all.extend(drawn(&ctx, &mut s));
    key(&ctx, &mut s, Key::Escape);
    // Edited outside the app while the list is open.
    let edited = format!("# external edit\n{}", text(&dir));
    std::fs::write(dir.join("layout-auto.toml"), edited).unwrap();
    key(&ctx, &mut s, Key::Enter);
    all.extend(s.picker.error().map(str::to_owned));
    key(&ctx, &mut s, Key::Escape);
    assert!(!s.picker.active());

    let presets = preset::parse(UNNAMED).unwrap();
    dock::picker::open(&mut s, Some(presets)).unwrap();
    run(&ctx, &mut s, vec![], true);
    all.push(s.picker.title().to_owned());
    all.extend(drawn(&ctx, &mut s));
    key(&ctx, &mut s, Key::ArrowDown);
    key(&ctx, &mut s, Key::ArrowDown);
    all.extend(s.picker.error().map(str::to_owned));
    key(&ctx, &mut s, Key::Escape);

    let mut without_file = Session::new(|_| false);
    all.extend(dock::picker::open(&mut without_file, None).err());
    (all, tips)
}

#[test]
fn layout_picker_speaks_both_languages() {
    let ((ja, ja_tips), (en, en_tips)) = (
        picker_texts("ja"),
        with_language("en", || picker_texts("en")),
    );
    speaks_both(
        &ja,
        &en,
        &[
            "help_layout_history",
            "picker_preset_title",
            "picker_original",
            "picker_initial",
            "help_rename",
            "picker_name_hint",
            "picker_save",
            "picker_cancel",
            "layout_changed",
            "picker_no_file",
        ],
    );
    speaks_both(&ja_tips, &en_tips, &["help_pin", "picker_unpin"]);
    speaks_both_within(&ja, &en, &["picker_no_name"]);
}
