//! The keys of the row of effects after Ctrl+X, and what gives them back to the pads.
use super::effect_row::{CHORUS, DELAY, chain, playing, plugin};
use super::palette::{choose, lists, search};
use super::*;
use crate::{
    command_palette, i18n::t, keyboard::effects::EffectEdit::*, keyboard::view::View,
    resident_ipc::Open,
};

const CTRL: Modifiers = Modifiers::CTRL;
const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;

fn hit(ctx: &egui::Context, s: &mut Session, k: Key, modifiers: Modifiers) {
    run(ctx, s, tap(k, modifiers).to_vec(), true);
}

/// The Full view playing three effects, the keys on the last one.
fn editing() -> (egui::Context, Session) {
    let (ctx, mut s) = playing(&[CHORUS, DELAY, CHORUS]);
    s.view = View::Full;
    hit(&ctx, &mut s, Key::X, CTRL);
    (ctx, s)
}

fn chosen(s: &Session) -> Option<usize> {
    s.effect_keys.chosen(s.patch(s.selected).effects.len())
}

/// Makes the change asked for, as the app does once the chain plays it.
fn make(s: &mut Session) -> Option<EffectEdit> {
    let (container, edit) = s.take_effect_edit()?;
    let patch = s.edited(container, edit)?;
    match edit {
        Bypass(_) => s.set_bypass(container, patch),
        _ => s.set_patch(container, patch),
    }
    s.effects_edited(container, edit);
    Some(edit)
}

fn effect(slot: usize) -> Option<Open> {
    let slot = Some(slot);
    Some(Open::Effect { track: 0, slot })
}

/// A tap of Z and A sounds the pads.
fn pads_sound(ctx: &egui::Context, s: &mut Session) -> bool {
    s.take_words();
    hit(ctx, s, Key::A, NONE);
    let browsed = s.take_browse().is_some();
    let sounded = !s.take_words().is_empty();
    assert_ne!(browsed, sounded);
    sounded
}

#[test]
fn the_keys_change_the_effects_and_sound_nothing() {
    let (ctx, mut s) = editing();
    assert_eq!(s.take_browse(), None, "Ctrl+X opens no browser");
    assert_eq!(chosen(&s), Some(2));
    hit(&ctx, &mut s, Key::A, NONE);
    assert_eq!(s.take_browse(), effect(3));
    hit(&ctx, &mut s, Key::X, NONE);
    assert_eq!(s.take_browse(), effect(2));
    for (key, at) in [
        (Key::J, 2),
        (Key::K, 1),
        (Key::ArrowLeft, 0),
        (Key::K, 0),
        (Key::ArrowRight, 1),
        (Key::J, 2),
    ] {
        hit(&ctx, &mut s, key, NONE);
        assert_eq!(chosen(&s), Some(at), "{key:?}");
    }
    hit(&ctx, &mut s, Key::B, NONE);
    assert_eq!(make(&mut s), Some(Bypass(2)));
    assert_eq!(chosen(&s), Some(2));
    // Out of the row's end nothing moves; the keys stay on the effect that did.
    for (key, edit, at) in [
        (Key::J, None, 2),
        (Key::K, Some(Move { from: 2, to: 1 }), 1),
        (Key::ArrowLeft, Some(Move { from: 1, to: 0 }), 0),
        (Key::ArrowLeft, None, 0),
        (Key::ArrowRight, Some(Move { from: 0, to: 1 }), 1),
    ] {
        hit(&ctx, &mut s, key, SHIFT);
        assert_eq!(make(&mut s), edit, "{key:?}");
        assert_eq!(chosen(&s), Some(at), "{key:?}");
        let marked = s.patch(0).effects.iter().position(|e| e.bypass);
        assert_eq!(marked, chosen(&s));
    }
    // The next effect takes the place of a removed one, the last one that of the last.
    for (gone, next) in [(1, 1), (1, 0), (0, 0)] {
        hit(&ctx, &mut s, Key::Delete, NONE);
        assert_eq!(make(&mut s), Some(Remove(gone)));
        assert_eq!(chosen(&s), Some(next));
    }
    assert!(s.patch(0).effects.is_empty());
    hit(&ctx, &mut s, Key::Delete, NONE);
    hit(&ctx, &mut s, Key::B, NONE);
    assert_eq!(s.take_effect_edit(), None);
    // Without effects both add the first one.
    for key in [Key::A, Key::X] {
        hit(&ctx, &mut s, key, NONE);
        assert_eq!(s.take_browse(), effect(0));
    }
    // The other keys of the pads, Space and the arrows of the range too.
    let base = s.settings().note_base;
    for key in [Key::Z, Key::Q, Key::Space, Key::ArrowUp, Key::Num1] {
        hit(&ctx, &mut s, key, NONE);
    }
    assert!(!s.armed() && s.settings().note_base == base);
    assert!(s.take_words().is_empty());
}

