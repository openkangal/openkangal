// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plate heated from above and cooled by a slow stream below it: the flow
//! and the heat in the plate are computed by two solvers in turns.
//!
//! Far behind the inlet the temperatures rise evenly along the channel. Then
//! no heat runs along the plate that does not run on, each place passes what
//! it gets, and the film between a warm wall and an insulated one gives the
//! number 5.385 over twice the height (Shah and London 1978).

use crate::assembly::on;
use crate::engine::unwatched;
use crate::flow::{still, HIGH_X, HIGH_Y, LOW_X, LOW_Y};
use crate::geometry::{polygon, Part};
use crate::heat::{mean_at, HeatCase};
use crate::sample::near;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::heat::{
    settle_with_flow, FaceAction, HeatMaterial, WithFlowOptions, ZERO_CELSIUS,
};
use kangal_analysis::AnalysisError;
use kangal_field::{WallMap, WallPiece, WallState};
use kangal_flow::{
    blocks, ByPlace, Case, Condition, Entering, Fluid, Heat, Mesh, Velocity, Wall, WallHeat,
};
use std::sync::Arc;

/// mm
const LENGTH: f64 = 150.0;
const HEIGHT: f64 = 10.0;
const THICKNESS: f64 = 5.0;
const WIDTH: f64 = 2.0;
/// Where the temperature is read.
const AT: f64 = 100.0;
/// m/s, the mean.
const SPEED: f64 = 0.01;
/// kg/m³, Pa s, W/(m K), J/(kg K)
const FLUID: Fluid = Fluid {
    density: 1000.0,
    viscosity: 2e-3,
    conductivity: 0.6,
    heat_capacity: 300.0,
    expansion: 0.0,
};
/// W/(m K)
const PLATE: f64 = 1.0;
/// mW/mm²
const FLUX: f64 = 1.0;
const ENTERS: f64 = 20.0;
const NUSSELT: f64 = 5.385;

/// °C: what flows by, the wall, and the heated side at [`AT`].
fn by_hand() -> [f64; 3] {
    let flows = FLUID.density * SPEED * 1e-3 * HEIGHT * FLUID.heat_capacity;
    let bulk = ENTERS + 1e3 * FLUX * 1e-3 * AT / flows;
    let film = NUSSELT * FLUID.conductivity / (2e-3 * HEIGHT);
    let wall = bulk + 1e3 * FLUX / film;
    [bulk, wall, wall + FLUX * THICKNESS / PLATE]
}

pub fn problem() -> Problem {
    let [bulk, wall, top] = by_hand();
    Problem {
        id: "plate-over-channel",
        title: "Heated plate over a stream",
        physics: Physics::Thermal,
        about: "A plate of 5 mm heated by 1000 W/m² from above closes a channel of 10 mm in which a liquid flows at 10 mm/s; the other wall is insulated. The rise over the liquid that enters, 100 mm behind the inlet.",
        source: Source::ClosedForm("Shah and London, with the plate in a row"),
        inputs: vec![
            Input::new("conductivity of the plate", PLATE, "W/(m K)"),
            Input::new("conductivity of the liquid", FLUID.conductivity, "W/(m K)"),
            Input::new("Reynolds number", 50.0, ""),
            Input::new("Prandtl number", 1.0, ""),
            Input::new("rise of the liquid", bulk - ENTERS, "K"),
        ],
        checks: vec![
            Check::theory("rise of the wetted side", "K", wall - ENTERS, 0.02),
            Check::theory("rise of the heated side", "K", top - ENTERS, 0.02),
        ],
        status: Status::Solved(Method {
            // The last one is half of the judged one: for the order of the table.
            sizes: &[2.0, 1.0, 0.7, 0.5],
            judged_from: 1,
            solve,
        }),
    }
}

