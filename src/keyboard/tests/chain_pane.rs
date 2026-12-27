//! The pane of the instrument and its effects above the keyboard: folded, closed, opened again,
//! and where the keys go meanwhile.
use super::dock::{click, crosses, group};
use super::effect_row::{CHORUS, DELAY, playing, shown};
use super::float::click_text;
use super::languages::drawn;
use super::layout_file::{directory, kept, poll};
use super::palette::{choose, lists, search};
use super::*;
use crate::{
    command_palette,
    i18n::{t, text_in, with_language},
    keyboard::{
        dock::{self, TAB_BAR},
        effects::EffectEdit::Bypass,
        palette,
        setup::Item,
        view::View,
    },
};

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::CTRL;

fn hit(ctx: &egui::Context, s: &mut Session, k: Key, modifiers: Modifiers) {
    run(ctx, s, tap(k, modifiers).to_vec(), true);
}

/// Clicks the chevron of the pane, or its strip once folded.
fn toggle_fold(ctx: &egui::Context, s: &mut Session) {
    let at = group(s, Pane::Chain).min + egui::Vec2::splat(TAB_BAR / 2.0);
    click(ctx, s, at);
    run(ctx, s, vec![], true);
}

/// The default layout playing two effects, the pane folded.
fn folded() -> (egui::Context, Session) {
    let (ctx, mut s) = playing(&[CHORUS, DELAY]);
    toggle_fold(&ctx, &mut s);
    assert!(s.dock.is_folded(Pane::Chain));
    (ctx, s)
}

/// Clicks the close button of the pane, and draws the window at the size that asks for.
fn close(ctx: &egui::Context, s: &mut Session) {
    let tab = group(s, Pane::Chain);
    let crosses = crosses(&run(ctx, s, vec![], true));
    let at = crosses.iter().find(|c| tab.contains(**c));
    click(ctx, s, *at.expect("the close button"));
    run(ctx, s, vec![], true);
    assert!(!s.dock.has(Pane::Chain));
}

/// The images drawn.
fn images(ctx: &egui::Context, s: &mut Session) -> usize {
    shown(ctx, s).len()
}

/// Whether a tap of `k` starts and stops one pad.
fn sounds(ctx: &egui::Context, s: &mut Session, k: Key) -> bool {
    words(s);
    hit(ctx, s, k, NONE);
    words(s).len() == 2
}

fn editing(s: &Session) -> bool {
    s.effect_keys.held()
}

#[test]
fn a_new_session_has_the_images_above_the_pads() {
    for (view, side) in [(View::Simple, 46.0), (View::Full, 49.0)] {
        let (ctx, mut s) = playing(&[CHORUS, DELAY]);
        s.view = view;
        run(&ctx, &mut s, vec![], true);
        assert_eq!(s.dock.panes(), DEFAULT);
        assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
        let drawn = shown(&ctx, &mut s);
        assert_eq!(drawn.len(), 3, "{view:?}");
        let (chain, keyboard) = (group(&s, Pane::Chain), group(&s, Pane::Keyboard));
        for (_, image, _) in drawn {
            assert!(chain.contains_rect(image), "{image:?} in {chain:?}");
        }
        assert_eq!(chain.height(), Pane::Chain.room().y);
        assert_eq!(keyboard.height(), Pane::Keyboard.room().y);
        assert!(chain.bottom() <= keyboard.top());
        assert!(keyboard.contains_rect(s.pad_rect(Z).unwrap()));
        assert_eq!(s.pad_rect(Z).unwrap().size(), egui::Vec2::splat(side));
    }
}

#[test]
fn the_row_fills_its_pane_without_being_cut() {
    let (ctx, mut s) = playing(&[CHORUS]);
    let output = run(&ctx, &mut s, vec![], true);
    let chain = group(&s, Pane::Chain);
    let image = shown(&ctx, &mut s)[1].1;
    assert_eq!(image.top(), chain.top() + TAB_BAR + 8.0);
    // The name under the image, then the margin.
    assert_eq!(image.bottom() + 16.0 + 8.0, chain.bottom());
    let named = |c: &&egui::epaint::ClippedShape| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "P0");
    let name = output.shapes.iter().find(named).expect("the effect's name");
    assert!(
        name.clip_rect
            .contains_rect(name.shape.visual_bounding_rect())
    );
}

#[test]
fn the_chevron_leaves_a_strip_and_the_pads_and_the_strip_brings_the_images_back() {
    let (ctx, mut s) = playing(&[CHORUS, DELAY]);
    let (before, window) = (s.pad_rect(Z).unwrap().width(), window_size(&ctx));
    toggle_fold(&ctx, &mut s);
    assert_eq!(images(&ctx, &mut s), 0);
    let strip = group(&s, Pane::Chain);
    assert!((strip.height() - TAB_BAR).abs() < 1.0, "{strip:?}");
    let names = texts(&run(&ctx, &mut s, vec![], true));
    let name = names.iter().find(|(text, _)| text == t("pane_chain"));
    assert!(strip.contains_rect(name.expect("the pane's name").1));
    assert!(s.pad_rect(Z).unwrap().width() >= before);
    assert_eq!(window_size(&ctx), window);
    toggle_fold(&ctx, &mut s);
    assert_eq!(images(&ctx, &mut s), 3);
    assert_eq!(s.pad_rect(Z).unwrap().width(), before);
}

