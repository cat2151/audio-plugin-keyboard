//! Macros moved through the instrument's own parameters (the player's ADR 0037 and 0039):
//! bound once per chain on the UI thread, then handed to the plugin before every block.
use super::{Engine, keys::MacroSweeps};
use crate::{
    chain::Chain,
    host::{
        ProcessorRef,
        parameters::{ParameterValue, domain::Position},
    },
    i18n,
    instrument_macros::Instrument,
    keyboard::macros::{MACROS, Target},
};
use std::sync::atomic::Ordering;

/// One Macro parameter's binding and its value at each level 0-127.
#[derive(Clone, Copy, Debug)]
pub struct Binding {
    parameter: ParameterValue,
    values: [f64; 128],
}

/// Per Macro; `None` where the instrument has no such parameter.
pub type Bindings = [Option<Binding>; MACROS];

/// Prepares `chain` and binds Macro N to the eligible parameter `instrument` names for it.
/// Call with no callback rendering the chain: the first listing fills the map in which the
/// callback looks up the parameter changes the plugin reports.
pub fn bind(chain: &Chain, instrument: Instrument) -> Result<Bindings, String> {
    chain.prepare_parameters()?;
    let parameters = chain.parameter_metadata()?;
    let mut bindings = [None; MACROS];
    for (index, binding) in bindings.iter_mut().enumerate() {
        let Some(parameter) =
            (parameters.iter()).find(|p| p.eligible && instrument.parameter(index + 1, &p.name))
        else {
            continue;
        };
        let domain = parameter.domain()?;
        let mut values = [0.0; 128];
        for (level, value) in values.iter_mut().enumerate() {
            *value = domain.api(Position::new(level as f64 / 127.0)?).get();
        }
        *binding = Some(Binding {
            parameter: parameter.binding,
            values,
        });
    }
    Ok(bindings)
}

/// Hands the bound Macros' `levels` to the plugin with the next block; call right before
/// processing it. Audio thread: no allocation or lock. `Err` carries the shim's code.
pub fn send(
    render: &mut ProcessorRef,
    bindings: &Bindings,
    levels: [Option<u8>; MACROS],
    scratch: &mut [ParameterValue; MACROS],
) -> Result<(), i32> {
    match batch(bindings, levels, scratch) {
        0 => Ok(()),
        count => render.parameters(&scratch[..count]),
    }
}

/// Fills `out` with the values `levels` give the bound Macros and returns how many.
fn batch(
    bindings: &Bindings,
    levels: [Option<u8>; MACROS],
    out: &mut [ParameterValue; MACROS],
) -> usize {
    let mut count = 0;
    for (binding, level) in bindings.iter().zip(levels) {
        if let (Some(binding), Some(level)) = (binding, level) {
            out[count] = binding
                .parameter
                .with_value(binding.values[usize::from(level.min(127))]);
            count += 1;
        }
    }
    count
}

/// The instrument whose parameters `sweeps` move, if any.
fn swept_instrument(sweeps: &MacroSweeps) -> Option<Instrument> {
    sweeps
        .iter()
        .flatten()
        .find_map(|(target, _)| match target {
            Target::Parameter(instrument) => Some(*instrument),
            Target::Cc(_) => None,
        })
}

impl Engine {
    /// Sweeps `lane`'s Macros of `sweeps`; unknown lanes ignore it. The first parameter sweep
    /// on a chain binds its Macro parameters, which silences the lane meanwhile;
    /// binding at chain open instead would delay the first sound.
    pub fn macros(&mut self, lane: usize, sweeps: MacroSweeps) -> Result<(), String> {
        let Some(slot) = self.slots.get(lane) else {
            return Ok(());
        };
        slot.queue.lock().unwrap().macros(sweeps);
        match swept_instrument(&sweeps) {
            Some(instrument) if slot.bindings.is_none() && !slot.drums => {
                self.bind_macros(lane, instrument)
            }
            _ => Ok(()),
        }
    }

    /// Binds `lane`'s chain once; a failure leaves it unbound until the chain changes.
    fn bind_macros(&mut self, lane: usize, instrument: Instrument) -> Result<(), String> {
        self.slots[lane].bindings = Some(Bindings::default());
        if !self.release(lane) {
            return Err(i18n::t("error_macro_release").into());
        }
        let bound = match self.slots[lane].chains.first() {
            Some(chain) => bind(chain, instrument),
            None => Err("no instrument".into()),
        };
        let bindings = bound.as_ref().copied().unwrap_or_default();
        self.slots[lane].bindings = Some(bindings);
        let slot = &self.slots[lane];
        self.render(lane, super::renders(&slot.chains), slot.drums, bindings)?;
        bound
            .map(|_| ())
            .map_err(|error| i18n::with_error("error_macro", error))
    }

    /// What stopped a lane's Macro parameters in the callback since the last call; that lane
    /// plays on without them.
    pub fn macro_failure(&mut self) -> Option<String> {
        let mut failure = None;
        for slot in &mut self.slots {
            let code = slot.failure.swap(0, Ordering::AcqRel);
            if code != 0 {
                slot.bindings = Some(Bindings::default());
                failure = Some(i18n::render(
                    "error_macro_code",
                    &[("code", code.to_string())],
                ));
            }
        }
        failure
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_map_linearly_onto_bound_parameters_only() {
        let bipolar = Binding {
            parameter: ParameterValue::default(),
            values: std::array::from_fn(|level| -1.0 + 2.0 * level as f64 / 127.0),
        };
        let mut bindings = [None; MACROS];
        bindings[0] = Some(bipolar);
        bindings[3] = Some(bipolar);
        let mut levels = [None; MACROS];
        levels[0] = Some(127);
        levels[1] = Some(64);
        levels[3] = Some(0);
        let mut out = [ParameterValue::default(); MACROS];
        assert_eq!(batch(&bindings, levels, &mut out), 2);
        assert_eq!((out[0].value(), out[1].value()), (1.0, -1.0));
        assert_eq!(batch(&bindings, [None; MACROS], &mut out), 0);
    }
}
