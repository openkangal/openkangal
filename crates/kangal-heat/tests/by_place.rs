// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures and heat that differ from place to place against answers by
//! hand (docs/design/values-by-place.md).

mod common;

use common::*;
use kangal_heat::*;

fn field(of: fn([f64; 3]) -> f64) -> PlaceField {
    PlaceField::new(move |p| Ok(of(p)))
}

/// A block 40 by 20 by 30 whose two ends have `300 + 2 y` and `400 + 2 y`: the
/// field `300 + 2.5 x + 2 y` conducts evenly, with the sides in y giving and
/// taking `2 k`.
#[test]
fn a_temperature_that_rises_along_a_face() {
    const K: f64 = 15.0;
    for parabolic in [false, true] {
        let mesh = block([0.0; 3], [40.0, 20.0, 30.0], [4, 2, 3], parabolic);
        let along = |to: f64| FaceAction::TemperatureBy(field(|p| 2.0 * p[1]), to.into());
        let heat = |q: f64| FaceAction::Flux(q.into());
        let model = HeatModel {
            bodies: vec![body("Block", mesh, HeatMaterial::new(K))],
            conditions: vec![
                act("Cold", 0, "x0", along(300.0)),
                act("Hot", 0, "x1", along(400.0)),
                act("Below", 0, "y0", heat(-2.0 * K)),
                act("Above", 0, "y1", heat(2.0 * K)),
            ],
            ..HeatModel::default()
        };
        let state = solve(&model);
        let nodes = model.bodies[0].mesh.nodes.iter();
        for (p, t) in nodes.zip(&state.temperature[0]) {
            near(*t, 300.0 + 2.5 * p[0] + 2.0 * p[1], 1e-9);
        }
    }
}

/// Heat `0.1 y` into one end, all of it out at the other, which is held: its
/// sum is `0.1 * 20^2 / 2 * 30`, three times that with a factor of 3.
#[test]
fn a_heat_that_grows_along_a_face() {
    let mesh = block([0.0; 3], [40.0, 20.0, 30.0], [4, 4, 3], false);
    let model = HeatModel {
        bodies: vec![body("Block", mesh, HeatMaterial::new(15.0))],
        conditions: vec![
            act(
                "Lamp",
                0,
                "x1",
                FaceAction::FluxBy(field(|p| 0.1 * p[1]), 3.0.into()),
            ),
            act("Cold", 0, "x0", held(300.0)),
        ],
        ..HeatModel::default()
    };
    let state = solve(&model);
    near(state.flows.conditions[0], 1800.0, 1e-9);
}

#[test]
fn a_place_without_a_value_is_named() {
    let mesh = block([0.0; 3], [40.0, 20.0, 30.0], [2, 2, 2], false);
    let none = PlaceField::new(|_| Err("no point is near".into()));
    let cold = field(|p| 10.0 - p[1]);
    for action in [
        FaceAction::FluxBy(none.clone(), 1.0.into()),
        FaceAction::TemperatureBy(none, 300.0.into()),
        // Below absolute zero.
        FaceAction::TemperatureBy(cold, 0.0.into()),
    ] {
        let model = HeatModel {
            bodies: vec![body("Block", mesh.clone(), HeatMaterial::new(15.0))],
            conditions: vec![
                act("Lamp", 0, "x1", action),
                act("Cold", 0, "x0", held(300.0)),
            ],
            ..HeatModel::default()
        };
        let why = steady(&model, &SolveOptions::default()).unwrap_err();
        assert!(why.to_string().contains("Lamp"), "{why}");
    }
}
