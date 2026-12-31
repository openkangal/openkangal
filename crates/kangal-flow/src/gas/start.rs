// SPDX-License-Identifier: AGPL-3.0-or-later
//! The state the rounds begin with.

use super::point::Point;
use super::{GasCase, GasCondition};
use crate::Start;
use glam::DVec3;

/// What is known, cell by cell; else a stream that the case names, else gas at
/// rest at the mean of the pressures at the openings.
pub(super) fn start(case: &GasCase, known: &Start, cells: usize) -> Vec<Point> {
    let all = guess(case);
    (0..cells)
        .map(|i| Point {
            velocity: pick(&known.velocity, i, cells, all.velocity),
            pressure: pick(&known.pressure, i, cells, all.pressure),
            temperature: pick(&known.temperature, i, cells, all.temperature),
        })
        .collect()
}

fn pick<T: Copy>(known: &[T], i: usize, cells: usize, else_: T) -> T {
    if known.len() == cells {
        known[i]
    } else {
        else_
    }
}

fn guess(case: &GasCase) -> Point {
    let mut pressures = Vec::new();
    let mut warmest: f64 = 0.0;
    for (_, c) in &case.conditions {
        match c {
            GasCondition::Stream(velocity, pressure, e) => {
                return Point {
                    velocity: *velocity,
                    pressure: *pressure,
                    temperature: e.temperature,
                }
            }
            GasCondition::Total(p, _, e)
            | GasCondition::Pressure(p, e)
            | GasCondition::Quiet(p, _, e) => {
                pressures.push(*p);
                warmest = warmest.max(e.temperature);
            }
            // By the place: who computes that knows how to begin, too.
            GasCondition::MassFlow(_, _, e)
            | GasCondition::Blows(_, _, e)
            | GasCondition::TotalBy(_, e)
            | GasCondition::PressureBy(_, e) => warmest = warmest.max(e.temperature),
            GasCondition::Wall(_) | GasCondition::Symmetry => {}
        }
    }
    let count = pressures.len().max(1) as f64;
    Point {
        velocity: DVec3::ZERO,
        pressure: if pressures.is_empty() {
            101_325.0
        } else {
            pressures.iter().sum::<f64>() / count
        },
        temperature: if warmest > 0.0 { warmest } else { 293.15 },
    }
}
