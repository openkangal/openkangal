// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circuit Board study: parts that are switched on and off within seconds.

use super::body::{refused, why};
use crate::analysis::{FormValues, Settings, Weight};
use crate::material::Material;
use kangal_analysis::AnalysisError;
use kangal_boards::{pulse, Board, Pulse, Pulsed, Surroundings};

/// J in a N·mm.
const JOULE: f64 = 1e-3;
/// Lines of the diagram at most.
const DRAWN: usize = 12;

fn pulse_of(s: &Settings) -> Option<Pulse> {
    (s.chosen("runs") == "pulses").then(|| Pulse {
        on: s.get("on"),
        every: s.get("every"),
    })
}

/// The mean power of a part, W: its power while it is on over the whole round.
pub(super) fn mean_power(name: &str, s: &Settings) -> Result<f64, AnalysisError> {
    let power = s.get("power");
    match pulse_of(s) {
        None => Ok(power),
        Some(p) if p.on < p.every => Ok(power * p.on / p.every),
        Some(_) => Err(why(format!(
            "{name} is on for longer than its whole round of on and off lasts"
        ))),
    }
}

/// The board whose parts run in pulses; `None` when none does.
pub(super) fn found(
    board: &Board,
    air: &Surroundings,
    parts: &[(Settings, &str)],
    material: &Material,
    kelvin: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Option<Pulsed>, AnalysisError> {
    let pulses: Vec<Option<Pulse>> = parts.iter().map(|(s, _)| pulse_of(s)).collect();
    if pulses.iter().all(Option::is_none) {
        return Ok(None);
    }
    let holds = material.full_data().volumetric_heat_capacity_at(kelvin);
    let holds = holds.map_err(|e| why(format!("the material of the board: {e}")))?;
    let stores: Vec<f64> = (parts.iter().zip(&pulses))
        .map(|((s, _), p)| p.map_or(0.0, |_| s.get("store")))
        .collect();
    let found = pulse(board, air, &pulses, &stores, JOULE * holds, stopped);
    found.map(Some).map_err(refused)
}

/// `values` with how the junctions go up and down.
pub(super) fn told(values: FormValues, parts: &[(Settings, &str)], r: &Pulsed) -> FormValues {
    let own = parts.iter().zip(&r.courses);
    let lines = own
        .filter(|((s, _), _)| pulse_of(s).is_some())
        .take(DRAWN)
        .map(|((_, name), warm)| {
            let points = r.times.iter().zip(warm).map(|(t, k)| [*t, *k]);
            ((*name).to_owned(), points.collect())
        });
    values.chart("pulses", lines.collect()).say(
        Weight::Note,
        "Parts that run in pulses have their highest temperatures in the table, with all of them \
         switched on together; the board in the picture is at the mean powers.",
    )
}
