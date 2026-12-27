//! Space pressed in the whole app but its window, with the real catalog and instruments.
use super::*;
use audio_plugin_keyboard::{keyboard::Session, native_library};
use cmrt_patches::PatchRole;
use eframe::egui::{Event, Key, Modifiers};
use std::sync::mpsc;

struct App {
    keyboard: Keyboard,
    ctx: egui::Context,
    /// When egui wants the next frame, as the window would hear it.
    repaints: mpsc::Receiver<Instant>,
}

impl App {
    fn start() -> Self {
        // The bin's tests see the library without its test catalog; `main` would choose.
        let _ = i18n::initialize(&["--lang".into(), "ja".into()]);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/unit-test/random");
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let (wanted, repaints) = mpsc::channel();
        ctx.set_request_repaint_callback(move |info| {
            let _ = wanted.send(Instant::now() + info.delay.min(Duration::from_secs(60)));
        });
        Self {
            keyboard: Keyboard::start(Session::new(|_| false), dir),
            ctx,
            repaints,
        }
    }

    /// One frame; returns the texts it draws.
    fn frame(&mut self, events: Vec<Event>) -> Vec<String> {
        let input = egui::RawInput {
            events,
            focused: true,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            ..Default::default()
        };
        let keyboard = &mut self.keyboard;
        let mut output = self.ctx.run_ui(input, |ui| keyboard.frame(ui));
        output.textures_delta.clear();
        let texts = output.shapes.iter().filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        });
        texts.collect()
    }

    fn tap(&mut self, key: Key) -> Vec<String> {
        self.tap_with(key, Modifiers::NONE)
    }

    fn tap_with(&mut self, key: Key, modifiers: Modifiers) -> Vec<String> {
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.frame(vec![event(true), event(false)])
    }

    /// The next frame when egui asks for it.
    fn next(&mut self) -> Vec<String> {
        let mut at = self
            .repaints
            .recv_timeout(Duration::from_secs(30))
            .expect("nothing asks for another frame");
        while let Ok(sooner) = self
            .repaints
            .recv_timeout(at.saturating_duration_since(Instant::now()))
        {
            at = at.min(sooner);
        }
        self.frame(vec![])
    }

    /// Frames until no instrument is left to open; the longest one.
    fn settle(&mut self) -> Duration {
        let mut longest = Duration::ZERO;
        while !self.keyboard.settled() {
            let frame = Instant::now();
            self.frame(vec![]);
            longest = longest.max(frame.elapsed());
            std::thread::sleep(Duration::from_millis(5));
        }
        longest
    }

    fn preset(&self) -> Option<String> {
        let instrument = self.keyboard.session.patch(0).instrument.as_ref()?;
        instrument.preset_name.clone()
    }

    /// Taps Space and draws until the patch has changed; the overlays drawn meanwhile.
    fn random(&mut self) -> Vec<String> {
        let before = self.preset();
        let mut seen = vec![];
        let mut shown = self.tap(Key::Space);
        loop {
            for text in shown.into_iter().filter(|t| t.ends_with('…')) {
                if seen.last() != Some(&text) {
                    seen.push(text);
                }
            }
            let random = &self.keyboard.random;
            assert!(
                random.spare.is_none() || random.next.is_none(),
                "two workers"
            );
            if self.preset() != before {
                return seen;
            }
            let pending =
                self.keyboard.random.asked.is_some() || self.keyboard.random.next.is_some();
            if !pending {
                panic!("the patch did not play: {:?}", self.frame(vec![]));
            }
            shown = self.next();
        }
    }

    fn spares(&mut self) -> (usize, usize) {
        let Some(Ok(loaded)) = self.keyboard.catalog.get() else {
            return (0, usize::MAX);
        };
        let engine = self.keyboard.engine.as_ref().unwrap();
        let current = self.keyboard.session.patch(0);
        let ready = loaded
            .plugins
            .iter()
            .filter(|id| ready(engine, current, id));
        (ready.count(), loaded.plugins.len())
    }
}

#[test]
#[ignore = "requires cmrt's patch catalog, its instruments and the default audio output; silent"]
fn space_shows_what_it_waits_for_until_the_spares_make_it_quick() {
    let cache = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/native-test");
    let _library = native_library::load_at(&cache).unwrap();
    let mut app = App::start();
    app.frame(vec![]);
    while app.keyboard.session.random_choice() != Choice::Chord {
        app.tap(Key::Tab);
    }
    let at = Instant::now();
    let seen = app.random();
    println!("before the catalog: {:.0?}, {seen:?}", at.elapsed());
    assert!(seen[0].contains("一覧"), "{seen:?}");

    // Asked while a spare is being prepared, the patch waits for that worker.
    while app.keyboard.random.spare.is_none() {
        app.frame(vec![]);
    }
    app.random();

    let at = Instant::now();
    let longest = app.settle();
    assert_eq!(app.spares().0, app.spares().1);
    println!(
        "{} instruments ready after {:.1?}, one frame up to {longest:.0?}",
        app.spares().0,
        at.elapsed()
    );
    // Settled, no frame keeps a key waiting.
    for _ in 0..100 {
        let frame = Instant::now();
        app.frame(vec![]);
        assert!(frame.elapsed() < Duration::from_millis(100));
        assert!(app.keyboard.settled());
        std::thread::sleep(Duration::from_millis(5));
    }

    let mut times = vec![];
    for _ in 0..40 {
        let at = Instant::now();
        let seen = app.random();
        let elapsed = at.elapsed();
        let preset = app.preset().unwrap();
        assert!(
            seen.iter().all(|t| !t.contains("起動")),
            "{preset}: {seen:?}"
        );
        let Some(Ok(loaded)) = app.keyboard.catalog.get() else {
            panic!("no catalog");
        };
        let chosen = loaded.candidates.iter().find(|c| c.display == preset);
        assert_eq!(chosen.unwrap().role, PatchRole::Chord, "{preset}");
        times.push((elapsed, preset, seen));
        for _ in 0..3 {
            app.frame(vec![]);
            std::thread::sleep(Duration::from_millis(16));
        }
        let shown = app.frame(vec![]);
        assert!(shown.iter().all(|t| !t.ends_with('…')), "{shown:?}");
        assert_eq!(app.spares().0, app.spares().1);
    }
    times.sort();
    println!("median {:.0?}", times[times.len() / 2].0);
    for (elapsed, preset, seen) in times.iter().rev().take(5) {
        println!("{elapsed:.0?} {preset} {seen:?}");
    }

    // A new Drum container, made in the Full view, opens its rows before the app settles again.
    let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
    app.tap_with(Key::P, ctrl_shift);
    app.frame(vec![Event::Text("full".into())]);
    app.tap(Key::Enter);
    app.frame(vec![]);
    app.settle();
    app.tap_with(Key::N, ctrl_shift);
    app.tap(Key::ArrowDown);
    app.tap(Key::Enter);
    assert_eq!(app.keyboard.session.containers(), 2);
    assert!(!app.keyboard.settled());
    let at = Instant::now();
    let longest = app.settle();
    println!(
        "drum rows open after {:.1?}, one frame up to {longest:.0?}",
        at.elapsed()
    );
    assert!(matches!(app.keyboard.lanes[1], Lane::Drums(1)));
}
