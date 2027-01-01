//! Each screen drawn in Japanese and in English, its words taken from the catalogs.
use super::dock::group;
use super::*;
use crate::i18n::{t, text_in, with_language};
use crate::keyboard::{choices, dock::TAB_BAR, window};
use crate::recording::Range;

/// Each key's text is in the drawn texts of its language, and a text that differs between the
/// languages is not in the other language's.
pub(super) fn speaks_both(ja: &[String], en: &[String], keys: &[&str]) {
    for key in keys {
        let (j, e) = (text_in("ja", key), text_in("en", key));
        assert!(ja.iter().any(|t| t == j), "{key}: {j} in {ja:?}");
        assert!(en.iter().any(|t| t == e), "{key}: {e} in {en:?}");
        if j != e {
            assert!(!ja.iter().any(|t| t == e), "{key}: {e} in {ja:?}");
            assert!(!en.iter().any(|t| t == j), "{key}: {j} in {en:?}");
        }
    }
}

/// The panes whose tab name comes from the catalog, and those keys.
const TABBED: [(Pane, &str); 7] = [
    (Pane::Keyboard, "pane_keyboard"),
    (Pane::Settings, "pane_settings"),
    (Pane::Piano, "pane_piano"),
    (Pane::Oscilloscope, "pane_oscilloscope"),
    (Pane::Lissajous, "pane_lissajous"),
    (Pane::Spectrum, "pane_spectrum"),
    (Pane::Chain, "pane_chain"),
];

/// The texts drawn on the tab bars, with every pane of `TABBED` open. Only the bars: the
/// keyboard pane has buttons named like the tabs.
fn tab_texts() -> Vec<String> {
    let (ctx, mut s) = open();
    for (pane, _) in TABBED {
        crate::keyboard::dock::open(&mut s, pane, false);
    }
    run(&ctx, &mut s, vec![], true);
    let output = run(&ctx, &mut s, vec![], true);
    let bars: Vec<_> = (TABBED.iter())
        .map(|&(p, _)| group(&s, p))
        .map(|r| egui::Rect::from_min_size(r.min, egui::vec2(r.width(), TAB_BAR)))
        .collect();
    (texts(&output).into_iter())
        .filter(|(_, at)| bars.iter().any(|b| b.contains(at.center())))
        .map(|(t, _)| t)
        .collect()
}

/// The text of `key` in `language` split at its placeholders: the pieces that a drawn text holds
/// with its values, keys or name around them.
fn pieces(language: &str, key: &str) -> Vec<&'static str> {
    let text = text_in(language, key);
    let mut pieces = vec![];
    for (i, piece) in text.split("{$").enumerate() {
        let piece = if i == 0 {
            piece
        } else {
            piece.split_once('}').unwrap().1
        };
        if !piece.trim().is_empty() {
            pieces.push(piece);
        }
    }
    pieces
}

/// Like `speaks_both`, for texts that tooltips and values join with others: each key's pieces
/// are inside one drawn text of its language, and not of the other's when the languages differ.
pub(super) fn speaks_both_within(ja: &[String], en: &[String], keys: &[&str]) {
    let holds = |drawn: &[String], language, key| {
        let pieces = pieces(language, key);
        drawn.iter().any(|t| pieces.iter().all(|p| t.contains(p)))
    };
    for key in keys {
        assert!(
            holds(ja, "ja", key),
            "{key}: {:?} in {ja:?}",
            text_in("ja", key)
        );
        assert!(
            holds(en, "en", key),
            "{key}: {:?} in {en:?}",
            text_in("en", key)
        );
        if text_in("ja", key) != text_in("en", key) {
            assert!(
                !holds(ja, "en", key),
                "{key}: {:?} in {ja:?}",
                text_in("en", key)
            );
            assert!(
                !holds(en, "ja", key),
                "{key}: {:?} in {en:?}",
                text_in("ja", key)
            );
        }
    }
}

pub(super) fn drawn(ctx: &egui::Context, s: &mut Session) -> Vec<String> {
    texts(&run(ctx, s, vec![], true))
        .into_iter()
        .map(|(t, _)| t)
        .collect()
}

/// Where the last drawn `text` is.
pub(super) fn spot(ctx: &egui::Context, s: &mut Session, text: &str) -> egui::Pos2 {
    let shown = texts(&run(ctx, s, vec![], true));
    let found = shown.iter().rev().find(|(t, _)| t == text);
    found
        .unwrap_or_else(|| panic!("{text:?} in {shown:?}"))
        .1
        .center()
}

/// Every text drawn while the pointer rests on `at`, long enough for its tooltip.
pub(super) fn hovering(ctx: &egui::Context, s: &mut Session, at: egui::Pos2) -> Vec<String> {
    run(ctx, s, pointer(at, None), true);
    (0..60).flat_map(|_| drawn(ctx, s)).collect()
}

