//! Surge XT missing at startup and there later, in the whole app but its window. winget never
//! runs: the variable that leads to the plugin points elsewhere meanwhile.
use super::{tests::Rig, *};
use audio_plugin_keyboard::{
    engine::probe, i18n, keyboard::Session, native_library, workspace::Container,
};
use eframe::egui::Key;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const COMMON: &str = "CommonProgramFiles";
const MISSING: &str = "Default instrument missing";

/// Hides Surge XT from this process until dropped.
struct Hidden(OsString);

impl Hidden {
    fn new(empty: &Path) -> Self {
        let real = std::env::var_os(COMMON).unwrap();
        // SAFETY: Windows guards its environment block; nothing else reads it unguarded.
        unsafe { std::env::set_var(COMMON, empty) };
        Self(real)
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe { std::env::set_var(COMMON, &self.0) };
    }
}

fn run_until(rig: &mut Rig, what: &str, done: impl Fn(&mut Keyboard) -> bool) {
    let started = Instant::now();
    while !done(&mut rig.app) {
        assert!(started.elapsed() < Duration::from_secs(120), "{what}");
        let before = rig.app.install.reread;
        rig.frame(vec![]);
        if before && !rig.app.install.reread {
            assert!(rig.app.catalog.get().is_none(), "the old catalog is kept");
            assert!(!rig.app.random.preparing(), "two states prepared at once");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("{what}: {:.1?}", started.elapsed());
}

/// The largest sample the callbacks reported in `text` of the probe file.
fn peak(text: &str) -> f32 {
    let peaks = text.lines().filter_map(|line| {
        let mut words = line.split(' ');
        (words.next() == Some("peak")).then(|| words.nth(1).unwrap().parse::<f32>().unwrap())
    });
    peaks.fold(0.0, f32::max)
}

fn container(name: &str, drums: bool) -> Container {
    Container {
        name: name.into(),
        drums,
        patch: Settings::default(),
        kit: None,
        voicing: None,
        loop_events: vec![],
    }
}

#[test]
#[ignore = "requires Surge XT, cmrt's patch catalog and the default audio output; emits audio; run it alone"]
fn the_containers_play_after_the_installation_without_a_restart() {
    // The bin's tests see the library without its test catalog; `main` would choose.
    let _ = i18n::initialize(&["--lang".into(), "ja".into()]);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let _library = native_library::load_at(&root.join("target/native-test")).unwrap();
    let dir = root.join("target/unit-test/install-app");
    let empty: PathBuf = dir.join("no-plugins");
    std::fs::create_dir_all(&empty).unwrap();
    let heard = dir.join("probe.txt");
    // SAFETY: as in `Hidden::new`.
    unsafe { std::env::set_var(probe::ENV, &heard) };

    let hidden = Hidden::new(&empty);
    let mut session = Session::new(|_| false);
    let containers = vec![container("Init Saw", false), container("Drums", true)];
    session.restore(Some(containers), None);
    let mut rig = Rig::new(Keyboard::start(session, dir.clone()));
    assert!(rig.app.lanes[0] == Lane::Failed);
    assert!(rig.app.install.installer.dialog_open());
    run_until(&mut rig, "the old catalog", |app| {
        app.catalog.get().is_some() && app.lanes.iter().all(|l| *l == Lane::Failed)
    });
    rig.key(Key::Escape, true);
    rig.key(Key::Escape, false);
    assert!(rig.shows(MISSING), "{:?}", rig.texts);
    rig.app.offer_surge();
    rig.frame(vec![]);
    assert!(rig.app.install.installer.dialog_open());

    drop(hidden);
    rig.app.surge_installed();
    run_until(&mut rig, "Init Saw opens", |app| {
        matches!(app.lanes[0], Lane::Open(_)) && !app.install.installer.dialog_open()
    });
    rig.frame(vec![]);
    assert!(rig.shows("Rnd"), "{:?}", rig.texts);
    assert!(!rig.shows(MISSING), "{:?}", rig.texts);

    let quiet = std::fs::read_to_string(&heard).unwrap().len();
    rig.key(Key::Z, true);
    let until = Instant::now() + Duration::from_millis(500);
    run_until(&mut rig, "a note", |_| Instant::now() >= until);
    rig.key(Key::Z, false);
    let text = std::fs::read_to_string(&heard).unwrap();
    let (before, during) = (peak(&text[..quiet]), peak(&text[quiet..]));
    println!("peak {before} before the key, {during} with it");
    assert_eq!(before, 0.0);
    assert!(during > 0.0);

    run_until(&mut rig, "the new catalog", |app| {
        !app.install.reread && app.catalog.get().is_some()
    });
    let Some(Ok(loaded)) = rig.app.catalog.get() else {
        panic!("no catalog");
    };
    assert!(loaded.plugins.iter().any(|id| id == SURGE_ID));
    run_until(&mut rig, "the drum rows", |app| {
        matches!(app.lanes[1], Lane::Drums(_))
    });
    run_until(&mut rig, "the spare chains", Keyboard::settled);
    rig.frame(vec![]);
    assert!(!rig.shows(MISSING), "{:?}", rig.texts);
    drop(rig);

    // The next launch. It is not a test of its own: the host serves only the first thread
    // that opened a plugin.
    let mut rig = Rig::new(Keyboard::start(Session::new(|_| false), dir));
    assert!(matches!(rig.app.lanes[0], Lane::Open(_)));
    assert!(!rig.app.install.installer.dialog_open());
    rig.frame(vec![]);
    assert!(rig.shows("Rnd"), "{:?}", rig.texts);
    println!("the next launch opens no dialog");
}
