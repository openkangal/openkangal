// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fin cooled all around, from the one-dimensional fin equation. The fin
//! is thin against `k / h`, so the difference of the temperature across it,
//! which the equation leaves out, is far below the accepted error.

use crate::geometry::{rectangle, Part};
use crate::heat::{celsius, fluid, mean_at, run_of, HeatCase};
use crate::sample::near;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::heat::hand::{fin, Fin};
use kangal_analysis::heat::{FaceAction, HeatMaterial};

const WIDTH: f64 = 10.0;
const THICKNESS: f64 = 2.0;
const FIN: Fin = Fin {
    length: 60.0,
    section: WIDTH * THICKNESS,
    outline: 2.0 * (WIDTH + THICKNESS),
    conductivity: 180.0,
    film: 0.06,
    root: 90.0,
    around: 20.0,
};

pub fn problem() -> Problem {
    let by_hand = fin(&FIN);
    Problem {
        id: "fin-in-air",
        title: "Fin in moving air",
        physics: Physics::Thermal,
        about: "A flat aluminium fin, warm at its root and cooled by air on all other faces.",
        source: Source::ClosedForm("fin equation with a cooled tip"),
        inputs: vec![
            Input::new("length", FIN.length, "mm"),
            Input::new("width", WIDTH, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("conductivity", FIN.conductivity, "W/(m K)"),
            Input::new("film coefficient", 1000.0 * FIN.film, "W/(m² K)"),
            Input::new("temperature of the root", FIN.root, "°C"),
            Input::new("temperature of the air", FIN.around, "°C"),
        ],
        checks: vec![
            Check::theory("heat from the root", "W", 1e-3 * by_hand.heat, 0.005),
            Check::theory("temperature of the tip", "°C", by_hand.tip, 0.005),
        ],
        status: Status::Solved(Method {
            sizes: &[4.0, 2.5],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(FIN.length, WIDTH), THICKNESS)?;
    let mut c = HeatCase::default();
    let b = c.body(&part, HeatMaterial::new(FIN.conductivity), size)?;
    let cooled = [
        part.side(0)?,
        part.side(1)?,
        part.side(2)?,
        part.start()?,
        part.end()?,
    ];
    c.act(b, &cooled, fluid(FIN.film, FIN.around));
    c.act(
        b,
        &[part.side(3)?],
        FaceAction::Temperature(celsius(FIN.root)),
    );
    let r = c.steady()?;
    let tip = mean_at(&r.nodes, &r.temperature, "the tip", |p| {
        near(p.x, FIN.length)
    })?;
    Ok(run_of(
        r.elements,
        &r.nodes,
        vec![1e-3 * r.flows.conditions[1], tip],
    ))
}