#[test]
fn the_pads_sound_while_the_pane_is_folded_and_after_an_image_is_clicked() {
    let (ctx, mut s) = folded();
    assert!(sounds(&ctx, &mut s, Key::Z));

    let (ctx, mut s) = playing(&[CHORUS]);
    let image = shown(&ctx, &mut s)[0].1.center();
    click(&ctx, &mut s, image);
    assert!(s.take_browse().is_some());
    assert_eq!(s.dock.focused(), Some(Pane::Chain));
    assert!(sounds(&ctx, &mut s, Key::Z));
}

#[test]
fn ctrl_x_unfolds_or_opens_the_pane_and_esc_leaves_it_open() {
    let closed = || {
        let (ctx, mut s) = playing(&[CHORUS, DELAY]);
        close(&ctx, &mut s);
        (ctx, s)
    };
    for (ctx, mut s) in [folded(), closed()] {
        hit(&ctx, &mut s, Key::X, CTRL);
        run(&ctx, &mut s, vec![], true);
        assert_eq!(images(&ctx, &mut s), 3);
        assert!(!sounds(&ctx, &mut s, Key::B));
        assert_eq!(s.take_effect_edit(), Some((0, Bypass(1))));
        hit(&ctx, &mut s, Key::Escape, NONE);
        assert!(sounds(&ctx, &mut s, Key::Z));
        assert_eq!(images(&ctx, &mut s), 3);
    }
}

#[test]
fn folding_or_closing_the_pane_or_clicking_a_pad_gives_the_keys_back() {
    let by_key = |ctx: &egui::Context, s: &mut Session| hit(ctx, s, Key::F6, CTRL);
    let pad = |ctx: &egui::Context, s: &mut Session| {
        words(s);
        let at = s.pad_rect(Z).unwrap().center();
        click(ctx, s, at);
        assert_eq!(words(s).len(), 2, "the pad clicked sounds");
    };
    type End<'a> = &'a dyn Fn(&egui::Context, &mut Session);
    let ways: [End; 4] = [&toggle_fold, &by_key, &close, &pad];
    for (i, end) in ways.into_iter().enumerate() {
        let (ctx, mut s) = playing(&[CHORUS]);
        hit(&ctx, &mut s, Key::X, CTRL);
        assert!(editing(&s));
        end(&ctx, &mut s);
        assert!(sounds(&ctx, &mut s, Key::B), "way {i}");
        assert!(!editing(&s), "way {i}");
        assert_eq!(s.take_effect_edit(), None, "way {i}");
    }
}

#[test]
fn closed_it_leaves_the_window_of_the_keyboard_alone_and_opens_above_again() {
    for piano in [false, true] {
        let (ctx, mut s) = open_simple();
        if piano {
            hit(&ctx, &mut s, Key::Period, CTRL);
            run(&ctx, &mut s, vec![], true);
        }
        let (panes, window) = (s.dock.panes(), window_size(&ctx));
        let keyboard = group(&s, Pane::Keyboard).size();
        close(&ctx, &mut s);
        let shrunk = window_size(&ctx);
        assert_eq!(shrunk.y, window.y - Pane::Chain.room().y - 1.0);
        if !piano {
            assert_eq!(shrunk, Pane::Keyboard.room());
        }
        dock::open(&mut s, Pane::Chain, false);
        run(&ctx, &mut s, vec![], true);
        run(&ctx, &mut s, vec![], true);
        assert_eq!(s.dock.panes(), panes);
        assert!(group(&s, Pane::Chain).bottom() <= group(&s, Pane::Keyboard).top());
        assert_eq!(window_size(&ctx), window);
        let again = group(&s, Pane::Keyboard).size();
        assert!((again - keyboard).length() < 1.0, "{keyboard:?} {again:?}");
    }
}

/// Drawn above the keyboard, which keeps the keys.
fn is_above(ctx: &egui::Context, s: &mut Session) {
    run(ctx, s, vec![], true);
    run(ctx, s, vec![], true);
    assert_eq!(s.dock.panes(), DEFAULT);
    assert!(group(s, Pane::Chain).bottom() <= group(s, Pane::Keyboard).top());
    assert_eq!(s.dock.focused(), Some(Pane::Keyboard));
    assert_eq!(images(ctx, s), 3);
}

