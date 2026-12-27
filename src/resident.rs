//! The keyboard's one resident cat-plugin-player: started by the first browser request, then
//! only asked to show a browser. Dropping the link closes the pipes, which ends the player.
use crate::chain_settings::PluginState;
use crate::drum_kit::Kit;
use crate::i18n;
use crate::resident_ipc::{self, Listener, Open, Selected, Sender, ToEditor, ToPlayer};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
};

/// Starts a player that connects to the link `name`; `None` when there is no process to
/// watch.
pub type Launch = fn(executable: &Path, name: &str) -> std::io::Result<Option<Child>>;

pub struct Link {
    name: String,
    events: mpsc::Receiver<Event>,
    context: Arc<Mutex<Option<egui::Context>>>,
    child: Option<Child>,
    /// `None` until the player has connected.
    sender: Option<Sender>,
    /// The browser asked for last; a selection for another one is refused.
    target: Open,
    /// The effect `target` names is in another place now, so its selections are refused.
    moved: bool,
}

enum Event {
    Connected(Sender),
    Selected(Box<Selected>),
    BrowserClosed,
    Closed(Option<String>),
}

/// What a poll saw besides the selections it answered.
#[derive(Debug, PartialEq)]
pub enum Polled {
    Nothing,
    /// The browser went away; the keys belong to the keyboard again.
    BrowserClosed,
    /// The player has gone, with the error shown for it.
    Closed(String),
}

/// The player beside this executable, beside the sibling repo's release build, or on `PATH`.
pub fn resolve(executable: &Path, path: Option<std::ffi::OsString>) -> Result<PathBuf, String> {
    let beside = executable
        .parent()
        .map(|parent| parent.join("cat-plugin-player.exe"));
    let found = beside
        .into_iter()
        .chain(sibling_release(executable))
        .chain(
            path.iter()
                .flat_map(std::env::split_paths)
                .map(|directory| directory.join("cat-plugin-player.exe")),
        )
        .find(|candidate| candidate.is_file());
    found.ok_or_else(|| {
        "cat-plugin-player is not installed. Build the sibling cat-plugin-player repo in release mode, place its executable beside this one, or add it to PATH.".into()
    })
}

fn sibling_release(executable: &Path) -> Option<PathBuf> {
    let profile = executable.parent()?;
    if !matches!(profile.file_name()?.to_str()?, "debug" | "release") {
        return None;
    }
    let target = profile.parent()?;
    if target.file_name()? != "target" {
        return None;
    }
    Some(
        target
            .parent()?
            .parent()?
            .join("cat-plugin-player/target/release/cat-plugin-player.exe"),
    )
}

/// Runs the player hidden until it shows a browser, in the Surge XT data home of a child.
pub fn spawn(executable: &Path, name: &str) -> std::io::Result<Option<Child>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(executable);
    crate::surge_data_home::restore_for_child(&mut command);
    command
        .arg("--resident")
        .arg(name)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(Some)
}

/// Reads the player's lines; `accept` and `receive` block, so this runs off the GUI thread.
fn read(
    listener: Listener,
    deliver: mpsc::Sender<Event>,
    repaint: Arc<Mutex<Option<egui::Context>>>,
) {
    let send = |event| {
        let sent = deliver.send(event).is_ok();
        if let Some(context) = repaint.lock().unwrap().as_ref() {
            context.request_repaint();
        }
        sent
    };
    let mut receiver = match listener.accept() {
        Ok((sender, receiver)) => {
            if !send(Event::Connected(sender)) {
                return;
            }
            receiver
        }
        Err(error) => {
            send(Event::Closed(Some(error.to_string())));
            return;
        }
    };
    loop {
        let event = match receiver.receive::<ToEditor>() {
            Ok(Some(ToEditor::Selected(selected))) => Event::Selected(Box::new(selected)),
            Ok(Some(
                ToEditor::KitClosed { .. }
                | ToEditor::BrowserClosed { .. }
                | ToEditor::BrowserConfirmed { .. },
            )) => Event::BrowserClosed,
            // Pane labels and the cursor are the editor's memory; the keyboard keeps none.
            Ok(Some(ToEditor::Cursor { .. } | ToEditor::Panes { .. })) => continue,
            Ok(None) => Event::Closed(None),
            Err(error) => Event::Closed(Some(error.to_string())),
        };
        let closed = matches!(event, Event::Closed(_));
        if !send(event) || closed {
            return;
        }
    }
}

