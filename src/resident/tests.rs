use super::*;
use crate::host::PluginKey;
use crate::resident_ipc::{Receiver, SharedState, StateRef};
use std::time::{Duration, Instant};

/// The test connects as the player itself.
fn no_process(_: &Path, _: &str) -> std::io::Result<Option<Child>> {
    Ok(None)
}

/// The test's end of the link, as a resident player sees it.
pub(crate) struct Player {
    pub sender: Sender,
    pub receiver: Receiver,
}

/// Starts a link for `target` and connects to it as the player; the link has asked for
/// `target` once this returns.
pub(crate) fn connected(target: Open) -> (Link, Player) {
    let mut link = Link::start(Path::new("unused"), no_process, target).unwrap();
    let (sender, receiver) = resident_ipc::connect(&link.name).unwrap();
    let ctx = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(5);
    while link.sender.is_none() {
        assert!(Instant::now() < deadline, "the link never saw the player");
        assert_eq!(
            link.poll(&ctx, |_, _, _| panic!("nothing selected")),
            Polled::Nothing
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut player = Player { sender, receiver };
    assert_eq!(player.receive(), ToPlayer::Open(target));
    (link, player)
}

impl Player {
    pub fn receive(&mut self) -> ToPlayer {
        self.receiver.receive().unwrap().expect("the link closed")
    }

    /// Offers `state` for `target`; keep the returned share until the answer.
    pub fn select(&mut self, target: Open, plugin: PluginKey, state: &[u8]) -> SharedState {
        self.select_kit(target, plugin, state, None)
    }

    /// Offers `state` with `kit`, as the kit browser does.
    pub fn select_kit(
        &mut self,
        target: Open,
        plugin: PluginKey,
        state: &[u8],
        kit: Option<Kit>,
    ) -> SharedState {
        let shared = self.sender.share(state).unwrap();
        let selected = Selected {
            kit,
            reference: None,
            target,
            plugin,
            preset_name: Some("Bass 1".into()),
            state: StateRef {
                name: shared.reference.name.clone(),
                len: shared.reference.len,
            },
        };
        self.sender.send(&ToEditor::Selected(selected)).unwrap();
        shared
    }
}

/// Polls until `apply` has run once; returns what it was given.
pub(crate) fn applied(
    link: &mut Link,
    mut apply: impl FnMut(Open, PluginState, Option<Kit>) -> Result<(), String>,
) -> (Open, PluginState, Option<Kit>) {
    let ctx = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut seen = None;
    while seen.is_none() {
        assert!(Instant::now() < deadline, "no selection arrived");
        link.poll(&ctx, |target, slot, kit| {
            seen = Some((target, slot.clone(), kit.clone()));
            apply(target, slot, kit)
        });
        std::thread::sleep(Duration::from_millis(5));
    }
    seen.unwrap()
}

pub(crate) fn plugin() -> PluginKey {
    PluginKey {
        format: "CLAP".into(),
        id: "org.surge-synth-team.surge-xt".into(),
        name: "Surge XT".into(),
        vendor: "Surge Synth Team".into(),
        bundle_path: "unused.clap".into(),
    }
}

#[test]
fn a_selection_for_the_asked_browser_is_applied_and_answered() {
    let target = Open::Patch { track: 1 };
    let (mut link, mut player) = connected(target);
    let _shared = player.select(target, plugin(), b"state bytes");
    let (to, slot, kit) = applied(&mut link, |_, _, _| Ok(()));
    assert_eq!(kit, None);
    assert_eq!(to, target);
    assert_eq!(slot.state, b"state bytes");
    assert_eq!(slot.preset_name.as_deref(), Some("Bass 1"));
    assert_eq!(slot.plugin, plugin());
    assert_eq!(player.receive(), ToPlayer::Applied(Ok(())));
}

/// Refused without applying: the answer the link gives for `kit` on `target`.
fn refused(target: Open, kit: Option<Kit>) -> String {
    let (mut link, mut player) = connected(target);
    let _shared = player.select_kit(target, plugin(), b"x", kit);
    let ctx = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(1);
    while Instant::now() < deadline {
        link.poll(&ctx, |_, _, _| panic!("applied"));
        std::thread::sleep(Duration::from_millis(5));
    }
    let ToPlayer::Applied(Err(error)) = player.receive() else {
        panic!("not refused");
    };
    error
}

#[test]
fn only_a_kit_browsers_selection_comes_with_a_kit() {
    let kit = crate::workspace::tests::kit();
    let browser = Open::Kit {
        track: 0,
        layer: Some(1),
        song: 0,
        request: 1,
    };
    let (mut link, mut player) = connected(browser);
    let _shared = player.select_kit(browser, plugin(), b"kit state", Some(kit.clone()));
    let (to, slot, chosen) = applied(&mut link, |_, _, _| Ok(()));
    assert_eq!(
        (to, slot.state, chosen),
        (browser, b"kit state".to_vec(), Some(kit.clone()))
    );
    assert_eq!(player.receive(), ToPlayer::Applied(Ok(())));
    let patch = Open::Patch { track: 0 };
    assert_eq!(refused(patch, Some(kit)), "Unexpected kit metadata");
    assert_eq!(refused(browser, None), "Kit metadata is missing");
}

#[test]
fn a_failed_apply_is_the_answer() {
    let target = Open::Effect {
        track: 0,
        slot: None,
    };
    let (mut link, mut player) = connected(target);
    let _shared = player.select(target, plugin(), b"x");
    applied(&mut link, |_, _, _| Err("cannot".into()));
    assert_eq!(player.receive(), ToPlayer::Applied(Err("cannot".into())));
}

#[test]
fn a_selection_for_an_earlier_browser_is_refused_without_applying() {
    let first = Open::Patch { track: 0 };
    let (mut link, mut player) = connected(first);
    let second = Open::Patch { track: 1 };
    link.show(second).unwrap();
    assert_eq!(player.receive(), ToPlayer::Open(second));
    let _shared = player.select(first, plugin(), b"x");
    let ctx = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(1);
    while Instant::now() < deadline {
        link.poll(&ctx, |_, _, _| panic!("a stale selection was applied"));
        std::thread::sleep(Duration::from_millis(5));
    }
    let ToPlayer::Applied(Err(error)) = player.receive() else {
        panic!("not refused");
    };
    assert!(error.contains("選択先が変わった"), "{error}");
}

#[test]
fn a_browser_for_an_effect_that_changed_places_is_refused_until_asked_for_again() {
    let target = Open::Effect {
        track: 0,
        slot: Some(1),
    };
    let (mut link, mut player) = connected(target);
    link.effects_moved(1);
    let shared = player.select(target, plugin(), b"x");
    applied(&mut link, |_, _, _| Ok(()));
    assert_eq!(player.receive(), ToPlayer::Applied(Ok(())));
    drop(shared);
    link.effects_moved(0);
    let shared = player.select(target, plugin(), b"x");
    let ctx = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(1);
    while Instant::now() < deadline {
        link.poll(&ctx, |_, _, _| panic!("applied to another effect"));
        std::thread::sleep(Duration::from_millis(5));
    }
    let ToPlayer::Applied(Err(error)) = player.receive() else {
        panic!("not refused");
    };
    assert!(error.contains("選択先が変わった"), "{error}");
    drop(shared);
    link.show(target).unwrap();
    assert_eq!(player.receive(), ToPlayer::Open(target));
    let _shared = player.select(target, plugin(), b"x");
    applied(&mut link, |_, _, _| Ok(()));
}

#[test]
fn a_closed_browser_and_a_gone_player_are_told() {
    let target = Open::Patch { track: 0 };
    let (mut link, mut player) = connected(target);
    let ctx = egui::Context::default();
    player
        .sender
        .send(&ToEditor::BrowserClosed { target })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut polled = Polled::Nothing;
    while polled == Polled::Nothing && Instant::now() < deadline {
        polled = link.poll(&ctx, |_, _, _| panic!("nothing selected"));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(polled, Polled::BrowserClosed);
    drop(player);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match link.poll(&ctx, |_, _, _| panic!("nothing selected")) {
            Polled::Closed(message) => {
                assert_eq!(message, "cat-plugin-player closed");
                break;
            }
            _ => assert!(Instant::now() < deadline, "the closed pipe went unnoticed"),
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_player_is_found_beside_the_exe_or_in_the_sibling_release_build() {
    let root = std::env::temp_dir().join(format!("apk-resolve-{}", std::process::id()));
    let exe = root.join("audio-plugin-keyboard/target/release/audio-plugin-keyboard.exe");
    let sibling = root.join("cat-plugin-player/target/release/cat-plugin-player.exe");
    std::fs::create_dir_all(sibling.parent().unwrap()).unwrap();
    std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
    assert!(resolve(&exe, None).is_err());
    std::fs::write(&sibling, b"").unwrap();
    assert_eq!(resolve(&exe, None).unwrap(), sibling);
    let beside = exe.with_file_name("cat-plugin-player.exe");
    std::fs::write(&beside, b"").unwrap();
    assert_eq!(resolve(&exe, None).unwrap(), beside);
    std::fs::remove_file(&beside).unwrap();
    std::fs::remove_file(&sibling).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}

#[cfg(test)]
mod native_tests;
