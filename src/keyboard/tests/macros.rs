//! The Simple view's Macro rows: which Macros a patch shows and what a click sends.
use super::float::click_text;
use super::*;
use crate::{
    chain_settings::Settings as Patch,
    engine::keys::{Keys, cc},
    i18n::t,
    keyboard::{
        macros::{MACROS, Row, Target, rows},
        view::View,
        window::FULL,
    },
};
use std::time::{Duration, Instant};

/// A Surge XT patch whose Macro 1 is named `Cutoff` and saved at 0.5, routing Macro 1 and 3.
pub(super) fn surge() -> Patch {
    let xml = br#"<patch><customcontroller><entry i="0" bipolar="0" v="0.5" label="Cutoff"/><entry i="2" bipolar="0" v="0" label="-"/></customcontroller><parameters><p><modrouting source="7" depth="0.3"/><modrouting source="9" depth="1"/></p></parameters></patch>"#;
    let mut state = b"sub3".to_vec();
    state.extend((xml.len() as u32).to_le_bytes());
    state.extend([0; 24]);
    state.extend(xml);
    let mut instrument = crate::workspace::tests::instrument();
    instrument.plugin.format = "CLAP".into();
    instrument.plugin.id = "org.surge-synth-team.surge-xt".into();
    instrument.plugin.name = "Surge XT".into();
    instrument.state = state;
    Patch {
        instrument: Some(instrument),
        ..Patch::default()
    }
}

/// The texts of the Macro rows drawn: those that start with a row's name.
fn drawn_rows(ctx: &egui::Context, s: &mut Session) -> Vec<String> {
    let output = run(ctx, s, vec![], true);
    texts(&output)
        .into_iter()
        .map(|(t, _)| t)
        .filter(|t| t.starts_with("Cutoff") || t.starts_with("Macro 3"))
        .collect()
}

/// The Simple view with auto sweep off: the rows stay where the patch left them.
fn open_manual() -> (egui::Context, Session) {
    let (ctx, mut s) = open_simple();
    s.macro_auto = false;
    (ctx, s)
}

fn row_rect(ctx: &egui::Context, number: usize) -> egui::Rect {
    ctx.data(|d| d.get_temp(egui::Id::unique(("macro-row", number))))
        .expect("drawn")
}

fn click_row(ctx: &egui::Context, s: &mut Session, number: usize) {
    let at = row_rect(ctx, number).center();
    run(ctx, s, pointer(at, Some(true)), true);
    run(ctx, s, pointer(at, Some(false)), true);
}

/// The words the audio thread takes from the session's Macros at each of `times`.
fn sent(s: &Session, times: &[Instant]) -> Vec<u32> {
    let (lane, sweeps) = s.macros();
    assert_eq!(lane, 0);
    let mut keys = Keys::default();
    keys.macros(sweeps);
    let mut sent = vec![];
    for &now in times {
        let mut out = [0u32; 16];
        let count = keys.take(now, &mut out);
        sent.extend_from_slice(&out[..count]);
    }
    sent
}

/// The distinct values sent on CC `controller`.
fn values(words: &[u32], controller: u8) -> Vec<u8> {
    let mut values: Vec<u8> = (words.iter())
        .filter(|w| *w & 0xffff_ff00 == cc(controller, 0))
        .map(|w| (w & 0x7f) as u8)
        .collect();
    values.sort_unstable();
    values.dedup();
    values
}

/// Times a quarter second apart over six seconds from now.
fn six_seconds() -> Vec<Instant> {
    let now = Instant::now();
    (0..24)
        .map(|n| now + Duration::from_millis(n * 250))
        .collect()
}

#[test]
fn surge_rows_list_the_routed_macros_by_name() {
    assert_eq!(
        rows(&surge()),
        [
            Row {
                number: 1,
                name: "Cutoff".into(),
                position: Some(0.5),
                target: Target::Cc(41),
            },
            Row {
                number: 3,
                name: "Macro 3".into(),
                position: Some(0.0),
                target: Target::Cc(43),
            },
        ]
    );
    let (ctx, mut s) = open_manual();
    // A container without an instrument plays Init Saw, which has no rows.
    assert!(drawn_rows(&ctx, &mut s).is_empty());
    s.set_patch(0, surge());
    assert_eq!(drawn_rows(&ctx, &mut s), ["Cutoff  64", "Macro 3   0"]);
    // The drum rows play their own patches.
    s.sounds[0].drums = true;
    s.set_patch(0, surge());
    assert!(drawn_rows(&ctx, &mut s).is_empty());
    s.sounds[0].drums = false;
    s.set_patch(0, surge());
    assert_eq!(drawn_rows(&ctx, &mut s).len(), 2);
    // The Full view has no rows.
    s.view = View::Full;
    assert!(drawn_rows(&ctx, &mut s).is_empty());
    assert_eq!(s.macros().1, [None; MACROS]);
}

