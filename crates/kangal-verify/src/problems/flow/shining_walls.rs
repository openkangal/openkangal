// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that shine at each other, and at a grey gas between them.
//!
//! Two wide plates of `e1`, `e2` pass `s (T1⁴ - T2⁴) / (1/e1 + 1/e2 - 1)`. A wall warmed by a
//! film from behind that sees only a colder black one has the temperature at which the film
//! brings what it shines; one in the sun that at which film and shine take the sun away. Gas
//! that swallows the part `a` of light on each metre lets `1 / (1 + 3/4 a L)` of the heat of
//! clear gas through between black plates, by the mean over all directions; the full integral
//! gives 0.5534 instead of 0.5714 at `a L = 1`.

use crate::flow::{run, steady};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_flow::{
    blocks, Case, Condition, Flow, Fluid, Heat, Mesh, Patches, Piece, Place, Shine, ShineBy, Wall,
    WallHeat,
};
use std::sync::Arc;

const LOW: Place = Place::Side(2);
const HIGH: Place = Place::Side(3);
const SIGMA: f64 = 5.670_374_419e-8;
const HOT: f64 = 400.0;
const COLD: f64 = 300.0;

pub fn clear() -> Problem {
    Problem {
        id: "walls-that-shine",
        title: "Walls that shine through clear air",
        physics: Physics::Flow,
        about: "Heat between two wide plates of 0.8 and 0.5 at 400 and 300 K; the temperature of a wall of 0.9 with 350 K behind a film of 5 W/(m² K) that sees 300 K; that of a plate which takes 0.9 of 800 W/m² of sun, with a film of 10 W/(m² K) and an open view at 300 K.",
        source: Source::ClosedForm("grey walls that shine evenly to all sides"),
        inputs: vec![
            Input::new("warm plate", HOT, "K"),
            Input::new("cold plate", COLD, "K"),
        ],
        checks: vec![
            Check::exact("heat between the plates", "W/m²", 441.0291, 0.005),
            Check::exact("wall before a film", "K", 322.4010, 0.001),
            Check::exact("plate in the sun", "K", 342.8356, 0.001),
        ],
        status: Status::Solved(Method {
            sizes: &[250.0, 125.0],
            judged_from: 0,
            solve: solve_clear,
        }),
    }
}

pub fn smoke() -> Problem {
    Problem {
        id: "gas-that-swallows-light",
        title: "Grey gas between black plates",
        physics: Physics::Flow,
        about: "Gas at rest that swallows light between black plates at 400 and 300 K, 1 m apart; the heat over that of clear gas where light gets 1 m and 0.2 m far.",
        source: Source::ClosedForm("the mean over all directions between two plates"),
        inputs: vec![
            Input::new("warm plate", HOT, "K"),
            Input::new("cold plate", COLD, "K"),
        ],
        checks: vec![
            Check::exact("part of the heat, 1 m", "", 1.0 / 1.75, 0.01),
            Check::exact("part of the heat, 0.2 m", "", 1.0 / 4.75, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[50.0, 25.0],
            judged_from: 0,
            solve: solve_smoke,
        }),
    }
}

fn gap(size: f64) -> Mesh {
    let rows = (1000.0 / size).round() as usize;
    blocks([1, rows, 1], [true, false, true], |p| p)
}

/// At rest, and conducts next to nothing.
fn between(low: WallHeat, high: WallHeat, shine: Shine) -> Case {
    let empty = Fluid {
        density: 1.0,
        viscosity: 1e-3,
        conductivity: 1e-9,
        heat_capacity: 1.0,
        expansion: 0.0,
    };
    let wall = |heat| {
        Condition::Wall(Wall {
            heat,
            ..Wall::default()
        })
    };
    let mut out = Case::new(empty).with(LOW, wall(low)).with(HIGH, wall(high));
    out.heat = Heat::Carried;
    out.shine = Some(Arc::new(shine));
    out
}

/// `sees`: how much of its view the other wall fills; the rest is open.
fn facing(mesh: &Mesh, takes: [f64; 2], sees: f64, sun: f64) -> Shine {
    let which = |place: Place| usize::from(place == HIGH);
    let of = || mesh.bounds.iter().map(|b| which(b.place));
    Shine {
        zero: 0.0,
        pieces: of().map(|k| Piece::Wall(takes[k])).collect(),
        sun: of().map(|k| if k == 0 { sun } else { 0.0 }).collect(),
        by: ShineBy::Faces(Patches {
            of: of().map(|k| k as u32).collect(),
            own: vec![1.0; 2],
            seen: Arc::new(vec![0.0, sees, sees, 0.0]),
            outside: vec![1.0 - sees; 2],
            around: COLD,
            shines: takes.to_vec(),
            given: vec![None; 2],
        }),
    }
}

fn at(flow: &Flow, place: Place) -> Result<(f64, f64), VerifyError> {
    let wall = flow.walls.iter().find(|w| w.place == place);
    let wall = wall.ok_or(VerifyError::NothingToMeasure("a wall"))?;
    Ok((wall.temperature, wall.shine))
}

fn solve_clear(size: f64) -> Result<Run, VerifyError> {
    let mesh = gap(size);
    let held = WallHeat::Temperature;
    let plates = between(held(HOT), held(COLD), facing(&mesh, [0.8, 0.5], 1.0, 0.0));
    let film = WallHeat::Film(5.0, 350.0);
    let before = between(film, held(COLD), facing(&mesh, [0.9, 1.0], 1.0, 0.0));
    let film = WallHeat::Film(10.0, COLD);
    let sunny = between(
        film,
        WallHeat::Insulated,
        facing(&mesh, [0.9, 0.0], 0.0, 0.9 * 800.0),
    );
    let heat = at(&steady(&mesh, &plates)?, HIGH)?.1;
    let warm = at(&steady(&mesh, &before)?, LOW)?.0;
    let sunny = at(&steady(&mesh, &sunny)?, LOW)?.0;
    Ok(run(&mesh, vec![heat, warm, sunny]))
}

fn solve_smoke(size: f64) -> Result<Run, VerifyError> {
    let mesh = gap(size);
    let clear = SIGMA * (HOT.powi(4) - COLD.powi(4));
    let mut out = Vec::new();
    for swallows in [1.0, 5.0] {
        let shine = Shine {
            zero: 0.0,
            pieces: vec![Piece::Wall(1.0); mesh.bounds.len()],
            sun: Vec::new(),
            by: ShineBy::Gas(swallows),
        };
        let held = WallHeat::Temperature;
        let flow = steady(&mesh, &between(held(HOT), held(COLD), shine))?;
        out.push(at(&flow, HIGH)?.1 / clear);
    }
    Ok(run(&mesh, out))
}
