//! The Simple view's Macro rows: the Macros the patch routes, each swept on its own period, and
//! left at the patch's value while stopped. With auto sweep on, every row sweeps once it is read.
use super::Session;
use crate::{
    chain_settings::Settings as Patch,
    engine::keys::MacroSweeps,
    i18n::{render, t},
    instrument_macros::Instrument,
    surge_macros,
};
use eframe::egui;
use std::time::Instant;

pub const MACROS: usize = surge_macros::MACROS;
/// Each Macro's time one way, Macro 1 to 8, as the player sweeps them: no two line up.
const HALF_PERIOD_MS: [u64; MACROS] = [2900, 3700, 4300, 5300, 6100, 7100, 7900, 8900];
/// Surge XT's Macro `n` takes CC `40 + n` when the state maps it no CC.
const SURGE_CC_BEFORE_MACRO_1: u8 = 40;

/// Where a row's values go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Cc(u8),
    /// The instrument's own Macro parameter, which it maps to no CC.
    Parameter(Instrument),
}

/// One Macro the patch routes.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// 1-8.
    pub number: usize,
    pub name: String,
    /// The patch's own 0-1 value.
    pub position: Option<f64>,
    pub target: Target,
}

/// The Macros `patch` routes, read from its saved state; none for an instrument without them.
pub fn rows(patch: &Patch) -> Vec<Row> {
    let Some(slot) = &patch.instrument else {
        return vec![];
    };
    let (format, state) = (slot.plugin.format.as_str(), slot.state.as_slice());
    let Some(instrument) = Instrument::of(format, &slot.plugin.id) else {
        return vec![];
    };
    let surge_ccs = match instrument {
        Instrument::SurgeXt => match surge_macros::parse(state, format == "VST3") {
            Some(controls) => Some(controls.ccs),
            None => return vec![],
        },
        _ => None,
    };
    let Some(movable) = instrument.movable(format, state) else {
        return vec![];
    };
    movable
        .into_iter()
        .map(|m| {
            let target = match surge_ccs {
                Some(ccs) => Target::Cc(
                    ccs[m.number - 1].unwrap_or(SURGE_CC_BEFORE_MACRO_1 + m.number as u8),
                ),
                None => Target::Parameter(instrument),
            };
            Row {
                number: m.number,
                name: m.name.unwrap_or_else(|| numbered(m.number)),
                position: m.position,
                target,
            }
        })
        .collect()
}

/// Macro `number`'s value at `now` of a sweep started at `start`: 0 up to 127 and back.
pub fn level(start: Instant, now: Instant, number: usize) -> u8 {
    let half = u128::from(HALF_PERIOD_MS[number - 1]) * 1000;
    let step = now.saturating_duration_since(start).as_micros() * 127 / half;
    let phase = (step % 254) as u8;
    if phase <= 127 { phase } else { 254 - phase }
}

/// Stops every sweep and leaves the rows to be read again, for a patch or container that
/// changed. Reading them waits for the rows to be drawn, off the way from start to sound.
pub(super) fn forget(s: &mut Session) {
    s.macro_rows = None;
    s.macro_sweeps = [None; MACROS];
    s.macro_held = [None; MACROS];
}

/// Leaves every Macro at what the instrument has.
pub(super) fn stop(s: &mut Session) {
    let now = Instant::now();
    for number in 1..=MACROS {
        halt(s, number, now);
    }
}

/// Stops Macro `number`'s sweep, which leaves the instrument at its value of `now`.
fn halt(s: &mut Session, number: usize, now: Instant) {
    if let Some(start) = s.macro_sweeps[number - 1].take() {
        s.macro_held[number - 1] = Some(level(start, now, number));
    }
}

/// The rows the keyboard pane shows: the Full view has none.
pub(super) fn shown(s: &Session) -> &[Row] {
    match &s.macro_rows {
        Some(rows) if !s.full() => rows,
        _ => &[],
    }
}

impl Session {
    /// The Macros the keys sweep: the shown rows that sweep, with where their values go.
    fn played_macros(&self) -> MacroSweeps {
        let mut played = [None; MACROS];
        for row in shown(self) {
            let i = row.number - 1;
            played[i] = self.macro_sweeps[i].map(|start| (row.target, start));
        }
        played
    }