#[test]
fn esc_and_enter_give_the_keys_back_to_the_pads() {
    for key in [Key::Escape, Key::Enter] {
        let (ctx, mut s) = editing();
        assert!(!pads_sound(&ctx, &mut s));
        hit(&ctx, &mut s, key, NONE);
        assert_eq!(chosen(&s), None);
        for key in [Key::A, Key::X] {
            hit(&ctx, &mut s, key, NONE);
            assert_eq!(s.take_words().len(), 2, "{key:?}");
        }
        assert_eq!((s.take_browse(), s.take_effect_edit()), (None, None));
    }
    // All in one frame.
    let (ctx, mut s) = playing(&[CHORUS]);
    let events = [
        tap(Key::X, CTRL),
        tap(Key::B, NONE),
        tap(Key::Escape, NONE),
        tap(Key::Z, NONE),
    ];
    run(&ctx, &mut s, events.concat(), true);
    assert_eq!(s.take_effect_edit(), Some((0, Bypass(0))));
    assert_eq!(words(&mut s), [word(60, 80), word(60, 0)]);
}

#[test]
fn ctrl_x_releases_the_held_pads() {
    let (ctx, mut s) = playing(&[CHORUS]);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    assert_eq!(words(&mut s), [word(60, 80)]);
    run(&ctx, &mut s, vec![key(Key::X, true, CTRL)], true);
    assert_eq!(words(&mut s), [word(60, 0)]);
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert!(words(&mut s).is_empty());
}

#[test]
fn the_take_goes_on_through_ctrl_x_and_esc() {
    let (ctx, mut s) = playing(&[CHORUS]);
    s.view = View::Full;
    hit(&ctx, &mut s, Key::Space, NONE);
    assert!(s.armed());
    hit(&ctx, &mut s, Key::X, CTRL);
    hit(&ctx, &mut s, Key::Escape, NONE);
    assert!(s.armed() && chosen(&s).is_none());
    hit(&ctx, &mut s, Key::Escape, NONE);
    assert!(!s.armed(), "the next Esc is the take's again");
}

#[test]
fn what_repeats_goes_on_while_the_row_has_the_keys() {
    let (ctx, mut s) = playing(&[CHORUS]);
    s.repeat = true;
    s.repeating = Some(0);
    s.take_sent();
    for (key, modifiers) in [
        (Key::X, CTRL),
        (Key::J, NONE),
        (Key::B, NONE),
        (Key::Escape, NONE),
    ] {
        hit(&ctx, &mut s, key, modifiers);
    }
    assert!(s.repeat && s.repeating == Some(0));
    assert!(s.take_sent().is_empty(), "no stop");

    let (ctx, mut s) = editing();
    hit(&ctx, &mut s, Key::Escape, NONE);
    let looper = super::super::phrase::Looper::Looping {
        notes: vec![],
        tempo: s.settings().tempo,
        start: s.clock.elapsed(),
    };
    s.sounds[0].looper = looper;
    s.take_sent();
    hit(&ctx, &mut s, Key::X, CTRL);
    hit(&ctx, &mut s, Key::Escape, NONE);
    assert!(s.looping());
    assert!(s.take_sent().is_empty(), "no stop");
}

