//! Opens chains, keeping in memory the plugins that crash the process when they are unloaded.
use crate::{chain::Chain, chain_settings::Settings};

/// Niner's instances each leave a thread that runs until the process ends: it crashes in
/// unloaded code once the last instance is gone.
const NEVER_UNLOADED: [&str; 1] = ["com.hyperfocusdsp.niner"];

/// `Chain::open`, for every chain of the app.
pub fn open_chain(rate: u32, settings: &Settings) -> Result<Chain, String> {
    if let Some(slot) = &settings.instrument
        && NEVER_UNLOADED.contains(&slot.plugin.id.as_str())
    {
        // SAFETY: the host loads the same module right after, running the same initialization.
        let module = unsafe { libloading::Library::new(&slot.plugin.bundle_path) }
            .map_err(|error| format!("{}: {error}", slot.plugin.bundle_path))?;
        std::mem::forget(module);
    }
    Chain::open(rate, settings)
}
