//! A new Drum Kit container plays the player's default kit: the player names the kit and makes
//! its state, each as a windowless run answering one request, on a worker.
use crate::{
    chain_settings::PluginState, drum_kit::Kit, i18n, patch_reference::PatchReference, resident,
};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
};

/// Larger states are refused, as the editor refuses them.
const MAX_STATE: usize = 16 * 1024 * 1024;

/// The player without a window, in the Surge XT data home of a child.
fn headless(player: &Path, flag: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(player);
    crate::surge_data_home::restore_for_child(&mut command);
    command
        .arg(flag)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    command
}

fn failed(output: &std::process::Output) -> Option<String> {
    (!output.status.success()).then(|| String::from_utf8_lossy(&output.stderr).into_owned())
}

/// The player's default kit and the instrument slot playing it. Takes seconds: call it on a
/// worker.
pub fn load(player: &Path) -> Result<(PluginState, Kit), String> {
    let output = headless(player, "--default-drum-kit")
        .output()
        .map_err(|e| i18n::with_error("error_player_start", e))?;
    if let Some(error) = failed(&output) {
        return Err(error);
    }
    let (reference, kit): (PatchReference, Kit) =
        serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    reference.validate()?;
    kit.validate()?;
    let mut child = headless(player, "--restore-state")
        .spawn()
        .map_err(|e| i18n::with_error("error_player_start", e))?;
    let request = serde_json::to_vec(&reference).map_err(|e| e.to_string())?;
    let sent = child
        .stdin
        .take()
        .ok_or_else(|| i18n::t("error_player_stdin"))?
        .write_all(&request);
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    sent.map_err(|e| e.to_string())?;
    if let Some(error) = failed(&output) {
        return Err(i18n::with_error("error_player_restore", error));
    }
    if output.stdout.is_empty() || output.stdout.len() > MAX_STATE {
        return Err(i18n::t("error_player_state_size").into());
    }
    let slot = PluginState {
        plugin: reference.plugin.clone(),
        preset_name: Some(reference.display.clone()),
        reference: Some(reference),
        state: output.stdout,
        bypass: false,
    };
    Ok((slot, kit))
}

/// The default kit being loaded for a new container.
pub struct Creation {
    result: Receiver<Result<(PluginState, Kit), String>>,
}

impl Creation {
    /// Runs `load` on a worker; `done` runs on the worker when it has.
    pub fn start(
        load: impl FnOnce() -> Result<(PluginState, Kit), String> + Send + 'static,
        done: impl FnOnce() + Send + 'static,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(load());
            done();
        });
        Self { result: rx }
    }

    /// Loads the default kit with the player found from this executable.
    pub fn from_player(done: impl FnOnce() + Send + 'static) -> Self {
        let player = resident::resolve(
            &std::env::current_exe().unwrap_or_default(),
            std::env::var_os("PATH"),
        );
        Self::start(move || load(&player?), done)
    }

    /// The kit once the worker is done.
    pub fn poll(&self) -> Option<Result<(PluginState, Kit), String>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("default kit worker disconnected".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires CAT_PLUGIN_PLAYER naming a built cat-plugin-player and its default kit"]
    fn the_players_default_kit_comes_with_a_state() {
        let player = std::path::PathBuf::from(std::env::var_os("CAT_PLUGIN_PLAYER").unwrap());
        let started = std::time::Instant::now();
        let (slot, kit) = load(&player).unwrap();
        println!(
            "{} with {} notes, state {} bytes, {:.1} s",
            slot.preset_name.as_deref().unwrap_or_default(),
            kit.notes.len(),
            slot.state.len(),
            started.elapsed().as_secs_f64()
        );
        assert!(!slot.state.is_empty());
        assert_eq!(kit.layer, 1);
        kit.validate().unwrap();
        assert!(slot.reference.is_some());
    }
}
