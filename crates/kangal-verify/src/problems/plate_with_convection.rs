// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plate with one hot and two cooled edges: the published benchmark
//! NAFEMS T4.
//!
//! 0.6 by 1 m, 52 W/(m·K); the lower edge at 100 °C, the left one closed, the
//! others in air of 0 °C with 750 W/(m²·K). At 0.2 m up the right edge the
//! target is 18.25 °C, close to the corner where the edge stops being hot.

use crate::geometry::{rectangle, Part};
use crate::heat::{celsius, fluid, mean_at, run_of, HeatCase};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::heat::{FaceAction, HeatMaterial};

const WIDTH: f64 = 600.0;
const HEIGHT: f64 = 1000.0;
const THICKNESS: f64 = 50.0;
const UP: f64 = 200.0;

pub fn problem() -> Problem {
    Problem {
        id: "nafems-t4",
        title: "Plate with cooled edges",
        physics: Physics::Thermal,
        about: "NAFEMS T4: steady heat flow in a rectangle with one side at a given temperature and two sides cooled by convection.",
        source: Source::Benchmark("NAFEMS T4"),
        inputs: vec![
            Input::new("width", WIDTH, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("conductivity", 52.0, "W/(m K)"),
            Input::new("film coefficient", 750.0, "W/(m² K)"),
        ],
        checks: vec![Check::theory("temperature at point E", "°C", 18.25, 0.01)],
        status: Status::Solved(Method {
            sizes: &[80.0, 50.0, 30.0],
            judged_from: 1,
            solve,
        }),
    }
}

/// The point need not be a node: a parabola through the nodes of the edge
/// near it gives the value there.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(WIDTH, HEIGHT), THICKNESS)?;
    let mut c = HeatCase::default();
    let b = c.body(&part, HeatMaterial::new(52.0), size)?;
    c.act(b, &[part.side(1)?, part.side(2)?], fluid(0.75, 0.0));
    c.act(b, &[part.side(0)?], FaceAction::Temperature(celsius(100.0)));
    let r = c.steady()?;
    let edge = (r.nodes.iter().zip(&r.temperature))
        .filter(|(p, _)| crate::sample::near(p.x, WIDTH) && (p.y - UP).abs() < 1.5 * size);
    let rows: Vec<_> = edge
        .map(|(p, t)| ([1.0, p.y - UP, (p.y - UP).powi(2)], *t))
        .collect();
    let [at, _, _] =
        crate::fit::least_squares(&rows).ok_or(VerifyError::NothingToMeasure("the right edge"))?;
    let value = mean_at(&r.nodes[..1], &[at], "point E", |_| true)?;
    Ok(run_of(r.elements, &r.nodes, vec![value]))
}