/// The Full view's keyboard pane: its controls and their tooltips, each Mode on the Tab key, the
/// ☰ menu, and the new container dialog with the Drum container it makes.
fn full_texts() -> Vec<String> {
    let (ctx, mut s) = open();
    let output = run(&ctx, &mut s, vec![], true);
    let mut all: Vec<String> = texts(&output).into_iter().map(|(t, _)| t).collect();
    // Rec is the lit circle; Stop and the phrase loop switch are the next buttons right of it.
    let rec = (output.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Circle(c) if c.fill == window::REC_IDLE => Some(c.center),
            _ => None,
        })
        .expect("Rec");
    let step = egui::vec2(
        window::BUTTON + ctx.global_style().spacing.item_spacing.x,
        0.0,
    );
    for at in [rec, rec + step, rec + step * 2.0] {
        all.extend(hovering(&ctx, &mut s, at));
    }
    for text in [
        t("keyboard_to_song"),
        "Init Saw",
        &choices::random_label(&s),
    ] {
        let at = spot(&ctx, &mut s, text);
        all.extend(hovering(&ctx, &mut s, at));
    }
    for mode in [
        Mode::Note,
        Mode::Chromatic,
        Mode::Triad,
        Mode::Seventh,
        Mode::TriadInversions,
        Mode::SeventhInversions,
    ] {
        s.settings_mut().mode = mode;
        all.extend(drawn(&ctx, &mut s));
    }
    // A Mode that plays chords: `Rnd` chooses from the chord role.
    let rnd = choices::random_label(&s);
    let at = spot(&ctx, &mut s, &rnd);
    all.extend(hovering(&ctx, &mut s, at));
    super::float::click_text(&ctx, &mut s, "☰", egui::PointerButton::Primary);
    all.extend(drawn(&ctx, &mut s));
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    super::float::click_text(&ctx, &mut s, "Init Saw", egui::PointerButton::Primary);
    let at = spot(&ctx, &mut s, "+");
    all.extend(hovering(&ctx, &mut s, at));
    run(
        &ctx,
        &mut s,
        tap(Key::Escape, Modifiers::NONE).to_vec(),
        true,
    );
    let new = tap(Key::N, Modifiers::CTRL | Modifiers::SHIFT).to_vec();
    run(&ctx, &mut s, new, true);
    all.extend(drawn(&ctx, &mut s));
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowDown, Modifiers::NONE).to_vec(),
        true,
    );
    run(
        &ctx,
        &mut s,
        tap(Key::Enter, Modifiers::NONE).to_vec(),
        true,
    );
    assert!(s.settings().drums, "a Drum container");
    all.extend(drawn(&ctx, &mut s));
    all
}

/// The Simple view's keyboard pane with a patch that has Macro rows, and their tooltips.
fn simple_texts() -> Vec<String> {
    let (ctx, mut s) = open_simple();
    s.set_patch(0, super::macros::surge());
    let mut all = drawn(&ctx, &mut s);
    let rest = format!("{} ms", s.rest);
    for text in [t("keyboard_repeat"), &rest, t("macro_auto_sweep")] {
        let at = spot(&ctx, &mut s, text);
        all.extend(hovering(&ctx, &mut s, at));
    }
    // Macro 1's row, whose value moves as it sweeps.
    let row = ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("macro-row", 1))));
    all.extend(hovering(&ctx, &mut s, row.expect("Macro 1's row").center()));
    let plus = spot(&ctx, &mut s, "+");
    all.extend(hovering(&ctx, &mut s, plus));
    let mut patch = super::macros::surge();
    patch.effects.push(crate::workspace::tests::instrument());
    s.set_patch(0, patch);
    // The effect takes the place of `+`, with its buttons over it.
    all.extend(hovering(&ctx, &mut s, plus));
    let remove = spot(&ctx, &mut s, "−");
    all.extend(hovering(&ctx, &mut s, remove));
    all
}

/// The keys of the keyboard pane drawn by `full_texts` and `simple_texts`. Not
/// `keyboard_kit_range`, which only a Drum Kit's pad shows.
const KEYBOARD: [&str; 41] = [
    "pane_settings",
    "pane_piano",
    "pane_history",
    "keyboard_full_view",
    "keyboard_rec",
    "keyboard_stop",
    "keyboard_phrase_loop",
    "keyboard_repeat",
    "keyboard_repeat_tip",
    "keyboard_repeat_rest",
    "keyboard_to_song",
    "keyboard_to_song_tip",
    "keyboard_to_song_note",
    "keyboard_led_drums",
    "keyboard_browse",
    "keyboard_effect_add",
    "keyboard_effect_remove",
    "keyboard_effect_bypass",
    "keyboard_container",
    "keyboard_new_container",
    "keyboard_random",
    "keyboard_random_tip",
    "keyboard_random_all_note",
    "keyboard_random_chord_note",
    "keyboard_mod",
    "keyboard_vel",
    "mode_note",
    "mode_chromatic",
    "mode_triad",
    "mode_seventh",
    "mode_triad_inversions",
    "mode_seventh_inversions",
    "macro_number",
    "macro_auto_sweep",
    "macro_sweep",
    "macro_auto_note",
    "new_container_init_saw",
    "new_container_drum",
    "new_container_drum_kit",
    "new_container_create",
    "new_container_cancel",
];

