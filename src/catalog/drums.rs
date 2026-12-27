//! The drum container's rows: a Surge XT patch for each of Kick, Snare, Hi-Hat and
//! Percussion, classified by cmrt's four drum roles.
use super::Candidate;
use crate::{chain_settings::Settings, i18n, recording::drums::NAMES};
use cmrt_patches::{
    DrumPatchRole, PatchRoleIndex, PatchRoleInput,
    pitch_tracking::{
        PITCH_TRACKING_FILE, PitchTrackingTable, TrackingCandidate, pitched_percussion_indices,
    },
};

pub const SURGE_ID: &str = "org.surge-synth-team.surge-xt";

/// Patch each row starts with; a row without one, or whose patch is missing, takes its first.
const DEFAULTS: [Option<&str>; 4] = [
    None,
    Some("patches_3rdparty/Cybersoda/Drums/Short Snare.fxp"),
    Some("patches_3rdparty/Kinsey Dulcet/Percussion/Tasty Hats.fxp"),
    None,
];

/// The row of each Surge XT patch with a drum role. Percussion patches whose pitch follows
/// the note are left out, because the patch browser lists them under lead instead.
pub fn rows<'a>(
    surge: &[&'a Candidate],
    table: Option<&PitchTrackingTable>,
) -> Vec<(usize, &'a Candidate)> {
    let inputs: Vec<_> = surge
        .iter()
        .map(|c| PatchRoleInput {
            display: &c.display,
            normalized_display: &c.normalized_display,
            selector_category: c.selector_category.as_deref(),
            plugin: Some("Surge XT"),
        })
        .collect();
    let melodic = table.map_or_else(Vec::new, |table| {
        let candidates: Vec<_> = inputs
            .iter()
            .map(|&role| TrackingCandidate {
                group: (),
                plugin_id: Some(SURGE_ID),
                role,
            })
            .collect();
        pitched_percussion_indices(&candidates, table)
    });
    let index = PatchRoleIndex::build(inputs.iter().copied(), &[]);
    (0..surge.len())
        .filter(|i| melodic.binary_search(i).is_err())
        .filter_map(|i| {
            let role = index.drum_role_of(&surge[i].display)?;
            let row = DrumPatchRole::ALL.iter().position(|r| *r == role)?;
            Some((row, surge[i]))
        })
        .collect()
}

/// The patch each row plays: its default, or else the first by name.
pub fn defaults<'a>(rows: &[(usize, &'a Candidate)]) -> Result<[&'a Candidate; 4], String> {
    let mut chosen = [None; 4];
    for (row, slot) in chosen.iter_mut().enumerate() {
        let mut patches: Vec<_> = rows
            .iter()
            .filter(|(r, _)| *r == row)
            .map(|&(_, c)| c)
            .collect();
        patches.sort_by(|a, b| a.display.cmp(&b.display));
        *slot = patches
            .iter()
            .find(|c| Some(c.display.as_str()) == DEFAULTS[row])
            .or(patches.first())
            .copied();
        if slot.is_none() {
            return Err(i18n::render(
                "error_drum_row_missing",
                &[("row", NAMES[row].into())],
            ));
        }
    }
    Ok(chosen.map(Option::unwrap))
}

/// cmrt's cached table; without one every percussion patch stays on its row.
fn pitch_tracking() -> Option<PitchTrackingTable> {
    let cache = cmrt_tui_core::patch_catalog_cache::cache_file_path()?;
    let bytes = std::fs::read(cache.with_file_name(PITCH_TRACKING_FILE)).ok()?;
    PitchTrackingTable::parse(&bytes).ok()
}

/// The rows' instruments, Kick to Percussion, each prepared from its default patch.
pub fn kit(installed: &[Candidate]) -> Result<Vec<Settings>, String> {
    let surge: Vec<_> = installed
        .iter()
        .filter(|c| c.plugin_id == SURGE_ID)
        .collect();
    let rows = rows(&surge, pitch_tracking().as_ref());
    defaults(&rows)?
        .iter()
        .map(|c| {
            Ok(Settings {
                instrument: Some(c.prepare()?),
                ..Settings::default()
            })
        })
        .collect()
}
