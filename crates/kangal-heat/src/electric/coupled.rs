// SPDX-License-Identifier: AGPL-3.0-or-later
//! Current and heat together: in every round the potential is found at the
//! temperatures so far, and its heat goes into the next ones.

use super::model::{Circuit, Drive, ElectricState};
use super::network::{conductors, state_at, Network};
use crate::curve::{Amount, Moment};
use crate::error::HeatError;
use crate::model::{HeatBody, HeatModel};
use crate::over_time::{self, Extra};
use crate::pieces::in_pieces;
use crate::settle::Feed;
use crate::steady::{self, BEGINNING};
use crate::system::System;
use crate::{HeatHistory, HeatState, SolveOptions, StepSummary, TimeSpan};

/// A steady state with its currents.
#[derive(Clone, Debug)]
pub struct HeatedState {
    pub heat: HeatState,
    pub electric: ElectricState,
}

/// A history with the currents at its end.
#[derive(Clone, Debug)]
pub struct HeatedHistory {
    pub heat: HeatHistory,
    pub electric: ElectricState,
}

/// The heat of `network` for the bodies of `system`; `of` says which of them
/// each conductor is.
fn feed<'s>(mut network: Network<'s, 's>, bodies: &[HeatBody], of: Vec<usize>) -> Feed<'s> {
    let mut offsets = vec![0];
    for b in bodies {
        offsets.push(offsets[offsets.len() - 1] + b.mesh.nodes.len());
    }
    Box::new(move |moment: Moment, t: &[f64]| {
        let ranges = || of.iter().map(|b| offsets[*b]..offsets[b + 1]);
        let warm: Vec<f64> = ranges().flat_map(|r| &t[r]).copied().collect();
        let (_, heat) = network.at(moment, warm)?;
        let mut out = vec![0.0; t.len()];
        let mut from = 0;
        for r in ranges() {
            let count = r.len();
            out[r].copy_from_slice(&heat[from..from + count]);
            from += count;
        }
        Ok(out)
    })
}

/// The state that no longer changes under what acts at time 0.
pub fn steady(
    model: &HeatModel,
    circuit: &Circuit,
    options: &SolveOptions,
) -> Result<HeatedState, HeatError> {
    let (parts, of) = conductors(&model.bodies, circuit)?;
    let system = System::new(&parts, options.stopped)?;
    let network = Network::new(&system, (circuit, &of), options)?;
    let feed = feed(network, &model.bodies, of);
    let heat = steady::steady_fed(model, options, Some((feed, circuit.is_driven_by_warmth())))?;
    let electric = state_at(
        &model.bodies,
        circuit,
        &heat.temperature,
        BEGINNING,
        options,
    )?;
    Ok(HeatedState { heat, electric })
}

/// The temperatures over time while the current runs, as
/// [`crate::over_time`].
pub fn over_time(
    model: &HeatModel,
    circuit: &Circuit,
    span: &TimeSpan,
    options: &SolveOptions,
    step: &mut dyn FnMut(&StepSummary) -> bool,
) -> Result<HeatedHistory, HeatError> {
    crate::check::check(model)?;
    let small = in_pieces(model)?.model;
    let (parts, of) = conductors(&small.bodies, circuit)?;
    let system = System::new(&parts, options.stopped)?;
    let network = Network::new(&system, (circuit, &of), options)?;
    let drives = circuit.terminals.iter().map(|t| match &t.drive {
        Drive::Voltage(a) | Drive::Current(a) | Drive::CurrentAtOneVoltage(a) => a,
    });
    let extra = Extra {
        feed: feed(network, &small.bodies, of),
        mixes: circuit.is_driven_by_warmth(),
        stops: drives.flat_map(Amount::breaks).collect(),
    };
    let (heat, last) = over_time::over_time_fed(model, span, options, step, Some(extra))?;
    // It may have ended before its time.
    let end = heat.steps.last().map_or(span.end, |s| s.time);
    let end = Moment::Until(end);
    let electric = state_at(&model.bodies, circuit, &last, end, options)?;
    Ok(HeatedHistory { heat, electric })
}
