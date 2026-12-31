// SPDX-License-Identifier: AGPL-3.0-or-later
//! A conductor between two cold ends that a current warms, its resistance
//! growing with its temperature: `k T'' + ρ0 (1 + a (T - T0)) j² = 0`.

use crate::assembly::on;
use crate::engine::unwatched;
use crate::geometry::{rectangle, Part};
use crate::heat::{celsius, run_of, HeatCase};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::heat::{
    compute_heated_on, Curve, Drive, ElectricBodies, ElectricTerminal, FaceAction, HeatMaterial,
    ZERO_CELSIUS,
};

const LENGTH: f64 = 60.0;
const SIDES: [f64; 2] = [5.0, 4.0];
const CONDUCTIVITY: f64 = 400.0;
/// S/mm at the cold ends.
const CONDUCTS: f64 = 5.8e4;
/// 1/K
const GROWS: f64 = 4e-3;
/// A
const CURRENT: f64 = 1200.0;
const COLD: f64 = 20.0;

pub fn problem() -> Problem {
    let density = CURRENT / (SIDES[0] * SIDES[1]);
    // mW/mm³
    let made = 1000.0 * density * density / CONDUCTS;
    let m = (made * GROWS / CONDUCTIVITY).sqrt();
    let half = 0.5 * m * LENGTH;
    let hottest = COLD + (1.0 / half.cos() - 1.0) / GROWS;
    // The mean of 1 + a (T - T0) over the length.
    let voltage = density / CONDUCTS * LENGTH * half.tan() / half;
    Problem {
        id: "wire-with-current",
        title: "Conductor warmed by its current",
        physics: Physics::Thermal,
        about: "A copper bar of 60 mm between two ends at 20 °C with a current of 1200 A; its resistance grows by 0.4 % a degree.",
        source: Source::ClosedForm("one-dimensional heat equation with growing resistance"),
        inputs: vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("section", SIDES[0] * SIDES[1], "mm²"),
            Input::new("conductivity for heat", CONDUCTIVITY, "W/(m K)"),
            Input::new("conductivity for current, 20 °C", CONDUCTS, "S/mm"),
            Input::new("current", CURRENT, "A"),
        ],
        checks: vec![
            Check::exact("highest temperature", "°C", hottest, 0.005),
            Check::exact("voltage", "mV", 1000.0 * voltage, 0.005),
        ],
        status: Status::Solved(Method {
            sizes: &[8.0, 5.0, 3.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(SIDES[0], SIDES[1]), LENGTH)?;
    let mut c = HeatCase::default();
    let b = c.body(&part, HeatMaterial::new(CONDUCTIVITY), size)?;
    let ends = [part.start()?, part.end()?];
    c.act(b, &ends, FaceAction::Temperature(celsius(COLD)));
    let points = (0..=100).map(|i| {
        let t = 5.0 * f64::from(i);
        [t + COLD + ZERO_CELSIUS, CONDUCTS / (1.0 + GROWS * t)]
    });
    let terminal = |name: &str, end: usize, drive| ElectricTerminal {
        name: name.into(),
        faces: vec![on(b, ends[end])],
        drive,
    };
    let electric = ElectricBodies {
        seebeck: Vec::new(),
        conductivity: vec![Curve::new(points.collect())],
        terminals: vec![
            terminal("In", 0, Drive::Current(CURRENT.into())),
            terminal("Out", 1, Drive::Voltage(0.0.into())),
        ],
        joints: Vec::new(),
    };
    let r = unwatched(|w| compute_heated_on(&c.structure, &electric, &c.meshed(), w))?;
    Ok(run_of(
        r.heat.elements,
        &r.heat.nodes,
        vec![
            r.heat.highest.value - ZERO_CELSIUS,
            1000.0 * r.electric.levels[0],
        ],
    ))
}