#[test]
fn the_added_effect_is_chosen_and_the_keys_outlive_the_browser() {
    let (ctx, mut s) = editing();
    hit(&ctx, &mut s, Key::A, NONE);
    assert_eq!(s.take_browse(), effect(3));
    // The browser has the OS focus.
    run(&ctx, &mut s, vec![], false);
    let target = effect(3).unwrap();
    let (container, patch) = s.chosen(target, plugin(DELAY, "Echo")).unwrap();
    s.set_patch(container, patch);
    run(&ctx, &mut s, vec![], false);
    s.browser_closed();
    run(&ctx, &mut s, vec![], true);
    assert_eq!(chosen(&s), Some(3));
    hit(&ctx, &mut s, Key::A, NONE);
    assert_eq!(s.take_browse(), effect(4));
    s.browser_closed();
    // Any other window ends it.
    run(&ctx, &mut s, vec![], false);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(chosen(&s), None);
}

#[test]
fn another_container_pane_or_view_gives_the_keys_back() {
    let (ctx, mut s) = editing();
    crate::keyboard::view::set(&mut s, View::Simple);
    assert!(pads_sound(&ctx, &mut s));

    let (ctx, mut s) = editing();
    s.sounds.push(Sound::new("Drums".into(), true, false));
    hit(&ctx, &mut s, Key::P, CTRL);
    assert_eq!((s.selected, chosen(&s)), (1, None));
    hit(&ctx, &mut s, Key::X, CTRL);
    assert_eq!(chosen(&s), None, "the drum rows have no effects");
    assert_eq!(s.error.as_deref(), Some(t(DRUM_PATCHES)));

    // The keyboard's and the piano's keys are the pads'.
    let (ctx, mut s) = editing();
    hit(&ctx, &mut s, Key::Period, CTRL);
    assert_eq!(chosen(&s), Some(2), "a pane opened beside it takes no key");
    run(&ctx, &mut s, vec![], true);
    for pane in [Pane::Keyboard, Pane::Piano] {
        hit(&ctx, &mut s, Key::X, CTRL);
        assert_eq!(chosen(&s), Some(2));
        while s.dock.focused() != Some(pane) {
            hit(&ctx, &mut s, Key::F6, NONE);
        }
        run(&ctx, &mut s, vec![], true);
        assert_eq!(chosen(&s), None, "{pane:?}");
    }
}

#[test]
fn ctrl_x_in_another_pane_brings_the_keys_to_the_row() {
    let (ctx, mut s) = playing(&[CHORUS]);
    s.view = View::Full;
    crate::keyboard::dock::open(&mut s, Pane::Settings, true);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.dock.focused(), Some(Pane::Settings));
    hit(&ctx, &mut s, Key::X, CTRL);
    assert_eq!(s.dock.focused(), Some(Pane::Chain));
    hit(&ctx, &mut s, Key::B, NONE);
    assert_eq!(s.take_effect_edit(), Some((0, Bypass(0))));
}

#[test]
fn init_saw_says_that_it_takes_no_effect() {
    let (ctx, mut s) = open_simple();
    hit(&ctx, &mut s, Key::X, CTRL);
    assert_eq!(chosen(&s), Some(0));
    hit(&ctx, &mut s, Key::A, NONE);
    assert_eq!(s.take_browse(), None);
    assert_eq!(s.error.as_deref(), Some(t("error_effect_needs_patch")));
    assert!(s.take_words().is_empty());
}

/// The rects drawn with the edge of what the keys change.
fn marks(output: &egui::FullOutput) -> Vec<egui::Rect> {
    let color = egui::Color32::from_rgb(0xe6, 0xdb, 0x74);
    let rects = output.shapes.iter().filter_map(|c| match &c.shape {
        egui::Shape::Rect(r) if r.stroke.color == color && r.stroke.width == 3.0 => Some(r.rect),
        _ => None,
    });
    rects.collect()
}

