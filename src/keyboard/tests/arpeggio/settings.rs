//! What the arpeggio's pane sets: the order, the octaves, the length and the words it shows.
use super::*;
use crate::{
    engine::arpeggio::Steps,
    i18n::{text_in, with_language},
    keyboard::arpeggio::{Pattern, Settings},
    workspace::{self, tests::scratch},
};

/// The lap over `pitches`, each at its own velocity.
fn over(pitches: &[(u8, u8)], pattern: Pattern, octaves: u8) -> Steps {
    let settings = Settings {
        pattern,
        octaves,
        ..Settings::default()
    };
    crate::keyboard::arpeggio::lap(pitches, settings)
}

#[test]
fn each_order_and_octave_plays_its_pitches() {
    let (ctx, mut s) = on();
    down(&ctx, &mut s, Key::Z);
    commands(&mut s);
    // From two octaves, the default.
    for (text, pitches) in [
        ("1", vec![48, 52, 55]),
        ("3", vec![48, 52, 55, 60, 64, 67, 72, 76, 79]),
        ("2", vec![48, 52, 55, 60, 64, 67]),
        ("Down", vec![67, 64, 60, 55, 52, 48]),
        ("UpDown", vec![48, 52, 55, 60, 64, 67, 64, 60, 55, 52]),
        ("Up", vec![48, 52, 55, 60, 64, 67]),
    ] {
        set(&ctx, &mut s, text);
        assert_eq!(lap(&mut s), pitches, "{text}");
    }
    up(&ctx, &mut s, Key::Z);
    // One note of the `Note` mode.
    assert_eq!(
        over(&[(60, 90)], Pattern::Up, 3),
        [(60, 90), (72, 90), (84, 90)]
    );
    assert_eq!(over(&[(60, 90)], Pattern::UpDown, 1), [(60, 90)]);
    // Nothing above 127.
    assert_eq!(
        over(&[(112, 1), (120, 2)], Pattern::Up, 3),
        [(112, 1), (120, 2), (124, 1)]
    );
    // C4 is both a key and an octave above C3: once, as the key was played.
    assert_eq!(
        over(&[(60, 20), (48, 10)], Pattern::Up, 2),
        [(48, 10), (60, 20), (72, 20)]
    );
    // Wider than an octave: still from low to high.
    assert_eq!(
        over(&[(48, 1), (64, 2)], Pattern::Up, 2),
        [(48, 1), (60, 1), (64, 2), (76, 2)]
    );
}

#[test]
fn random_draws_sixteen_notes_that_repeat_until_the_keys_change() {
    for count in [2, 3, 6] {
        let chord: Steps = (0..count).map(|i| (60 + i, 100)).collect();
        for _ in 0..200 {
            let lap = over(&chord, Pattern::Random, 1);
            assert_eq!(lap.len(), 16);
            assert!(lap.iter().all(|note| chord.contains(note)));
            // The lap repeats, so its last note is beside its first.
            for i in 0..16 {
                assert_ne!(lap[i], lap[(i + 1) % 16], "{lap:?}");
            }
        }
    }
    assert_eq!(over(&[(60, 90)], Pattern::Random, 1), [(60, 90); 16]);
    let (ctx, mut s) = on();
    set(&ctx, &mut s, "Random");
    down(&ctx, &mut s, Key::Z);
    let first = lap(&mut s);
    // Another length keeps the notes drawn.
    drag(&ctx, &mut s, 30.0);
    let sent = commands(&mut s);
    let Some(Command::Play { steps, ms, .. }) = sent.last() else {
        panic!("{sent:?}");
    };
    let pitches: Vec<u8> = steps.iter().map(|&(p, _)| p).collect();
    assert_eq!((pitches, *ms), (first, s.arpeggio.settings.ms));
    down(&ctx, &mut s, Key::X);
    assert_eq!(lap(&mut s).len(), 16);
}

/// Drags the length's bar by `by` points.
fn drag(ctx: &egui::Context, s: &mut Session, by: f32) {
    let output = run(ctx, s, vec![], true);
    let label = format!("{} ms", s.arpeggio.settings.ms);
    let pane = group(s, Pane::Arpeggio);
    let texts = texts(&output);
    let at = (texts.iter()).find(|(t, at)| *t == label && pane.contains(at.center()));
    let at = at.expect("the bar").1.center();
    run(ctx, s, pointer(at, Some(true)), true);
    let to = at + egui::vec2(by, 0.0);
    run(ctx, s, pointer(to, None), true);
    run(ctx, s, pointer(to, None), true);
    run(ctx, s, pointer(to, Some(false)), true);
}

