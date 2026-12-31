// SPDX-License-Identifier: AGPL-3.0-or-later
//! The state of a slice that no longer changes.

use super::check::check;
use super::points::Cut;
use super::recover::flux;
use super::settle::Settler;
use super::system::System;
use super::{SliceModel, SliceState};
use crate::steady::{refuse_frozen, BEGINNING};
use crate::{Balance, HeatError, SolveOptions};

pub(super) fn steady(model: &SliceModel, options: &SolveOptions) -> Result<SliceState, HeatError> {
    check(model)?;
    let system = System::new(model, Cut::Whole)?;
    let mut settler = Settler::new(&system, options);
    let (temperature, iterations) = steady_state(&mut settler)?;
    let flows = settler.flows(BEGINNING, &temperature, None)?;
    let parts = flows.conditions.iter().chain(&flows.sources);
    let balance = Balance::of(parts, 0.0, flows.rounding);
    let mut notes = system.notes.clone();
    notes.extend(system.outside(&system.ranges(&temperature)));
    Ok(SliceState {
        flux: flux(model, &temperature)?,
        temperature,
        conditions: flows.conditions,
        sources: flows.sources,
        balance,
        iterations,
        notes,
    })
}

/// The temperatures under what acts at time 0, and how often the equations were
/// solved.
pub(super) fn steady_state(settler: &mut Settler) -> Result<(Vec<f64>, usize), HeatError> {
    let system = settler.system;
    let given = system.given(BEGINNING);
    let guess = given.iter().sum::<f64>() / given.len().max(1) as f64;
    system.need_level(BEGINNING, guess)?;
    let mut t = vec![guess; system.row.len()];
    let rounds = settler.settle(BEGINNING, None, &mut t)?;
    refuse_frozen(&t)?;
    Ok((t, rounds))
}
