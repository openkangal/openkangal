// SPDX-License-Identifier: AGPL-3.0-or-later
//! A slice of a coaxial line with PTFE between both conductors:
//! `C = 2 π ε0 ε / ln(b / a)` per length, `Z = Z0 ln(b / a) / (2 π √ε)`.

use super::{LIGHT, Z_0};
use crate::engine::unwatched;
use crate::geometry::{circle, polygon, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::electro::{Cut, Insulator, MadeOf, SpaceRoom};
use kangal_analysis::waves::{conductor_matrix, Conductor, ConductorCase};
use kangal_analysis::MeshSpec;
use std::f64::consts::TAU;

const INNER: f64 = 1.0;
const OUTER: f64 = 3.3;
const OUTSIDE: f64 = 4.0;
const LENGTH: f64 = 1.5;
const PERMITTIVITY: f64 = 2.05;

pub fn problem() -> Problem {
    let turns = (OUTER / INNER).ln() / TAU;
    let capacitance = PERMITTIVITY * LENGTH / (Z_0 * LIGHT * turns);
    Problem {
        id: "coaxial-line-wave",
        title: "Slice of a coaxial line",
        physics: Physics::Waves,
        about: "Two round conductors with an insulator between them, between two flat ends of the room: the line goes on without end.",
        source: Source::ClosedForm("the law of Gauss around the inner conductor"),
        inputs: vec![
            Input::new("radius of the inner conductor", INNER, "mm"),
            Input::new("radius inside the outer one", OUTER, "mm"),
            Input::new("length of the slice", LENGTH, "mm"),
            Input::new("permittivity", PERMITTIVITY, ""),
        ],
        checks: vec![
            Check::exact("capacitance", "pF", 1e12 * capacitance, 0.01),
            Check::exact(
                "wave impedance",
                "ohm",
                Z_0 * turns / PERMITTIVITY.sqrt(),
                0.01,
            ),
        ],
        status: Status::Solved(Method {
            sizes: &[1.5, 1.0, 0.7],
            judged_from: 1,
            solve,
        }),
    }
}

fn ring(from: f64, to: f64) -> Result<Part, VerifyError> {
    let section = [[from, 0.0], [to, 0.0], [to, LENGTH], [from, LENGTH]];
    Part::turned(&polygon(&section), TAU)
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let parts = [
        Part::extruded(&[circle(0.0, 0.0, INNER)], LENGTH)?,
        ring(INNER, OUTER)?,
        ring(OUTER, OUTSIDE)?,
    ];
    let ptfe = Insulator {
        permittivity: PERMITTIVITY,
        ..Insulator::default()
    };
    let made_of = [
        MadeOf::Conductor,
        MadeOf::Insulator(ptfe),
        MadeOf::Conductor,
    ];
    let names = ["Inner", "Insulator", "Outer"];
    let bodies = parts.iter().zip(made_of).zip(names);
    let bodies = bodies.map(|((part, made_of), name)| Conductor {
        name: name.into(),
        solid: &part.solid,
        mesh: MeshSpec::of_size(size),
        made_of,
        resistivity: None,
        permeability: 1.0,
    });
    let case = ConductorCase {
        bodies: bodies.collect(),
        starts: Vec::new(),
        ends: Vec::new(),
        room: SpaceRoom {
            cuts: [Cut::Not, Cut::Not, Cut::Both],
            ..SpaceRoom::default()
        },
        around: Insulator::default(),
        second_order: true,
    };
    let r = unwatched(|w| conductor_matrix(&case, None, w))?;
    let line = r.line.map(|l| (l.capacitance, l.impedance));
    let (capacitance, impedance) = line.unwrap_or_default();
    Ok(Run {
        elements: r.electric.elements,
        nodes: r.electric.mesh_nodes,
        values: vec![1e12 * capacitance, impedance],
    })
}
