use super::*;
use crate::{
    chain::Chain,
    chain_settings::Settings,
    keyboard::Session,
    native_test::native,
    sound_test::{RATE, bass, peak, render, similarity},
};

#[test]
#[ignore = "requires installed Surge XT; renders offline"]
fn a_patch_the_player_selects_is_answered_and_changes_the_sound() {
    native(patch_changes_the_sound);
}

fn patch_changes_the_sound() {
    let (surge, state) = bass();
    let mut session = Session::new(|_| false);
    let target = Open::Patch { track: 0 };
    let (mut link, mut player) = connected(target);
    let _shared = player.select(target, surge, &state);
    let mut after = None;
    applied(&mut link, |target, slot, _| {
        let (container, patch) = session.chosen(target, slot)?;
        after = Some(Chain::open(RATE, &patch)?);
        session.set_patch(container, patch);
        Ok(())
    });
    assert_eq!(player.receive(), ToPlayer::Applied(Ok(())));
    assert_eq!(session.patch(0).label(), "Bass 1");
    let before = render(&Chain::open(RATE, &Settings::default()).unwrap());
    let again = render(&Chain::open(RATE, &Settings::default()).unwrap());
    let after = render(&after.unwrap());
    let same = similarity(&before, &again);
    let changed = similarity(&before, &after);
    println!(
        "peaks {:.3} / {:.3}; Init Saw twice r = {same:.3}; Init Saw and Bass 1 r = {changed:.3}",
        peak(&before),
        peak(&after)
    );
    assert!(peak(&before) > 0.01 && peak(&after) > 0.01);
    assert!(same > 0.9, "the measure cannot tell sounds apart: {same}");
    assert!(changed < 0.9, "the sound did not change: {changed}");
}