#[test]
fn the_menu_closes_it_and_opens_it_above_the_keyboard_in_both_languages() {
    for language in ["ja", "en"] {
        with_language(language, || {
            let (ctx, mut s) = playing(&[CHORUS, DELAY]);
            let name = text_in(language, "pane_chain");
            let primary = egui::PointerButton::Primary;
            click_text(&ctx, &mut s, "☰", primary);
            click_text(&ctx, &mut s, name, primary);
            assert_eq!(s.dock.panes(), [Pane::Keyboard]);
            run(&ctx, &mut s, vec![], true);
            assert!(!drawn(&ctx, &mut s).iter().any(|t| t == name));
            click_text(&ctx, &mut s, "☰", primary);
            click_text(&ctx, &mut s, name, primary);
            is_above(&ctx, &mut s);
        });
    }
}

#[test]
fn the_palette_opens_it_above_the_keyboard_and_closes_it_from_itself() {
    const OPEN: &str = "Open instrument & effects";
    const CLOSE: &str = "Close instrument & effects";
    for (language, row) in [
        (
            "ja",
            "Open instrument & effects / Instrument & effects を開く",
        ),
        ("en", OPEN),
    ] {
        with_language(language, || {
            let (ctx, mut s) = playing(&[CHORUS, DELAY]);
            close(&ctx, &mut s);
            search(&ctx, &mut s, "open instrument");
            let shown = drawn(&ctx, &mut s);
            assert!(shown.contains(&format!("Keyboard: {row}")), "{shown:?}");
            hit(&ctx, &mut s, Key::Enter, NONE);
            is_above(&ctx, &mut s);
        });
    }
    let (ctx, mut s) = playing(&[CHORUS, DELAY]);
    assert!(!lists(&ctx, &s, OPEN) && !lists(&ctx, &s, CLOSE));
    dock::open(&mut s, Pane::Chain, true);
    run(&ctx, &mut s, vec![], true);
    search(&ctx, &mut s, "effect");
    let rows = command_palette::rows(&ctx, &palette::commands(&s, dock::Host::Main));
    let at = |name: &str| rows.iter().position(|row| row.contains(name)).unwrap();
    assert!(at("Move effect earlier") < at(CLOSE), "{rows:?}");
    hit(&ctx, &mut s, Key::Escape, NONE);
    choose(&ctx, &mut s, "close instrument");
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.panes(), [Pane::Keyboard]);
    assert!(sounds(&ctx, &mut s, Key::Z));
}

#[test]
fn it_opens_above_the_keyboard_alone_beside_the_settings() {
    let (ctx, mut s) = open_simple();
    close(&ctx, &mut s);
    hit(&ctx, &mut s, Key::Comma, CTRL);
    run(&ctx, &mut s, vec![], true);
    dock::open(&mut s, Pane::Chain, false);
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, vec![], true);
    let [chain, keyboard, settings] =
        [Pane::Chain, Pane::Keyboard, Pane::Settings].map(|p| group(&s, p));
    assert!(chain.bottom() <= keyboard.top() && chain.x_range() == keyboard.x_range());
    assert!(settings.left() >= chain.right());
}

#[test]
fn a_folded_pane_is_folded_after_a_restart() {
    let dir = directory("chain-pane-folded");
    let (ctx, mut s) = kept(&dir);
    toggle_fold(&ctx, &mut s);
    poll(&ctx, &mut s);
    let (_, r) = kept(&dir);
    assert_eq!(r.dock.panes(), DEFAULT);
    assert!(r.dock.is_folded(Pane::Chain) && !r.dock.is_folded(Pane::Keyboard));
    assert_eq!(r.dock.text(), s.dock.text());
}

#[test]
fn ctrl_x_on_a_drum_container_opens_nothing() {
    let (ctx, mut s) = open();
    s.sounds[0].drums = true;
    toggle_fold(&ctx, &mut s);
    hit(&ctx, &mut s, Key::X, CTRL);
    assert_eq!(s.error.as_deref(), Some(t(DRUM_PATCHES)));
    assert!(s.dock.is_folded(Pane::Chain) && !editing(&s));
    toggle_fold(&ctx, &mut s);
    close(&ctx, &mut s);
    s.error = None;
    hit(&ctx, &mut s, Key::X, CTRL);
    assert_eq!(s.error.as_deref(), Some(t(DRUM_PATCHES)));
    assert!(!s.dock.has(Pane::Chain) && !editing(&s));
}

#[test]
fn the_setting_chosen_by_the_arrows_is_in_view_beside_the_keyboard() {
    let (ctx, mut s) = open();
    dock::open(&mut s, Pane::Settings, true);
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, vec![], true);
    while s.item != Item::ResetPlaces {
        hit(&ctx, &mut s, Key::ArrowDown, NONE);
    }
    for _ in 0..60 {
        run(&ctx, &mut s, vec![], true);
    }
    let output = run(&ctx, &mut s, vec![], true);
    let last = output.shapes.iter().find(|c| match &c.shape {
        egui::Shape::Text(text) => text.galley.text() == t("settings_reset_places"),
        _ => false,
    });
    let last = last.expect("the last row");
    let at = last.shape.visual_bounding_rect();
    assert!(
        last.clip_rect.contains_rect(at),
        "{at:?} in {:?}",
        last.clip_rect
    );
}