/// `size`: of the cells across the channel; the elements are as large.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let profile = [
        [0.0, HEIGHT],
        [LENGTH, HEIGHT],
        [LENGTH, HEIGHT + THICKNESS],
        [0.0, HEIGHT + THICKNESS],
    ];
    let part = Part::extruded(&polygon(&profile), WIDTH)?;
    let mut c = HeatCase::default();
    let b = c.body(&part, HeatMaterial::new(PLATE), 2.0 * size)?;
    let wet = part.side(0)?;
    c.act(b, &[part.side(2)?], FaceAction::Flux(FLUX.into()));
    // Replaced by the films of the flow.
    c.act(b, &[wet], FaceAction::Flux(0.0.into()));

    let rows = (HEIGHT / size).round() as usize;
    let along = (LENGTH / (2.0 * size)).round() as usize;
    let mesh = blocks([along, rows, 1], [false, false, true], |p| {
        1e-3 * DVec3::new(LENGTH * p.x, HEIGHT * p.y, WIDTH * p.z)
    });
    let key = on(b, wet);
    let key = (key.body as u32, key.face as u32);
    let mut flow = |wall: &WallState| {
        stream(&mesh, wall, key).map_err(|e| AnalysisError::Solve(e.to_string()))
    };
    let found = unwatched(|w| {
        let begin = ENTERS + ZERO_CELSIUS + 5.0;
        let options = WithFlowOptions::default();
        settle_with_flow(&c.structure, 1, &c.meshed(), begin, &options, w, &mut flow)
    })?;
    println!(
        "on flow and plate: {} rounds, {:.3e} mW left of {:.3e}",
        found.changes.len(),
        found.left,
        found.heat.flows.conditions[0]
    );
    let rise = |y: f64, what| -> Result<f64, VerifyError> {
        // The mean of the nodes about the place: the rise is even.
        let there = |p: DVec3| near(p.y, y) && (p.x - AT).abs() < 6.0;
        Ok(mean_at(&found.heat.nodes, &found.heat.temperature, what, there)? - ENTERS)
    };
    let values = vec![
        rise(HEIGHT, "the wetted side")?,
        rise(HEIGHT + THICKNESS, "the heated side")?,
    ];
    Ok(Run {
        elements: found.heat.elements + mesh.cells(),
        nodes: found.heat.nodes.len(),
        values,
    })
}

/// The films of the stream below the plate whose temperature is `wall`.
fn stream(
    mesh: &Mesh,
    wall: &WallState,
    (body, face): (u32, u32),
) -> Result<WallState, VerifyError> {
    let map = WallMap::new(wall);
    let warm = ByPlace(Arc::new(move |p: DVec3| {
        let found = map.at(body, face, (1e3 * p).to_array());
        found.map_or(f64::NAN, |v| v.temperature - ZERO_CELSIUS)
    }));
    let enters = Entering {
        temperature: ENTERS,
        ..Entering::default()
    };
    let speed = |p: DVec3| {
        let y = 1e3 * p.y / HEIGHT;
        DVec3::X * (6.0 * SPEED * y * (1.0 - y))
    };
    let mut case = Case::new(FLUID)
        .with(
            LOW_X,
            Condition::Velocity(Velocity::Field(Arc::new(speed)), enters),
        )
        .with(HIGH_X, Condition::Pressure(0.0, enters))
        .with(LOW_Y, still())
        .with(
            HIGH_Y,
            Condition::Wall(Wall {
                heat: WallHeat::TemperatureBy(warm),
                ..Wall::default()
            }),
        );
    case.heat = Heat::Carried;
    let flow = crate::flow::steady(mesh, &case)?;
    let mut out = WallState::default();
    for w in flow.walls.iter().filter(|w| w.place == HIGH_Y) {
        out.pieces.push(WallPiece {
            body,
            face,
            centre: (1e3 * w.centre).to_array(),
            area: (-1e6 * w.area).to_array(),
        });
        out.temperature.push(w.temperature + ZERO_CELSIUS);
        out.around.push(w.fluid_temperature + ZERO_CELSIUS);
        out.flux.push(-1e-3 * w.heat);
        out.film.push(1e-3 * w.film);
    }
    Ok(out)
}
