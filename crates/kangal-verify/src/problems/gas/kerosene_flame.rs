// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat flames of warm kerosene vapour in air. The rate is set at 450 K and 1 atm; asked
//! are speeds at other warmth and pressure, after equation 6 fitted to flames in a
//! closed vessel (Energies 15(6), 2191, 2022; within 5 %):
//! `S = S₀(φ) (T / 450 K)^1.76 (p / 100 kPa)^-0.15`, `S₀(1) = 0.67 m/s`.
//!
//! There is no mesh to refine: the places along the flame are found by the solver.

use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_burn::{front, Feed, Fuel, Steps};

/// m/s, with just enough air.
const SPEED: f64 = 0.67;
/// K and bar.
const COOLER: [f64; 2] = [400.0, 0.5];
const WARMER: [f64; 2] = [480.0, 1.0];
const LIGHTER: [f64; 2] = [450.0, 0.25];

fn measured([warm, bar]: [f64; 2]) -> f64 {
    SPEED * (warm / 450.0).powf(1.76) * bar.powf(-0.15)
}

pub fn problem() -> Problem {
    Problem {
        id: "kerosene-flame",
        title: "Flat flame of kerosene",
        physics: Physics::Flow,
        about: "Kerosene vapour burns in just enough air at three states other than that its \
                rate is set to.",
        source: Source::Benchmark("measured flames of RP-3, Energies 15(6), 2191, 2022"),
        inputs: vec![
            Input::new("air ratio", 1.0, ""),
            Input::new("cooler gas", COOLER[0], "K"),
            Input::new("its pressure", COOLER[1], "bar"),
            Input::new("warmer gas", WARMER[0], "K"),
            Input::new("its pressure", WARMER[1], "bar"),
            Input::new("light gas", LIGHTER[0], "K"),
            Input::new("its pressure", LIGHTER[1], "bar"),
        ],
        checks: vec![
            Check::theory("speed in cooler gas", "m/s", measured(COOLER), 0.05),
            Check::theory("speed in warmer gas", "m/s", measured(WARMER), 0.05),
            Check::theory("speed in light gas", "m/s", measured(LIGHTER), 0.05),
        ],
        status: Status::Solved(Method {
            sizes: &[1.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(_: f64) -> Result<Run, VerifyError> {
    let mut run = Run {
        elements: 0,
        nodes: 0,
        values: Vec::new(),
    };
    for [warm, bar] in [COOLER, WARMER, LIGHTER] {
        let feed = Feed {
            fuel_temperature: warm,
            air_temperature: warm,
            ..Feed::new(Fuel::Kerosene, 1.0)
        };
        let found =
            front(&feed, 1e5 * bar, Steps::One).map_err(|e| VerifyError::Engine(e.to_string()))?;
        run.nodes = run.nodes.max(found.course.len());
        run.values.push(found.speed);
    }
    run.elements = run.nodes - 1;
    Ok(run)
}
