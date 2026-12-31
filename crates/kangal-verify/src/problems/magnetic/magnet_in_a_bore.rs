// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round magnet, magnetised evenly across, turns in a round bore of ideal
//! iron; six round wires in the gap make three phases. In the gap
//! `A = C (r + R²/r) sin θ`, `C = Br / (1 + q + μ (q - 1))`, `q = (R/a)²`,
//! from the conditions on the skin of the magnet (radius `a`) and on the iron
//! (radius `R`). The mean of `A` over a round wire is its value in the middle,
//! so a phase of `N` conductors there and back links `Ψ = 2 N h A(r)`, and the
//! torque is `3/2 Ψ I`.

use crate::geometry::{circle, Part};
use crate::magnetic::{COPPER, MU_0};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::machine::{
    compute_machine, iron_of, Asked, CopperOf, MachineBody, MachineCase, Magnetised, Slant, Stuff,
    WayOfMagnet,
};
use kangal_analysis::Watch;
use std::f64::consts::FRAC_PI_3;

const MAGNET: f64 = 12.0;
const BORE: f64 = 18.0;
const OUTSIDE: f64 = 26.0;
const WIRE: f64 = 1.5;
const WIRES_AT: f64 = 15.5;
const LENGTH: f64 = 40.0;
/// V·s/mm².
const REMANENCE: f64 = 1.2e-6;
const PERMEABILITY: f64 = 1.05;
const TURNS: f64 = 50.0;
/// Peak, A.
const CURRENT: f64 = 6.0;

fn linkage() -> f64 {
    let q = (BORE / MAGNET).powi(2);
    let c = REMANENCE / (1.0 + q + PERMEABILITY * (q - 1.0));
    2.0 * TURNS * LENGTH * c * (WIRES_AT + BORE * BORE / WIRES_AT)
}

pub fn problem() -> Problem {
    let linkage = linkage();
    Problem {
        id: "magnet-in-a-bore",
        title: "Motor of a round magnet and six wires",
        physics: Physics::Magnetic,
        about: "A long magnet, evenly magnetised across, turns in a round bore of ideal iron with three phases of round wires in the gap; computed in the section, the rotor in steps.",
        source: Source::ClosedForm("the potential between two circles"),
        inputs: vec![
            Input::new("radius of the magnet", MAGNET, "mm"),
            Input::new("radius of the bore", BORE, "mm"),
            Input::new("remanence", 1e6 * REMANENCE, "T"),
            Input::new("relative permeability of the magnet", PERMEABILITY, ""),
            Input::new("wires in the middle at", WIRES_AT, "mm"),
            Input::new("conductors in each", TURNS, ""),
            Input::new("length", LENGTH, "mm"),
            Input::new("current, peak", CURRENT, "A"),
        ],
        checks: vec![
            Check::exact("flux through a phase", "mWb", 1e3 * linkage, 0.005),
            Check::exact("torque", "N m", 1.5 * linkage * CURRENT, 0.01),
            Check::exact(
                "torque by the work of the voltages",
                "N m",
                1.5 * linkage * CURRENT,
                0.01,
            ),
        ],
        status: Status::Solved(Method {
            sizes: &[3.0, 2.0, 1.2],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let magnet = Part::extruded(&[circle(0.0, 0.0, MAGNET)], LENGTH)?;
    let yoke = [circle(0.0, 0.0, BORE), circle(0.0, 0.0, OUTSIDE)];
    let yoke = Part::extruded(&yoke, LENGTH)?;
    let wires = (0..6)
        .map(|i| {
            let (y, x) = (FRAC_PI_3 * f64::from(i)).sin_cos();
            Part::extruded(&[circle(WIRES_AT * x, WIRES_AT * y, WIRE)], LENGTH)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let body = |name: &str, part, stuff| MachineBody {
        name: name.to_owned(),
        solid: part,
        stuff,
        turns: None,
        magnet: None,
        resistivity: None,
        coercivity: None,
    };
    let strong = Stuff::Magnet {
        permeability: PERMEABILITY,
        remanence: REMANENCE,
    };
    // A million times as good as air.
    let ideal = iron_of(&[[4e-6 / (1e6 * MU_0), 4e-6]], 1.0)?;
    let mut bodies = vec![
        MachineBody {
            magnet: Some(WayOfMagnet::Along(DVec3::X)),
            ..body("Magnet", &magnet.solid, strong)
        },
        body("Bore", &yoke.solid, ideal),
    ];
    // Round to the left: +A, -C, +B, -A, +C, -B.
    let phases = [
        (0, 1.0),
        (2, -1.0),
        (1, 1.0),
        (0, -1.0),
        (2, 1.0),
        (1, -1.0),
    ];
    for (wire, (phase, sign)) in wires.iter().zip(phases) {
        let mut turns = [0.0; 3];
        turns[phase] = sign * TURNS;
        bodies.push(MachineBody {
            turns: Some(turns),
            resistivity: Some(COPPER),
            ..body("Wire", &wire.solid, Stuff::Conductor { permeability: 1.0 })
        });
    }
    let case = MachineCase {
        bodies,
        axis: Some((DVec3::ZERO, DVec3::Z)),
        off_middle: 0.0,
        asked: Asked {
            pairs: 1,
            drawn: 1,
            magnetised: Magnetised::Parallel,
            span: None,
            two_layers: true,
            in_slot: TURNS,
            size: Some(size),
            off: 0.0,
            whole: false,
        },
        long: Some(LENGTH),
        copper: CopperOf {
            filled: 1.0,
            around_end: None,
            paths: 1,
        },
        sheets: None,
        current: CURRENT,
        advance: 0.0,
        speed: 1000.0,
        steps: 12,
        pictures: 1,
        range: None,
        slant: Slant::NONE,
        aside: 0.0,
        switches: None,
    };
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let r = compute_machine(&case, &mut watch)?;
    Ok(Run {
        elements: r.triangles,
        nodes: r.picture.nodes.len(),
        values: vec![
            1e3 * r.idle.linkage,
            r.loaded.torque,
            r.loaded.torque_of_work,
        ],
    })
}