    /// The container whose Macros sweep, and where their values go with when each sweep
    /// started.
    pub fn macros(&self) -> (usize, MacroSweeps) {
        (self.selected, self.played_macros())
    }

    /// A Macro sweeps; the window moves with it.
    pub(super) fn sweeping_macros(&self) -> bool {
        self.played_macros().iter().any(Option::is_some)
    }
}

/// The palette candidate of F3; it has no keys and runs by its id.
pub(super) const SWEEP: &str = "macro-sweep";

/// `Macro 3` for Macro 3.
fn numbered(number: usize) -> String {
    render("macro_number", &[("number", number.to_string())])
}

/// Reads the selected container's rows when the Simple view has not yet; with auto sweep on,
/// they sweep from now.
fn load(s: &mut Session) {
    if s.macro_rows.is_none() && !s.full() {
        let sound = s.sound();
        s.macro_rows = Some(if sound.drums {
            vec![]
        } else {
            rows(&sound.patch)
        });
        if s.macro_auto {
            sweep_all(s, Instant::now());
        }
    }
}

/// Every shown row sweeps; a row that sweeps keeps its course.
fn sweep_all(s: &mut Session, now: Instant) {
    let numbers: Vec<usize> = shown(s).iter().map(|row| row.number).collect();
    for n in numbers {
        s.macro_sweeps[n - 1].get_or_insert(now);
    }
}

/// Back in the Simple view, the rows sweep again with auto sweep on.
pub(super) fn resume(s: &mut Session) {
    load(s);
    if s.macro_auto {
        sweep_all(s, Instant::now());
    }
}

/// F3 and the auto sweep button: auto sweep turns on and every shown row sweeps, or turns off
/// and every row stops. `false` when no row is shown, as in the Full view.
pub(super) fn toggle_auto(s: &mut Session) -> bool {
    load(s);
    if shown(s).is_empty() {
        return false;
    }
    s.macro_auto = !s.macro_auto;
    let now = Instant::now();
    if s.macro_auto {
        sweep_all(s, now);
    } else {
        for n in 1..=MACROS {
            halt(s, n, now);
        }
    }
    true
}

/// Runs the palette candidate `id` when it is F3's; `false` otherwise.
pub(super) fn run(s: &mut Session, id: &str) -> bool {
    id == SWEEP && toggle_auto(s)
}

/// The auto sweep button, then each row's name and value; a click sweeps that Macro or stops
/// it, and a sweeping one is selected.
pub(super) fn show(ui: &mut egui::Ui, s: &mut Session) {
    load(s);
    if shown(s).is_empty() {
        return;
    }
    let now = Instant::now();
    let mut clicked = None;
    let mut auto = false;
    ui.horizontal_wrapped(|ui| {
        let note = t("macro_auto_note");
        auto = ui
            .add(egui::Button::new(t("macro_auto_sweep")).selected(s.macro_auto))
            .on_hover_ui(|ui| super::panel::noted_hint(ui, t("macro_sweep"), "F3", note))
            .clicked();
        for row in shown(s) {
            let (sweep, held) = (s.macro_sweeps[row.number - 1], s.macro_held[row.number - 1]);
            let value = match (sweep, held, row.position) {
                (Some(start), _, _) => level(start, now, row.number).to_string(),
                (None, Some(held), _) => held.to_string(),
                (None, None, Some(position)) => format!("{:.0}", position * 127.0),
                (None, None, None) => "-".into(),
            };
            let text = egui::RichText::new(format!("{} {value:>3}", row.name)).monospace();
            let tip = match row.target {
                Target::Cc(cc) => format!("{}  CC{cc}", numbered(row.number)),
                Target::Parameter(_) => numbered(row.number),
            };
            let response = ui
                .add(egui::Button::new(text).selected(sweep.is_some()))
                .on_hover_text(tip);
            #[cfg(test)]
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique(("macro-row", row.number)), response.rect)
            });
            if response.clicked() {
                clicked = Some(row.number);
            }
        }
    });
    if auto {
        toggle_auto(s);
    }
    if let Some(number) = clicked {
        if s.macro_sweeps[number - 1].is_some() {
            halt(s, number, now);
        } else {
            s.macro_sweeps[number - 1] = Some(now);
        }
    }
}