impl Link {
    /// Starts the player with `launch` and asks it for `target` once it connects.
    pub fn start(executable: &Path, launch: Launch, target: Open) -> Result<Self, String> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let name = format!(
            "audio-plugin-keyboard-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let listener =
            Listener::create(&name).map_err(|e| i18n::with_error("error_player_listen", e))?;
        let child =
            launch(executable, &name).map_err(|e| i18n::with_error("error_player_start", e))?;
        let (deliver, events) = mpsc::channel();
        let context = Arc::new(Mutex::new(None::<egui::Context>));
        let repaint = context.clone();
        std::thread::spawn(move || read(listener, deliver, repaint));
        Ok(Self {
            name,
            events,
            context,
            child,
            sender: None,
            target,
            moved: false,
        })
    }

    /// Brings the browser for `target` to the front; before the player connects, it is asked
    /// for on connection instead.
    pub fn show(&mut self, target: Open) -> Result<(), String> {
        self.target = target;
        self.moved = false;
        self.ask()
    }

    /// The effects of `container` changed places: a browser open for one of them by its place
    /// would replace another.
    pub fn effects_moved(&mut self, container: usize) {
        if let Open::Effect {
            track,
            slot: Some(_),
        } = self.target
        {
            self.moved |= track == container;
        }
    }

    fn ask(&mut self) -> Result<(), String> {
        match &mut self.sender {
            Some(sender) => sender
                .send(&ToPlayer::Open(self.target))
                .map_err(|e| i18n::with_error("error_player_connect", e)),
            None => Ok(()),
        }
    }

    /// A player that exits before connecting would leave `accept` waiting forever;
    /// connecting from here releases that thread.
    fn exited_early(&mut self) -> Option<String> {
        if self.sender.is_some() {
            return None;
        }
        let status = self.child.as_mut()?.try_wait().ok()??;
        drop(resident_ipc::connect(&self.name));
        Some(format!("exited before connecting ({status})"))
    }

    /// Answers each selection with what `apply` made of it, and tells what else happened.
    /// A kit browser's selection comes with its kit. `ctx` is repainted when the player
    /// writes.
    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        mut apply: impl FnMut(Open, PluginState, Option<Kit>) -> Result<(), String>,
    ) -> Polled {
        self.context
            .lock()
            .unwrap()
            .get_or_insert_with(|| ctx.clone());
        let mut polled = Polled::Nothing;
        loop {
            let event = match self.events.try_recv() {
                Ok(event) => event,
                Err(mpsc::TryRecvError::Empty) => {
                    return match self.exited_early() {
                        Some(error) => closed(Some(error)),
                        None => polled,
                    };
                }
                Err(mpsc::TryRecvError::Disconnected) => return closed(None),
            };
            match event {
                Event::Connected(sender) => {
                    self.sender = Some(sender);
                    if let Err(error) = self.ask() {
                        return closed(Some(error));
                    }
                }
                Event::Selected(selected) => {
                    let Selected {
                        kit,
                        reference,
                        target,
                        plugin,
                        preset_name,
                        state,
                    } = *selected;
                    let result = self.check(target, kit.is_some()).and_then(|()| {
                        let state = resident_ipc::read_state(&state)
                            .map_err(|e| i18n::with_error("error_plugin_state", e))?;
                        let slot = PluginState {
                            reference: reference.map(|r| *r),
                            plugin,
                            state,
                            preset_name,
                            bypass: false,
                        };
                        apply(target, slot, kit)
                    });
                    let Some(sender) = &mut self.sender else {
                        continue;
                    };
                    if let Err(error) = sender.send(&ToPlayer::Applied(result)) {
                        return closed(Some(i18n::with_error("error_player_reply", error)));
                    }
                }
                Event::BrowserClosed => polled = Polled::BrowserClosed,
                Event::Closed(error) => return closed(error),
            }
        }
    }

    /// The browser may have been asked for another container before this selection arrived;
    /// only a kit browser's selection comes with a kit.
    fn check(&self, target: Open, kit: bool) -> Result<(), String> {
        match (matches!(target, Open::Kit { .. }), kit) {
            (false, true) => return Err("Unexpected kit metadata".into()),
            (true, false) => return Err("Kit metadata is missing".into()),
            _ => {}
        }
        if target != self.target || self.moved {
            return Err(i18n::t("error_browser_moved").into());
        }
        Ok(())
    }
}

fn closed(error: Option<String>) -> Polled {
    Polled::Closed(match error {
        Some(error) => i18n::with_error("error_player_stopped", error),
        None => "cat-plugin-player closed".into(),
    })
}

#[cfg(test)]
pub(crate) mod tests;
