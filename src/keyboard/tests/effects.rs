//! The changes of the effects: what is asked for, and the chain each one makes.
use super::*;
use crate::{chain_settings::Settings as Patch, resident_ipc::Open, workspace::tests::instrument};

/// Containers playing effects named `names`, the second one the drum rows.
fn chained(names: &[&str]) -> Session {
    let (_, mut s) = open();
    let effect = |name: &&str| PluginState {
        preset_name: Some((*name).into()),
        ..instrument()
    };
    let patch = Patch {
        instrument: Some(instrument()),
        effects: names.iter().map(effect).collect(),
        ..Patch::default()
    };
    s.set_patch(0, patch.clone());
    s.sounds.push(Sound::new("Drums".into(), true, false));
    s.set_patch(1, patch);
    s
}

/// The effects' names, `-` before a bypassed one.
fn names(patch: &Patch) -> Vec<String> {
    let name = |e: &PluginState| {
        let off = if e.bypass { "-" } else { "" };
        format!("{off}{}", e.preset_name.as_deref().unwrap())
    };
    patch.effects.iter().map(name).collect()
}

/// Asks for `edit` and keeps what it makes, as the caller does once it plays.
fn edit(s: &mut Session, edit: EffectEdit) -> Vec<String> {
    s.edit_effects(edit);
    let (container, taken) = s.take_effect_edit().unwrap();
    assert_eq!((container, taken), (0, edit));
    assert_eq!(s.take_effect_edit(), None, "asked once");
    let before = s.patch(0).clone();
    if let Some(patch) = s.edited(container, edit) {
        assert_eq!(s.patch(0), &before, "kept until it plays");
        assert_eq!(patch.instrument, before.instrument);
        s.set_patch(container, patch);
    }
    names(s.patch(0))
}

#[test]
fn effects_are_removed_moved_and_bypassed_by_their_place() {
    use EffectEdit::{Bypass, Move, Remove};
    let mut s = chained(&["A", "B", "C", "D"]);
    assert_eq!(edit(&mut s, Move { from: 0, to: 2 }), ["B", "C", "A", "D"]);
    assert_eq!(edit(&mut s, Move { from: 3, to: 0 }), ["D", "B", "C", "A"]);
    assert_eq!(edit(&mut s, Bypass(1)), ["D", "-B", "C", "A"]);
    // The bypass goes with its effect.
    assert_eq!(edit(&mut s, Move { from: 1, to: 2 }), ["D", "C", "-B", "A"]);
    assert_eq!(edit(&mut s, Remove(0)), ["C", "-B", "A"]);
    assert_eq!(edit(&mut s, Bypass(1)), ["C", "B", "A"]);
    assert_eq!(edit(&mut s, Remove(2)), ["C", "B"]);
    assert_eq!(edit(&mut s, Remove(1)), ["C"]);
    assert!(edit(&mut s, Remove(0)).is_empty());
}

#[test]
fn what_is_not_there_changes_nothing() {
    use EffectEdit::{Bypass, Move, Remove};
    let edits = |at| {
        [
            Remove(at),
            Bypass(at),
            Move { from: at, to: 0 },
            Move { from: 0, to: at },
        ]
    };
    let two = chained(&["A", "B"]);
    let none = chained(&[]);
    for edit in edits(2).into_iter().chain(edits(usize::MAX)) {
        assert_eq!(two.edited(0, edit), None, "{edit:?}");
    }
    assert_eq!(two.edited(0, Move { from: 1, to: 1 }), None);
    for edit in edits(0).into_iter().chain(edits(1)) {
        assert_eq!(none.edited(0, edit), None, "{edit:?} without effects");
        assert_eq!(two.edited(1, edit), None, "{edit:?} on the drum rows");
        assert_eq!(two.edited(9, edit), None, "{edit:?} on no container");
    }
}

#[test]
fn an_edit_belongs_to_the_container_it_was_asked_on() {
    let mut s = chained(&["A"]);
    s.edit_effects(EffectEdit::Remove(0));
    sounds::select(&mut s, 1);
    assert_eq!(s.take_effect_edit(), Some((0, EffectEdit::Remove(0))));
}

#[test]
fn a_browser_is_asked_for_one_place_in_the_chain() {
    let mut s = chained(&["A", "-B"]);
    for at in [0, 2] {
        browse(&mut s, Browse::Effect(at));
        let slot = Some(at);
        assert_eq!(s.take_browse(), Some(Open::Effect { track: 0, slot }));
    }
    // An effect chosen for a bypassed one's place is heard.
    let patch = s.edited(0, EffectEdit::Bypass(1)).unwrap();
    s.set_bypass(0, patch);
    let target = Open::Effect {
        track: 0,
        slot: Some(1),
    };
    let chosen = PluginState {
        preset_name: Some("C".into()),
        ..instrument()
    };
    let (_, patch) = s.chosen(target, chosen).unwrap();
    assert_eq!(names(&patch), ["A", "C"]);
}

#[test]
fn a_bypass_leaves_the_macros_sweeping() {
    let mut s = chained(&["A"]);
    s.macro_sweeps[0] = Some(Instant::now());
    let patch = s.edited(0, EffectEdit::Bypass(0)).unwrap();
    s.set_bypass(0, patch);
    assert_eq!(names(s.patch(0)), ["-A"]);
    assert!(s.macro_sweeps[0].is_some());
}