#[test]
fn a_clicked_row_sweeps_its_cc_alone() {
    let (ctx, mut s) = open_manual();
    s.set_patch(0, surge());
    run(&ctx, &mut s, vec![], true);
    assert!(
        sent(&s, &six_seconds()).is_empty(),
        "stopped rows send nothing"
    );
    click_row(&ctx, &mut s, 1);
    let words = sent(&s, &six_seconds());
    let swept = values(&words, 41);
    assert!(swept.len() >= 3, "{swept:?}");
    assert!(values(&words, 43).is_empty(), "{words:x?}");
    assert!(s.ticking(), "the value moves on the window");
    // A second into the sweep, 127 * 1000 / 2900 = 43.8, and further by what the click takes.
    let started = Instant::now() - Duration::from_millis(1000);
    s.macro_sweeps[0] = Some(started);
    click_row(&ctx, &mut s, 1);
    let latest = started.elapsed().as_millis() * 127 / 2900;
    assert!(sent(&s, &six_seconds()).is_empty());
    assert!(!s.ticking());
    // The row shows where the sweep left the instrument, not the patch's 64.
    let shown = drawn_rows(&ctx, &mut s);
    let value: u128 = shown[0]["Cutoff".len()..].trim().parse().unwrap();
    assert!((43..=latest).contains(&value), "{shown:?}, {latest}");
    // A new patch shows its own value again.
    s.set_patch(0, surge());
    assert_eq!(drawn_rows(&ctx, &mut s)[0], "Cutoff  64");
}

#[test]
fn a_new_patch_sweeps_every_row_from_its_start() {
    let (ctx, mut s) = open_simple();
    assert!(s.macro_auto, "auto sweep is on at startup");
    s.set_patch(0, surge());
    run(&ctx, &mut s, vec![], true);
    let words = sent(&s, &six_seconds());
    for controller in [41, 43] {
        let swept = values(&words, controller);
        assert!(swept.len() >= 3, "CC{controller} {swept:?}");
    }
    assert!(s.macro_sweeps[1].is_none(), "Macro 2 has no row");
    // A row clicked off stops alone; auto sweep stays on.
    click_row(&ctx, &mut s, 1);
    assert!(s.macro_sweeps[0].is_none() && s.macro_sweeps[2].is_some());
    // As a random or browsed patch arrives: its rows sweep from the start again.
    let before = s.macro_sweeps[2].unwrap();
    s.set_patch(0, surge());
    assert_eq!(s.macro_sweeps, [None; MACROS]);
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.macro_sweeps.iter().flatten().count(), 2);
    assert!(s.macro_sweeps[2].unwrap() > before);
    // The ☰ menu's Full view stops them, and the Simple view sweeps them again.
    click_text(&ctx, &mut s, "☰", egui::PointerButton::Primary);
    click_text(&ctx, &mut s, t(FULL), egui::PointerButton::Primary);
    assert_eq!(s.view, View::Full);
    assert_eq!(s.macro_sweeps, [None; MACROS]);
    click_text(&ctx, &mut s, "☰", egui::PointerButton::Primary);
    click_text(&ctx, &mut s, t(FULL), egui::PointerButton::Primary);
    assert_eq!(s.view, View::Simple);
    assert_eq!(s.macros().1.iter().flatten().count(), 2);
}

#[test]
fn with_auto_sweep_off_a_new_patch_leaves_its_rows_stopped() {
    let (ctx, mut s) = open_simple();
    s.set_patch(0, surge());
    run(&ctx, &mut s, vec![], true);
    click_text(&ctx, &mut s, "auto sweep", egui::PointerButton::Primary);
    assert!(!s.macro_auto);
    assert_eq!(s.macro_sweeps, [None; MACROS]);
    s.set_patch(0, surge());
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.macro_sweeps, [None; MACROS]);
    assert!(sent(&s, &six_seconds()).is_empty());
    // The button turns it on again and every row sweeps.
    click_text(&ctx, &mut s, "auto sweep", egui::PointerButton::Primary);
    assert!(s.macro_auto);
    assert_eq!(s.macro_sweeps.iter().flatten().count(), 2);
}

