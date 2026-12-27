//! Resuming: what the keyboard saves reads back as the same session, and unreadable files
//! start it as new.
use super::*;
use crate::keyboard::phrase::Looper;
use crate::{
    recording::{Velocity, drums},
    workspace::{self, tests::scratch},
};
use std::path::Path;

fn create_drums(ctx: &egui::Context, s: &mut Session) {
    run(
        ctx,
        s,
        tap(Key::N, Modifiers::CTRL | Modifiers::SHIFT).to_vec(),
        true,
    );
    run(ctx, s, tap(Key::ArrowDown, Modifiers::NONE).to_vec(), true);
    run(ctx, s, tap(Key::Enter, Modifiers::NONE).to_vec(), true);
}

/// A session restored from what is saved in `dir`, as the app starts.
fn resumed(dir: &Path) -> Session {
    let mut s = Session::new(|_| false);
    s.restore(
        workspace::read_containers(&workspace::containers_path(dir)),
        workspace::read_json(&workspace::status_path(dir)),
    );
    s
}

#[test]
fn a_saved_session_resumes_the_same() {
    let dir = scratch("resume-same");
    let (ctx, mut s) = open();
    // Container 0 plays triads; the drum container is selected, with its own settings.
    run(&ctx, &mut s, tap(Key::Tab, Modifiers::NONE).to_vec(), true);
    create_drums(&ctx, &mut s);
    run(&ctx, &mut s, tap(Key::V, Modifiers::CTRL).to_vec(), true);
    run(&ctx, &mut s, tap(Key::R, Modifiers::CTRL).to_vec(), true);
    Autosave::new(dir.clone()).follow(&mut s, true);

    let mut r = resumed(&dir);
    assert_eq!(r.status(), s.status());
    assert_eq!(r.saved_containers(), s.saved_containers());
    assert_eq!(r.containers(), 2);
    assert_eq!(r.selected(), 1);
    assert!(r.settings().drums);
    assert_eq!(r.settings().velocity, Velocity::Fixed(100));
    // The drum container plays its kick, and container 0 its triads.
    let ctx = egui::Context::default();
    run(&ctx, &mut r, vec![], true);
    run(&ctx, &mut r, tap(Key::Z, Modifiers::NONE).to_vec(), true);
    assert_eq!(
        r.take_words(),
        [
            (1, word(drums::NOTES[0], 100)),
            (1, word(drums::NOTES[0], 0))
        ]
    );
    run(
        &ctx,
        &mut r,
        tap(Key::ArrowLeft, Modifiers::NONE).to_vec(),
        true,
    );
    assert_eq!(r.settings().mode, Mode::Triad);
    assert!(!r.settings().drums);
}

#[test]
fn a_velocity_dragged_on_the_bar_resumes() {
    let dir = scratch("resume-velocity");
    let (_, mut s) = open();
    s.settings_mut().velocity = Velocity::Fixed(89);
    Autosave::new(dir.clone()).follow(&mut s, true);
    assert_eq!(resumed(&dir).settings().velocity, Velocity::Fixed(89));
}

#[test]
fn unreadable_files_start_a_new_session() {
    let dir = scratch("resume-unreadable");
    std::fs::write(workspace::containers_path(&dir), b"MThd broken").unwrap();
    std::fs::write(workspace::status_path(&dir), b"{\"selected\": 1}").unwrap();
    let r = resumed(&dir);
    let new = resumed(&scratch("resume-nothing"));
    assert_eq!(r.status(), new.status());
    assert_eq!(r.saved_containers(), new.saved_containers());
    assert_eq!(r.containers(), 1);
    assert_eq!(r.sound().name, "Init Saw");
    assert_eq!(
        r.dock.panes(),
        DEFAULT,
        "the piano starts closed with a new keyboard"
    );
}

#[test]
fn each_file_is_read_on_its_own() {
    let dir = scratch("resume-apart");
    let (ctx, mut s) = open();
    create_drums(&ctx, &mut s);
    Autosave::new(dir.clone()).follow(&mut s, true);
    // Without the containers, the selected index past the one new container falls back to it,
    // and the settings are kept.
    std::fs::write(workspace::containers_path(&dir), b"broken").unwrap();
    let r = resumed(&dir);
    assert_eq!(r.containers(), 1);
    assert_eq!(r.selected(), 0);
    assert!(!r.settings().drums, "the drum flag follows the container");
    assert_eq!(r.settings().velocity, s.settings().velocity);
}

#[test]
fn only_a_change_is_written() {
    let dir = scratch("resume-changes");
    let (ctx, mut s) = open();
    let mut autosave = Autosave::new(dir.clone());
    autosave.follow(&mut s, true);
    let status = workspace::status_path(&dir);
    let containers = workspace::containers_path(&dir);
    std::fs::remove_file(&status).unwrap();
    std::fs::remove_file(&containers).unwrap();
    autosave.follow(&mut s, true);
    assert!(!status.exists() && !containers.exists(), "nothing changed");
    // A new pad base changes the status and the selected container's voicing.
    run(
        &ctx,
        &mut s,
        tap(Key::ArrowUp, Modifiers::NONE).to_vec(),
        true,
    );
    autosave.follow(&mut s, true);
    assert!(status.exists() && containers.exists());
}

#[test]
fn the_loops_and_the_phrase_loop_switch_resume_waiting_for_a_key() {
    let dir = scratch("resume-loop");
    let (ctx, mut s) = open();
    run(&ctx, &mut s, tap(Key::E, Modifiers::CTRL).to_vec(), true);
    run(&ctx, &mut s, vec![press(Key::Z)], true);
    s.clock = s
        .clock
        .checked_sub(std::time::Duration::from_millis(2100))
        .unwrap();
    run(&ctx, &mut s, vec![release(Key::Z)], true);
    assert!(s.looping());
    Autosave::new(dir.clone()).follow(&mut s, true);

    let r = resumed(&dir);
    assert_eq!(r.status(), s.status());
    assert_eq!(r.saved_containers(), s.saved_containers());
    assert!(!r.sound().loop_events.is_empty());
    assert!(r.phrase_loop);
    // As the editor's keyboard opens: the switch is on, the Loop waits for a key.
    assert!(matches!(r.sound().looper, Looper::Waiting));
    // A new session's switch is off.
    let new = resumed(&scratch("resume-loop-nothing"));
    assert!(matches!(new.sound().looper, Looper::Off));
}

#[test]
#[ignore = "requires AUDIO_PLUGIN_KEYBOARD_STATUS naming a status.json"]
fn the_named_status_file_reads_as_this_status() {
    let path = std::env::var_os("AUDIO_PLUGIN_KEYBOARD_STATUS").expect("the variable");
    let status: Option<Status> = workspace::read_json(Path::new(&path));
    assert!(status.is_some(), "{path:?} does not read");
}