#[test]
fn the_bar_sets_the_length_within_its_ends_while_it_plays() {
    let (ctx, mut s) = on();
    down(&ctx, &mut s, Key::Z);
    commands(&mut s);
    // 24 of 120 points: a fifth of 30 to 500 ms, to the nearest 5.
    drag(&ctx, &mut s, 24.0);
    assert_eq!(s.arpeggio.settings.ms, 220);
    let sent = commands(&mut s);
    assert!(
        matches!(sent.as_slice(), [Command::Play { ms: 220, .. }]),
        "{sent:?}"
    );
    drag(&ctx, &mut s, 400.0);
    assert_eq!(s.arpeggio.settings.ms, 500);
    drag(&ctx, &mut s, -400.0);
    assert_eq!(s.arpeggio.settings.ms, 30);
}

#[test]
fn the_settings_stay_closed_and_saved() {
    let set_to = Settings {
        hold: true,
        pattern: Pattern::UpDown,
        octaves: 3,
        ms: 200,
    };
    let (ctx, mut s) = on();
    s.arpeggio.settings = set_to;
    button(&ctx, &mut s);
    button(&ctx, &mut s);
    assert_eq!(s.arpeggio.settings, set_to);
    let dir = scratch("arpeggio-status");
    Autosave::new(dir.clone()).follow(&mut s, true);
    let path = workspace::status_path(&dir);
    let resumed = |json: &serde_json::Value| {
        std::fs::write(&path, json.to_string()).unwrap();
        let mut r = Session::new(|_| false);
        r.restore(None, workspace::read_json(&path));
        r
    };
    let mut json: serde_json::Value = workspace::read_json(&path).unwrap();
    assert_eq!(resumed(&json).arpeggio.settings, set_to);
    json["arpeggio"]["octaves"] = 9.into();
    json["arpeggio"]["ms"] = 1.into();
    let fitted = resumed(&json).arpeggio.settings;
    assert_eq!((fitted.octaves, fitted.ms), (3, 30));
    // A file from before the arpeggio keeps its other parts.
    json.as_object_mut().unwrap().remove("arpeggio");
    let r = resumed(&json);
    assert_eq!(r.arpeggio.settings, Settings::default());
    assert_eq!(r.settings().mode, Mode::Triad);
}

/// The texts of the pane, its tab and the button, each inside what it is drawn in.
fn whole() -> Vec<String> {
    let (ctx, mut s) = on();
    let drawn = run(&ctx, &mut s, vec![], true);
    let pane = group(&s, Pane::Arpeggio);
    let mut shown: Vec<String> = vec![];
    let mut placed: Vec<egui::Rect> = vec![];
    for c in &drawn.shapes {
        let egui::Shape::Text(text) = &c.shape else {
            continue;
        };
        let at = c.shape.visual_bounding_rect();
        if !pane.contains(at.center()) {
            continue;
        }
        let name = text.galley.text();
        assert!(
            c.clip_rect.contains_rect(at) && pane.contains_rect(at),
            "{name} is cut"
        );
        assert!(!placed.iter().any(|p| p.intersects(at)), "{name} overlaps");
        placed.push(at);
        shown.push(name.to_owned());
    }
    let hold = super::super::languages::spot(&ctx, &mut s, "hold");
    shown.extend(super::super::languages::hovering(&ctx, &mut s, hold));
    let bar = super::super::languages::spot(&ctx, &mut s, "125 ms");
    shown.extend(super::super::languages::hovering(&ctx, &mut s, bar));
    shown
}

#[test]
fn the_pane_speaks_both_languages_uncut() {
    let (ja, en) = (whole(), with_language("en", whole));
    let keys = [
        "pane_arpeggio",
        "arpeggio_hold",
        "arpeggio_octaves",
        "arpeggio_length",
        "help_arpeggio_stop",
    ];
    super::super::languages::speaks_both(&ja, &en, &keys);
    assert_eq!(text_in("ja", "pane_arpeggio"), "アルペジオ");
}