/// A CLAP patch of `id` saving `state`.
fn clap(id: &str, state: Vec<u8>) -> Patch {
    let mut patch = surge();
    let slot = patch.instrument.as_mut().unwrap();
    slot.plugin.id = id.into();
    slot.state = state;
    patch
}

/// A Vaporizer2 state whose mod matrix takes Custom modulator 2 and 4, the second named `LPF`.
fn vaporizer2() -> Patch {
    let xml = r#"<VASTvaporizer2 CustomModulator4Text="LPF"><PARAM id="m_fCustomModulator2" text="50"/><PARAM id="m_uModMatSrce1" text="CustomModulator2"/><PARAM id="m_uModMatSrce2" text="CustomModulator4"/></VASTvaporizer2>"#;
    let mut state = b"VC2!".to_vec();
    state.extend((xml.len() as u32).to_le_bytes());
    state.extend(xml.as_bytes());
    state.push(0);
    clap("com.vastdynamics.VAST2", state)
}

/// A Six Sines state whose Op 2 takes Macro 1 onto a target.
fn six_sines() -> Patch {
    let xml = r#"<patch id="org.baconpaul.six-sines" version="12"><params><p id="1902" v="400" /><p id="1911" v="3" /><p id="40000" v="0" /></params><macroNames><macroName idx="0"><![CDATA[Growl]]></macroName></macroNames></patch>"#;
    let mut state = xml.as_bytes().to_vec();
    state.push(0);
    clap("org.baconpaul.six-sines", state)
}

/// A Floe state v30 whose Macro 1 and 3 have destinations, Macro 1 also following CC1.
fn floe() -> Patch {
    let mut b = vec![];
    b.extend(0x2a49_1f93u32.to_le_bytes());
    b.extend(30u16.to_le_bytes());
    b.extend(0x0002_0002u32.to_le_bytes());
    for _ in 0..3 {
        b.extend([0; 2 + 16 + 64 * 8 + 2]);
    }
    b.extend([0; 1 + 6]);
    b.extend(0u16.to_le_bytes());
    b.push(4);
    for (name, destinations) in [("Macro 1", 1u8), ("Macro 2", 0), ("Air", 1), ("Macro 4", 0)] {
        b.extend((name.len() as u32).to_le_bytes());
        b.extend(name.as_bytes());
        b.push(destinations);
        for d in 0..u32::from(destinations) {
            b.extend(d.to_le_bytes());
            b.extend(0.5f32.to_le_bytes());
        }
    }
    b.push(0);
    b.extend([0; 8]);
    // CC1 onto Macro 1's parameter.
    b.extend(1u32.to_le_bytes());
    b.push(1);
    b.extend(101u32.to_le_bytes());
    b.extend([0; 21]);
    clap("com.floe-audio.floe", b)
}

/// The number, name and target of each row of `patch`.
fn summary(patch: &Patch) -> Vec<(usize, String, Target)> {
    (rows(patch).into_iter())
        .map(|row| (row.number, row.name, row.target))
        .collect()
}

#[test]
fn parameter_instruments_list_their_movable_macros() {
    use crate::instrument_macros::Instrument::{Floe, SixSines, Vaporizer2};
    let p = Target::Parameter;
    assert_eq!(
        summary(&vaporizer2()),
        [
            (2, "Macro 2".into(), p(Vaporizer2)),
            (4, "LPF".into(), p(Vaporizer2)),
        ]
    );
    assert_eq!(summary(&six_sines()), [(1, "Growl".into(), p(SixSines))]);
    // Macro 1 follows CC1 already; a second writer would fight it.
    assert_eq!(summary(&floe()), [(3, "Air".into(), p(Floe))]);
    // The rows are drawn and a click sweeps the parameter, not a CC.
    let (ctx, mut s) = open_manual();
    s.set_patch(0, vaporizer2());
    run(&ctx, &mut s, vec![], true);
    click_row(&ctx, &mut s, 4);
    let (_, sweeps) = s.macros();
    assert!(matches!(
        sweeps[3],
        Some((Target::Parameter(Vaporizer2), _))
    ));
    assert_eq!(sweeps.iter().flatten().count(), 1);
    assert!(sent(&s, &six_seconds()).is_empty(), "no CC words");
}

fn f3(ctx: &egui::Context, s: &mut Session) {
    run(ctx, s, tap(Key::F3, Modifiers::NONE).to_vec(), true);
}