#[test]
fn keyboard_speaks_both_languages() {
    let texts = || [full_texts(), simple_texts()].concat();
    let (ja, en) = (texts(), with_language("en", texts));
    speaks_both_within(&ja, &en, &KEYBOARD);
    // The ☰ menu's rows are whole texts, as are the dialog's buttons.
    speaks_both(&ja, &en, &["pane_settings", "keyboard_full_view"]);
    for (drawn, language) in [(&ja, "ja"), (&en, "en")] {
        for (keys, key) in [
            ("Enter", "new_container_create"),
            ("Esc", "new_container_cancel"),
        ] {
            let text = format!("{keys}: {}", text_in(language, key));
            assert!(drawn.contains(&text), "{text} in {drawn:?}");
        }
    }
}

/// The settings pane's rows in every state that shows another row or value: each range, each
/// Mode, and a drum container; and the tooltips on the keyboard pane that name a setting.
fn settings_texts() -> (Vec<String>, Vec<String>) {
    let (ctx, mut s) = open();
    crate::keyboard::dock::open(&mut s, Pane::Settings, false);
    // The new pane takes its place over two frames.
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, vec![], true);
    let mut rows = vec![];
    let mut draw = |ctx: &egui::Context, s: &mut Session| {
        run(ctx, s, vec![], true);
        let pane = group(s, Pane::Settings);
        let output = run(ctx, s, vec![], true);
        rows.extend(
            (texts(&output).into_iter())
                .filter(|(_, at)| pane.contains(at.center()))
                .map(|(t, _)| t),
        );
    };
    for range in [Range::Free, Range::Loop { measures: 4 }] {
        s.settings_mut().range = range;
        draw(&ctx, &mut s);
    }
    for mode in [
        Mode::Note,
        Mode::Chromatic,
        Mode::Triad,
        Mode::Seventh,
        Mode::TriadInversions,
        Mode::SeventhInversions,
    ] {
        s.settings_mut().mode = mode;
        draw(&ctx, &mut s);
    }
    s.settings_mut().mode = Mode::Note;
    s.settings_mut().drums = true;
    draw(&ctx, &mut s);
    s.settings_mut().drums = false;
    s.settings_mut().mode = Mode::Note;
    let mut tips = vec![];
    for prefix in ["mod", "vel"] {
        let shown = texts(&run(&ctx, &mut s, vec![], true));
        let (_, at) = (shown.iter())
            .find(|(t, _)| t.starts_with(prefix))
            .unwrap_or_else(|| panic!("{prefix} in {shown:?}"));
        tips.extend(hovering(&ctx, &mut s, at.center()));
    }
    (rows, tips)
}

/// The keys of the settings rows and values drawn by `settings_texts`.
const SETTINGS: [&str; 25] = [
    "settings_range",
    "settings_measures",
    "settings_mode",
    "settings_tonic",
    "settings_scale",
    "settings_note_base",
    "settings_chord_base",
    "settings_avoid_tritones",
    "settings_quantize",
    "settings_oscilloscope",
    "settings_lissajous",
    "settings_spectrum",
    "settings_reset_places",
    "settings_free",
    "settings_loop",
    "settings_major_pentatonic",
    "settings_minor_pentatonic",
    "settings_off",
    "settings_on",
    "settings_mode_note",
    "settings_mode_chromatic",
    "settings_mode_triad",
    "settings_mode_seventh",
    "settings_mode_triad_inversions",
    "settings_mode_seventh_inversions",
];

#[test]
fn settings_speaks_both_languages() {
    let ((ja, ja_tips), (en, en_tips)) = (settings_texts(), with_language("en", settings_texts));
    speaks_both(&ja, &en, &SETTINGS);
    speaks_both_within(
        &ja_tips,
        &en_tips,
        &["settings_velocity", "settings_modulation"],
    );
}

#[test]
fn pane_tabs_speak_both_languages() {
    let ja = tab_texts();
    let en = with_language("en", tab_texts);
    speaks_both(&ja, &en, &TABBED.map(|(_, key)| key));
    assert!(ja.iter().any(|t| t == "設定"), "{ja:?}");
    assert!(!en.iter().any(|t| t == "設定"), "{en:?}");
}
