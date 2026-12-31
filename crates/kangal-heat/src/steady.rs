// SPDX-License-Identifier: AGPL-3.0-or-later
//! The state that no longer changes. Design: `docs/design/heat.md`.

use crate::curve::Moment;
use crate::error::HeatError;
use crate::films::Films;
use crate::model::{FaceAction, HeatModel};
use crate::quality::HeatQuality;
use crate::recover::{node_flux, FluxError};
use crate::result::HeatState;
use crate::settle::{Feed, Settled, Settler};
use crate::still::Still;
use crate::system::System;
use crate::SolveOptions;

/// What acts at time 0.
pub(crate) const BEGINNING: Moment = Moment::From(0.0);

pub(crate) fn steady(model: &HeatModel, options: &SolveOptions) -> Result<HeatState, HeatError> {
    steady_fed(model, options, None)
}

/// `feed`: with whether its rounds are mixed ([`Settler::mixes`]).
pub(crate) fn steady_fed<'s>(
    model: &'s HeatModel<'s>,
    options: &SolveOptions<'s>,
    feed: Option<(Feed<'s>, bool)>,
) -> Result<HeatState, HeatError> {
    crate::check::check(model)?;
    let system = System::new(model, options.stopped)?;
    let mut settler = Settler::new(&system, options)?;
    if let Some((feed, mixes)) = feed {
        settler.feed = Some(feed);
        settler.mixes = mixes;
    }
    let (t, settled) = steady_state(&mut settler)?;
    let flows = settler.flows(BEGINNING, &t, None)?;
    if (options.stopped)() {
        return Err(HeatError::Stopped);
    }
    let temperature = system.by_body(&t);
    let mut error = FluxError::default();
    let mut flux = Vec::with_capacity(temperature.len());
    for (b, (body, t)) in model.bodies.iter().zip(&temperature).enumerate() {
        let q = node_flux(body, t);
        error.add(b, body, t, &q);
        flux.push(q);
    }
    let (flux_error, critical) = error.result();
    let mut notes = system.notes.clone();
    notes.extend(system.outside(&system.ranges(&t)));
    let mut still = Still::new(&system);
    still.look(&system, BEGINNING, &t);
    notes.extend(still.notes(model));
    Ok(HeatState {
        temperature,
        flux,
        rods: (system.rods.iter())
            .map(|r| r.freedoms.map(|f| t[f as usize]))
            .collect(),
        quality: HeatQuality {
            balance: flows.balance(),
            remainder: settled.change,
            flux_error,
            critical,
            view_error: system.view_error(),
            steps: None,
        },
        shares: (0..model.switches.len())
            .map(|s| system.switches.part(s))
            .collect(),
        outside: system.coats.iter().map(|c| c.range(&t)).collect(),
        leaves: system.leaves(BEGINNING, &t),
        flows,
        iterations: settled.rounds,
        notes,
    })
}

/// The steady temperatures of all freedoms under what acts at time 0.
pub(crate) fn steady_state(settler: &mut Settler) -> Result<(Vec<f64>, Settled), HeatError> {
    let system = settler.system;
    system.need_level(BEGINNING)?;
    let mut t = vec![first_guess(system); system.size()];
    let settled = settler.settle(BEGINNING, None, &mut t)?;
    refuse_frozen(&t)?;
    Ok((t, settled))
}

/// The mean of the temperatures given.
fn first_guess(system: &System) -> f64 {
    let conditions = system.model.conditions.iter().enumerate();
    let given = conditions.filter_map(|(i, c)| match &c.action {
        FaceAction::Temperature(t) => Some(t.at(BEGINNING)),
        FaceAction::TemperatureBy(_, more) => {
            let range = system.ground_range(i);
            range.map(|[a, b]| 0.5 * (a + b) + more.at(BEGINNING))
        }
        FaceAction::Convection { around, .. } | FaceAction::Radiation { around, .. } => {
            Some(around.at(BEGINNING))
        }
        FaceAction::NaturalConvection { around, .. } => Some(around.at(BEGINNING)),
        FaceAction::Stream(s) => Some(s.enters.at(BEGINNING)),
        FaceAction::ConvectionBy(_) | FaceAction::ConvectionOver(_) => {
            let range = system.films[i].as_ref().and_then(Films::range);
            range.map(|[a, b]| 0.5 * (a + b))
        }
        _ => None,
    });
    let outside = system.model.enclosures.iter();
    let outside = outside.filter_map(|e| e.surroundings.as_ref().map(|a| a.at(BEGINNING)));
    let (sum, count) = given
        .chain(outside)
        .fold((0.0, 0), |(s, n), t| (s + t, n + 1));
    sum / f64::from(count.max(1))
}

/// No body can be colder than nothing: more heat is taken out than comes in.
pub(crate) fn refuse_frozen(t: &[f64]) -> Result<(), HeatError> {
    let lowest = t.iter().copied().fold(f64::MAX, f64::min);
    if lowest >= 0.0 {
        return Ok(());
    }
    Err(HeatError::Solve(format!(
        "the temperature falls to {lowest:.0} K, below absolute zero: more heat is taken out \
         than the other faces can bring"
    )))
}

impl System<'_> {
    /// The temperatures at the nodes of each body.
    pub(crate) fn by_body(&self, t: &[f64]) -> Vec<Vec<f64>> {
        let bodies = &self.offsets[..=self.model.bodies.len()];
        bodies.windows(2).map(|w| t[w[0]..w[1]].to_vec()).collect()
    }
}