#[test]
fn f3_turns_auto_sweep_on_with_every_row_then_off_with_every_row_stopped() {
    let (ctx, mut s) = open_manual();
    // Init Saw has no rows: F3 changes nothing.
    f3(&ctx, &mut s);
    assert!(!s.macro_auto);
    assert_eq!(s.macro_sweeps, [None; MACROS]);
    // The rows are read by F3 itself, before they are drawn.
    s.set_patch(0, surge());
    f3(&ctx, &mut s);
    assert!(s.macro_auto);
    let words = sent(&s, &six_seconds());
    for controller in [41, 43] {
        let swept = values(&words, controller);
        assert!(swept.len() >= 3, "CC{controller} {swept:?}");
    }
    assert!(s.macro_sweeps[1].is_none(), "Macro 2 has no row");
    // A row clicked off still stops with F3, which turns auto sweep off.
    click_row(&ctx, &mut s, 1);
    f3(&ctx, &mut s);
    assert!(!s.macro_auto);
    assert_eq!(s.macro_sweeps, [None; MACROS]);
    assert!(sent(&s, &six_seconds()).is_empty());
    // On again: the stopped row sweeps too.
    f3(&ctx, &mut s);
    assert_eq!(s.macro_sweeps.iter().flatten().count(), 2);
}

/// F3 on `patch`, an Altitude one named `Phaser` and `HP`, sweeps both parameters.
fn f3_sweeps_both_altitude_macros(patch: Patch) {
    let target = Target::Parameter(crate::instrument_macros::Instrument::Altitude);
    assert_eq!(
        summary(&patch),
        [(1, "Phaser".into(), target), (2, "HP".into(), target)]
    );
    let (ctx, mut s) = open_manual();
    s.set_patch(0, patch);
    f3(&ctx, &mut s);
    let (_, sweeps) = s.macros();
    let swept: Vec<_> = sweeps.iter().map(|m| m.map(|(to, _)| to)).collect();
    let mut expected = [None; MACROS];
    expected[..2].fill(Some(target));
    assert_eq!(swept, expected);
    assert!(sent(&s, &six_seconds()).is_empty(), "no CC words");
}

#[test]
fn f3_sweeps_the_altitude_macros_the_patch_uses() {
    let state = crate::instrument_macros::altitude::tests::state(
        [
            ("Phaser", 0.0, true),
            ("HP", 0.0, true),
            ("Macro 3", 0.5, false),
            ("Macro 4", 0.5, false),
        ],
        0.4,
    );
    f3_sweeps_both_altitude_macros(clap("nakst.Altitude", state));
}

#[test]
#[ignore = "requires cmrt's patch catalog and Altitude; no window or audio"]
fn f3_sweeps_the_macros_of_an_installed_altitude_patch() {
    crate::native_test::native(|| {
        f3_sweeps_both_altitude_macros(crate::catalog::native_tests::altitude_patch());
    });
}

#[test]
fn f3_does_nothing_in_the_full_view() {
    let (ctx, mut s) = open();
    s.set_patch(0, surge());
    run(&ctx, &mut s, vec![], true);
    f3(&ctx, &mut s);
    assert!(s.macro_auto);
    assert_eq!(s.macro_sweeps, [None; MACROS]);
    assert_eq!(s.macros().1, [None; MACROS]);
    assert!(!s.handled, "F3 is left unhandled");
}

#[test]
fn the_palette_lists_the_macro_sweep_only_for_shown_rows() {
    use super::palette::{choose, lists};
    let (ctx, mut s) = open_manual();
    assert!(!lists(&ctx, &s, "Macro sweep"), "Init Saw has no rows");
    s.set_patch(0, surge());
    run(&ctx, &mut s, vec![], true);
    assert!(lists(&ctx, &s, "Macro sweep"));
    choose(&ctx, &mut s, "macro sweep");
    // A candidate without keys runs on the next frame.
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.macro_sweeps.iter().flatten().count(), 2);
    choose(&ctx, &mut s, "macro sweep");
    // A candidate without keys runs on the next frame.
    run(&ctx, &mut s, vec![], true);
    assert_eq!(s.macro_sweeps, [None; MACROS]);
    click_text(&ctx, &mut s, "☰", egui::PointerButton::Primary);
    click_text(&ctx, &mut s, t(FULL), egui::PointerButton::Primary);
    assert!(!lists(&ctx, &s, "Macro sweep"), "the Full view has no rows");
}
