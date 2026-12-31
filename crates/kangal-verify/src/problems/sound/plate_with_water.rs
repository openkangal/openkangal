// SPDX-License-Identifier: AGPL-3.0-or-later
//! A strip of a plate at the bottom of a basin, dry and under water.
//!
//! Between planes of symmetry the plate bends as `cos(k x)`, `k = pi/l`. The
//! water above it follows without being compressed: with no pressure on its
//! surface at the height `h` it adds the mass `rho tanh(kh)/k` to each piece
//! of the plate (H. Lamb, Hydrodynamics, 1932, section 257, turned around).
//! With `D = E t³ / (12 (1 - nu²))` of the wide plate
//! `w² = D k⁴ / (rho_s t + rho tanh(kh)/k)`.

use super::super::with_steel;
use crate::engine::{DENSITY as STEEL, POISSON, YOUNG};
use crate::sound::run_of;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::sound::Swung;
use kangal_fe::loaded::{Subject, Swinging};
use kangal_fe::{Material, Restraint, SolveOptions};
use kangal_sound::hand::boxed;
use kangal_sound::together::{common_modes, Filling, Walls, Wet};
use kangal_sound::{Medium, Space};
use std::f64::consts::{PI, TAU};

const LENGTH: f64 = 200.0;
const WIDTH: f64 = 10.0;
const THICK: f64 = 4.0;
const DEPTH: f64 = 100.0;
/// t/mm³ and mm/s.
const WATER: [f64; 2] = [1e-9, 1.48e6];

pub fn problem() -> Problem {
    let k = PI / LENGTH;
    let bending = YOUNG * THICK.powi(3) / (12.0 * (1.0 - POISSON * POISSON)) * k.powi(4);
    let dry = STEEL * THICK;
    let wet = dry + WATER[0] * (k * DEPTH).tanh() / k;
    let frequency = |mass: f64| (bending / mass).sqrt() / TAU;
    Problem {
        id: "plate-with-water",
        title: "A plate under water",
        physics: Physics::Sound,
        about: "A strip of a steel plate between planes of symmetry, held along its middle line, without and with water above it.",
        source: Source::ClosedForm("Kirchhoff's plate and the flow of water that is not compressed"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("thickness", THICK, "mm"),
            Input::new("height of the water", DEPTH, "mm"),
            Input::new("density of the water", WATER[0], "t/mm³"),
            Input::new("speed of sound in it", WATER[1], "mm/s"),
            Input::new("density of the plate", STEEL, "t/mm³"),
        ]),
        checks: vec![
            Check::theory("first frequency under water", "Hz", frequency(wet), 0.01),
            Check::theory("first frequency without water", "Hz", frequency(dry), 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[25.0, 12.5],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let cells = |l: f64| kangal_field::generate::linspace(0.0, l, (l / size).ceil() as usize);
    // Two elements through the thickness, so that its middle has nodes.
    let layers = [-THICK, -0.5 * THICK, 0.0];
    let plate = kangal_sound::hand::box_with_sides(&cells(LENGTH), &cells(WIDTH), &layers);
    let plate = plate.to_tet10();
    let mut problem = kangal_fe::Problem::new(Material {
        e: YOUNG,
        nu: POISSON,
    });
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    for (n, [x, y, z]) in plate.nodes.iter().enumerate() {
        let ends = near(*x, 0.0) || near(*x, LENGTH);
        let sides = near(*y, 0.0) || near(*y, WIDTH);
        let line = near(*x, 0.5 * LENGTH) && near(*z, -0.5 * THICK);
        for (dof, held) in [ends, sides, line].into_iter().enumerate() {
            if held {
                problem.restraints.push(Restraint {
                    node: n as u32,
                    dof: dof as u8,
                    value: 0.0,
                });
            }
        }
    }
    let subject = Subject::One {
        mesh: &plate,
        problem: &problem,
    };
    let engine = |e: String| VerifyError::Engine(e);
    let part = Swinging::new(subject, &[STEEL], None, &SolveOptions::default());
    let part = Swung(part.map_err(|e| engine(format!("{e:?}")))?);
    let modes = kangal_fe::modes(&plate, &problem, STEEL, 1, &SolveOptions::default())?;

    let water = boxed([LENGTH, WIDTH, DEPTH], size).to_tet10();
    let space = Space::of(&water, Medium::new(WATER[0], WATER[1]), &|| false)?;
    let wall = Walls {
        mesh: &plate,
        faces: &plate.side_sets["z1"],
    };
    let bottom = space.faces("z0")?.to_vec();
    let wet = Wet::of(&space, &bottom, &[wall], 1e-3)?;
    let filling = Filling {
        space: &space,
        wet: &wet,
        open: &space.nodes_on(space.faces("z1")?),
        surface: None,
    };
    let common = common_modes(&part, &filling, 1, &|| false)?;
    let values = vec![common[0].frequency, modes.modes[0].omega2.sqrt() / TAU];
    Ok(run_of(&water, values))
}
