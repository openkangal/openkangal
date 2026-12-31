// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin layers on faces, and streams that grow warmer on their way
//! (docs/design/heat.md, "Thin layers", "Streams in channels").

mod common;

use common::*;
use kangal_heat::*;

fn layer(thickness: f64, k: f64, capacity: f64) -> Layer {
    Layer {
        thickness,
        through: k,
        along: k,
        capacity,
    }
}

/// A block of 10 mm at 80 °C below with two layers on top in air of 20 °C.
#[test]
fn an_even_layered_wall_is_exact() {
    for parabolic in [false, true] {
        let mesh = block([0.0; 3], [10.0; 3], [2, 2, 2], parabolic);
        let film = 0.01;
        let model = HeatModel {
            bodies: vec![body("Wall", mesh, HeatMaterial::new(50.0))],
            conditions: vec![
                act("Hot", 0, "z0", held(353.15)),
                act("Air", 0, "z1", fluid(film, 293.15)),
            ],
            coats: vec![Coat {
                name: "Lining".into(),
                faces: vec![Face::new(0, "z1")],
                layers: vec![layer(1.0, 0.2, 0.0), layer(10.0, 0.04, 0.0)],
                conditions: vec![1],
            }],
            ..HeatModel::default()
        };
        let s = solve(&model);
        let whole = 10.0 / 50.0 + 1.0 / 0.2 + 10.0 / 0.04 + 1.0 / film;
        let flux = 60.0 / whole;
        near(s.flows.conditions[0], 100.0 * flux, 1e-9);
        near(s.flows.conditions[1], -100.0 * flux, 1e-9);
        let outside = 293.15 + flux / film;
        near(s.outside[0][0], outside, 1e-9);
        near(s.outside[0][1], outside, 1e-9);
    }
}

/// A thin plate that takes heat at one end and loses it on its face: a fin of
/// steel with a layer of copper, against the same by hand. Most of the heat
/// goes along the layer.
#[test]
fn a_layer_conducts_along_itself() {
    let (long, thick) = (100.0, 1.0);
    let mesh = block([0.0; 3], [long, 2.0, thick], [100, 1, 1], true);
    let film = 0.005;
    let model = HeatModel {
        bodies: vec![body("Fin", mesh, HeatMaterial::new(50.0))],
        conditions: vec![
            act("Root", 0, "x0", held(100.0)),
            act("Air", 0, "z1", fluid(film, 0.0)),
        ],
        coats: vec![Coat {
            name: "Copper".into(),
            faces: vec![Face::new(0, "z1")],
            layers: vec![layer(0.5, 400.0, 0.0)],
            conditions: vec![1],
        }],
        ..HeatModel::default()
    };
    let s = solve(&model);
    // The end of the layer at the root is not held, only the steel below it.
    let along = 50.0 * thick + 400.0 * 0.5;
    let m = (film / along).sqrt();
    let want = 2.0 * along * m * 100.0 * (m * long).tanh();
    near(s.flows.conditions[0], want, 0.01);
}

/// The heat a layer takes up counts in the balance.
#[test]
fn a_layer_stores_heat() {
    let mesh = block([0.0; 3], [10.0; 3], [1, 1, 1], true);
    let own = HeatMaterial::new(1e4).with_capacity(2.0);
    let model = HeatModel {
        bodies: vec![body("Block", mesh, own)],
        conditions: vec![act("Heater", 0, "z1", FaceAction::Flow(1000.0.into()))],
        coats: vec![Coat {
            name: "Coat".into(),
            faces: vec![Face::new(0, "z1")],
            layers: vec![layer(2.0, 1e4, 5.0)],
            conditions: vec![0],
        }],
        ..HeatModel::default()
    };
    let h = run(&model, &span(30.0, 300.0));
    // 1 W for 30 s into 2000 and 1000 mJ/K.
    let last = h.steps.last().unwrap();
    near(last.lowest, 310.0, 1e-4);
    near(h.stored, 30_000.0, 1e-6);
}

/// Water through a bore: 0.02 kg/s, 5000 W/(m²·K), a wall of 80 °C.
fn channel(wall: FaceAction, pieces: usize) -> HeatState {
    let mesh = tube(4.0, 6.0, 300.0, [1, 6, 30], true);
    // A quarter of the bore, so a quarter of the flow.
    let model = HeatModel {
        bodies: vec![body("Pipe", mesh, HeatMaterial::new(1e6))],
        conditions: vec![
            act("Wall", 0, "x1", wall),
            act(
                "Water",
                0,
                "x0",
                FaceAction::Stream(Stream {
                    path: vec![[0.0; 3], [0.0, 0.0, 300.0]],
                    carries: (0.25 * 0.02 * 4180.0 * 1e3).into(),
                    film: 5.0.into(),
                    enters: 293.15.into(),
                    pieces,
                }),
            ),
        ],
        ..HeatModel::default()
    };
    solve(&model)
}

#[test]
fn a_stream_grows_warmer_as_a_formula_says() {
    for pieces in [1, 5, 50] {
        let s = channel(held(353.15), pieces);
        near(s.leaves[1].unwrap() - 273.15, 41.7785, 2e-3);
        near(-s.flows.conditions[1], 0.25 * 1820.6824e3, 5e-3);
    }
    // Any heat that goes in comes out with it.
    let s = channel(FaceAction::Flow(0.25e6.into()), 30);
    near(s.leaves[1].unwrap() - 273.15, 31.9617, 1e-5);
}

#[test]
fn layers_and_streams_that_cannot_be_are_refused() {
    let model = |coat: Layer, flows: f64| HeatModel {
        bodies: vec![body(
            "Wall",
            block([0.0; 3], [10.0; 3], [1, 1, 1], false),
            HeatMaterial::new(50.0),
        )],
        conditions: vec![act(
            "Water",
            0,
            "z1",
            FaceAction::Stream(Stream {
                path: vec![[0.0, 0.0, 10.0], [10.0, 0.0, 10.0]],
                carries: flows.into(),
                film: 1.0.into(),
                enters: 300.0.into(),
                pieces: 4,
            }),
        )],
        coats: vec![Coat {
            name: "Paint".into(),
            faces: vec![Face::new(0, "z1")],
            layers: vec![coat],
            conditions: vec![0],
        }],
        ..HeatModel::default()
    };
    let refused = |m: &HeatModel| steady(m, &SolveOptions::default()).is_err();
    assert!(!refused(&model(layer(0.1, 0.2, 0.0), 1e3)));
    assert!(refused(&model(layer(0.0, 0.2, 0.0), 1e3)));
    assert!(refused(&model(layer(0.1, 0.2, 0.0), 0.0)));
}
