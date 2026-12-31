// SPDX-License-Identifier: AGPL-3.0-or-later
//! A spot of heat that runs over a thick plate at an even speed. The
//! temperatures that move with it are those of points (Rosenthal 1946), summed
//! over the spot.

use crate::geometry::{rectangle, Part};
use crate::heat::{run_of, HeatCase};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::heat::{FaceAction, HeatMaterial, Spot};
use std::f64::consts::PI;

const PLATE: [f64; 3] = [60.0, 27.0, 27.0];
const CONDUCTIVITY: f64 = 20.0;
const CAPACITY: f64 = 4.0;
/// mm/s
const SPEED: f64 = 1.0;
/// mW
const POWER: f64 = 1.2e5;
const RADIUS: f64 = 3.0;
const FROM: f64 = 5.0;
const TIME: f64 = 35.0;
const START: f64 = 20.0;
/// From the spot to where it is read: beside it and behind it, mm.
const AWAY: f64 = 10.0;

/// The rise at `d` from the middle of the spot: that of moving points summed
/// over the bell, of which 99.97 % lie within twice the radius.
fn rise(d: DVec3) -> f64 {
    const RINGS: u32 = 24;
    const TURNS: u32 = 32;
    let point = |d: DVec3| {
        let r = d.length();
        let fade = (-SPEED * CAPACITY * (d.x + r) / (2.0 * CONDUCTIVITY)).exp();
        POWER / (2.0 * PI * CONDUCTIVITY * r) * fade
    };
    let (mut sum, mut all) = (0.0, 0.0);
    for i in 0..RINGS {
        let s = 2.0 * RADIUS * (f64::from(i) + 0.5) / f64::from(RINGS);
        let part = s * (-2.0 * (s / RADIUS).powi(2)).exp();
        for j in 0..TURNS {
            let (y, x) = (2.0 * PI * f64::from(j) / f64::from(TURNS)).sin_cos();
            sum += part * point(d - s * DVec3::new(x, y, 0.0));
            all += part;
        }
    }
    sum / all
}

pub fn problem() -> Problem {
    Problem {
        id: "running-spot",
        title: "Spot of heat that runs over a plate",
        physics: Physics::Thermal,
        about: "Half of a thick plate over which a spot of 120 W runs with 1 mm/s; the rise of the temperature 10 mm beside it and 10 mm behind it, after 35 s.",
        source: Source::ClosedForm("Rosenthal's moving point, summed over the spot"),
        inputs: vec![
            Input::new("conductivity", CONDUCTIVITY, "W/(m K)"),
            Input::new("heat capacity", CAPACITY, "mJ/(mm³ K)"),
            Input::new("radius of the spot", RADIUS, "mm"),
        ],
        checks: vec![
            Check::theory("rise beside it", "K", rise(DVec3::Y * AWAY), 0.06),
            Check::theory("rise behind it", "K", rise(-DVec3::X * AWAY), 0.06),
        ],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0, 3.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let [x, y, z] = PLATE;
    let part = Part::extruded(&rectangle(x, y), z)?;
    let mut c = HeatCase::default();
    let material = HeatMaterial::new(CONDUCTIVITY).with_capacity(CAPACITY);
    let b = c.body(&part, material, size)?;
    let spot = Spot {
        power: POWER.into(),
        path: vec![(0.0, [FROM, 0.0, z]), (50.0, [FROM + 50.0 * SPEED, 0.0, z])],
        radius: RADIUS,
    };
    c.act(b, &[part.end()?], FaceAction::Spot(spot));
    let h = c.until(TIME, START)?;
    let t = h.temperature.values(h.temperature.len() - 1);
    let middle = DVec3::new(FROM + SPEED * TIME, 0.0, z);
    // The nodes about the place, each against the rise at its own.
    let read = |at: DVec3| -> Result<f64, VerifyError> {
        let (mut sum, mut weight) = (0.0, 0.0);
        for (p, t) in h.nodes.iter().zip(t.iter()) {
            let off = p.distance(middle + at);
            if off < size {
                let d = *p - middle;
                let part = (t - START - kangal_analysis::heat::ZERO_CELSIUS) / rise(d);
                sum += (size - off) * part;
                weight += size - off;
            }
        }
        if weight == 0.0 {
            return Err(VerifyError::NothingToMeasure("the plate beside the spot"));
        }
        Ok(sum / weight * rise(at))
    };
    let values = vec![read(DVec3::Y * AWAY)?, read(-DVec3::X * AWAY)?];
    Ok(run_of(h.elements, &h.nodes, values))
}