#[test]
fn the_chosen_effect_is_marked_and_scrolled_to() {
    let (ctx, mut s) = playing(&[CHORUS]);
    assert!(marks(&run(&ctx, &mut s, vec![], true)).is_empty());
    s.set_patch(0, chain(&[CHORUS; 8]));
    super::effect_row::settle(&ctx, &mut s);
    hit(&ctx, &mut s, Key::X, CTRL);
    for _ in 0..7 {
        hit(&ctx, &mut s, Key::K, NONE);
    }
    super::effect_row::settle(&ctx, &mut s);
    let output = run(&ctx, &mut s, vec![], true);
    let [mark] = marks(&output)[..] else {
        panic!("{:?}", marks(&output));
    };
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE);
    assert!(window.contains_rect(mark), "{mark:?}");
    // Without effects the mark is on `+`.
    s.set_patch(0, chain(&[]));
    super::effect_row::settle(&ctx, &mut s);
    let output = run(&ctx, &mut s, vec![], true);
    let plus = texts(&output).into_iter().find(|(t, _)| t == "+").unwrap();
    assert!(matches!(marks(&output)[..], [mark] if mark.contains(plus.1.center())));
    hit(&ctx, &mut s, Key::Escape, NONE);
    assert!(marks(&run(&ctx, &mut s, vec![], true)).is_empty());
}

#[test]
fn the_palette_changes_the_effects_and_leaves_the_keys_where_they_were() {
    let (ctx, mut s) = playing(&[CHORUS, DELAY]);
    for (query, edit) in [
        ("bypass effect", Bypass(1)),
        ("remove effect", Remove(1)),
        ("effect earlier", Move { from: 1, to: 0 }),
    ] {
        choose(&ctx, &mut s, query);
        run(&ctx, &mut s, vec![], true);
        assert_eq!(s.take_effect_edit(), Some((0, edit)), "{query}");
        assert_eq!(chosen(&s), None);
    }
    choose(&ctx, &mut s, "add effect");
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.take_browse(), effect(2));
    choose(&ctx, &mut s, "edit effects");
    run(&ctx, &mut s, vec![], true);
    assert_eq!(chosen(&s), Some(1));
    hit(&ctx, &mut s, Key::K, NONE);
    choose(&ctx, &mut s, "bypass effect");
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.take_effect_edit(), Some((0, Bypass(0))));
    assert_eq!(chosen(&s), Some(0));
    // What plays the pads gets its key all the same.
    let base = s.settings().note_base;
    choose(&ctx, &mut s, "octave up");
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.settings().note_base, base + 12);
    assert!(!command_palette::is_open(&ctx));
    assert_eq!(chosen(&s), None);
    assert!(s.take_words().is_empty());

    // From another pane, too.
    s.view = View::Full;
    crate::keyboard::dock::open(&mut s, Pane::Settings, true);
    run(&ctx, &mut s, vec![], true);
    choose(&ctx, &mut s, "bypass effect");
    run(&ctx, &mut s, vec![], true);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.take_effect_edit(), Some((0, Bypass(1))));
}

#[test]
fn the_palette_lists_only_the_changes_that_can_be_made() {
    let (ctx, mut s) = open_simple();
    search(&ctx, &mut s, "effect");
    let all = [
        "Edit effects",
        "Add effect",
        "Replace effect",
        "Bypass effect",
        "Remove effect",
        "Move effect earlier",
        "Move effect later",
    ];
    let listed = |s: &Session| all.map(|name| lists(&ctx, s, name));
    let only = |names: &[usize]| std::array::from_fn(|i| names.contains(&i));
    assert_eq!(listed(&s), only(&[0]));
    s.set_patch(0, chain(&[]));
    assert_eq!(listed(&s), only(&[0, 1]));
    s.set_patch(0, chain(&[CHORUS]));
    assert_eq!(listed(&s), only(&[0, 1, 2, 3, 4]));
    s.set_patch(0, chain(&[CHORUS, DELAY]));
    assert_eq!(listed(&s), only(&[0, 1, 2, 3, 4, 5]));
    s.sounds[0].drums = true;
    assert_eq!(listed(&s), only(&[]));
}
