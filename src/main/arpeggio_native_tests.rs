//! The arpeggio played, retuned and stopped by keys and clicks in the whole app but its window.
use super::*;
use audio_plugin_keyboard::{native_library, recording};
use eframe::{
    App,
    egui::{Event, Key, Modifiers, PointerButton},
};
use std::time::{Duration, Instant};

const Z: [u8; 6] = [48, 52, 55, 60, 64, 67];
const X: [u8; 6] = [50, 53, 57, 62, 65, 69];
/// A note's 125 ms at 120 BPM.
const TICKS: u64 = 120;

struct Rig {
    app: Keyboard,
    ctx: egui::Context,
}

impl Rig {
    fn frame(&mut self, events: Vec<Event>) {
        let size = egui::vec2(800.0, 500.0);
        let input = egui::RawInput {
            events,
            focused: true,
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| app.frame(ui));
        output.textures_delta.clear();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers, pressed: bool) {
        self.frame(vec![Event::Key {
            key,
            // The pads go by the place of the key.
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }]);
    }

    fn tap(&mut self, key: Key, modifiers: Modifiers) {
        self.key(key, modifiers, true);
        self.key(key, modifiers, false);
    }

    fn click(&mut self, at: egui::Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
    }

    fn run(&mut self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            self.frame(vec![]);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Taps Space and draws until another patch plays.
    fn random(&mut self) {
        let preset = |app: &Keyboard| {
            let instrument = app.session.patch(0).instrument.as_ref();
            instrument.and_then(|i| i.preset_name.clone())
        };
        let (before, asked) = (preset(&self.app), Instant::now());
        self.tap(Key::Space, Modifiers::NONE);
        while preset(&self.app) == before {
            assert!(asked.elapsed() < Duration::from_secs(30), "no other patch");
            self.run(10);
        }
        println!("{:?} after {:.0?}", preset(&self.app), asked.elapsed());
    }

    /// The (tick, pitch) of each Note On of today's entries.
    fn kept(&self) -> Vec<Vec<(u64, u8)>> {
        let path = history::day_path(&self.app.dir, &history::today());
        if !path.is_file() {
            return vec![];
        }
        let entries = history::read(&path).unwrap().into_iter();
        let ons = entries.map(|(_, entry)| {
            let ons = entry.events.iter().filter(|e| recording::note_on(e));
            ons.map(|e| (e.tick, e.data[0])).collect()
        });
        ons.collect()
    }
}

/// `entry` plays `lap` from some place in it on, a note every 125 ms.
fn assert_lap(entry: &[(u64, u8)], lap: &[u8]) {
    let from = lap.iter().position(|&p| p == entry[0].1).expect("a pitch");
    for (n, &(tick, pitch)) in entry.iter().enumerate() {
        assert_eq!(pitch, lap[(from + n) % lap.len()], "note {n} of {entry:?}");
        // Milliseconds and ticks both round.
        let due = entry[0].0 + n as u64 * TICKS;
        assert!(tick.abs_diff(due) <= 2, "note {n} of {entry:?}");
    }
}

#[test]
#[ignore = "requires cmrt's patch catalog, its instruments and the default audio output; emits audio"]
fn the_arpeggio_plays_through_random_patches_and_goes_to_the_history_file() {
    // The bin's tests see the library without its test catalog; `main` would choose.
    let _ = i18n::initialize(&["--lang".into(), "ja".into()]);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let _library = native_library::load_at(&root.join("target/native-test")).unwrap();
    let dir = root.join("target/unit-test/arpeggio-app");
    std::fs::create_dir_all(&dir).unwrap();
    let _ = std::fs::remove_file(history::day_path(&dir, &history::today()));
    let mut session = Session::new(|_| false);
    session.keep_history_in(dir.clone());
    let mut rig = Rig {
        app: Keyboard::start(session, dir),
        ctx: egui::Context::default(),
    };
    rig.frame(vec![]);
    while !rig.app.settled() {
        rig.run(10);
    }
    let none = Modifiers::NONE;
    // Triad.
    rig.tap(Key::Tab, none);
    rig.tap(Key::A, Modifiers::CTRL);
    rig.run(300);

    rig.key(Key::Z, none, true);
    rig.run(1000);
    rig.random();
    rig.run(1500);
    rig.key(Key::Z, none, false);
    rig.run(1000);
    assert!(rig.kept().is_empty(), "the phrase may go on");

    let hold = rig.app.session.arpeggio_hold_rect().expect("the checkbox");
    rig.click(hold.center());
    rig.tap(Key::Z, none);
    rig.run(1500);
    rig.random();
    rig.run(1500);
    assert_eq!(rig.kept().len(), 1, "the first held note ends the phrase");
    rig.tap(Key::X, none);
    rig.run(1500);
    assert_eq!(rig.kept().len(), 2, "the next chord ends the one held");
    rig.tap(Key::Escape, none);
    rig.run(500);
    assert_eq!(rig.kept().len(), 3, "Esc ends it");
    rig.run(500);
    rig.tap(Key::Z, none);
    rig.run(400);
    // The window closes while the arpeggio plays.
    rig.app.on_exit(None);

    let kept = rig.kept();
    println!("{kept:?}");
    assert_eq!(kept.len(), 4);
    assert!(kept[0].len() >= 20, "{} notes", kept[0].len());
    assert_eq!([kept[1].len(), kept[2].len()], [6, 6]);
    assert!((3..=5).contains(&kept[3].len()), "{} notes", kept[3].len());
    for (entry, lap) in kept.iter().zip([Z, Z, X, Z]) {
        assert_lap(entry, &lap);
    }
}
