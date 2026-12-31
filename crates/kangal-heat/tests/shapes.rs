// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat in meshes of bricks, wedges and pyramids
//! (docs/design/element-shapes.md, "In the studies").

mod common;

use common::*;
use kangal_field::generate::{box_mixed, linspace, Cell};
use kangal_field::Mesh;
use kangal_heat::*;

/// Every node set of the box as a side set of the same name.
fn with_sides(mut mesh: Mesh) -> Mesh {
    let faces = mesh.outer_faces();
    for (name, nodes) in mesh.node_sets.clone() {
        let on = |(e, f): &(u32, u8)| {
            let own = mesh.face_nodes(*e as usize, *f as usize).unwrap();
            own.iter().all(|n| nodes.contains(n))
        };
        let sides = faces.iter().copied().filter(on).collect();
        mesh.side_sets.insert(name, sides);
    }
    mesh
}

/// A bar of 4 x 2 x 2 cells from `x` to `x + 20` with the shapes `kinds` one
/// after the other along it, its inside pushed out of place.
fn bar(x: f64, kinds: [Cell; 4], parabolic: bool) -> Mesh {
    let half = linspace(0.0, 10.0, 2);
    let mesh = box_mixed(&linspace(0.0, 20.0, 4), &half, &half, |[i, _, _]| kinds[i]);
    let mut mesh = with_sides(mesh);
    if parabolic {
        mesh = mesh.to_parabolic();
    }
    mesh.map_nodes(|[a, y, z]| {
        let bow = a * (20.0 - a) * y * (10.0 - y) * z * (10.0 - z) / 62_500.0;
        [x + a + 0.4 * bow, y - 0.3 * bow, z + 0.2 * bow]
    });
    mesh
}

const ALL: [Cell; 4] = [Cell::Brick, Cell::Wedges, Cell::Joint, Cell::Tets];

/// Hot at one end, cold at the other: the temperature falls evenly whatever
/// the elements are, and the flux is the same everywhere.
#[test]
fn an_even_slope_goes_through_every_shape() {
    for kinds in [ALL, [Cell::Brick; 4], [Cell::Wedges; 4], [Cell::Joint; 4]] {
        for parabolic in [false, true] {
            let model = HeatModel {
                bodies: vec![body(
                    "Bar",
                    bar(0.0, kinds, parabolic),
                    HeatMaterial::new(16.0),
                )],
                conditions: vec![
                    act("Hot", 0, "x0", held(500.0)),
                    act("Cold", 0, "x1", held(300.0)),
                ],
                ..HeatModel::default()
            };
            let state = solve(&model);
            let nodes = &model.bodies[0].mesh.nodes;
            for (t, p) in state.temperature[0].iter().zip(nodes) {
                assert!((t - (500.0 - 10.0 * p[0])).abs() < 1e-8, "{kinds:?} {p:?}");
            }
            for q in &state.flux[0] {
                near(q[0], 160.0, 1e-9);
            }
            assert!(state.quality.flux_error < 1e-8);
        }
    }
}

/// Bricks against tetrahedra whose faces do not match, with and without a
/// resistance between them.
#[test]
fn heat_passes_between_bricks_and_tetrahedra() {
    for (pass, own) in [(Pass::Perfect, 0.0), (Pass::Conductance(2.0), 0.5)] {
        for parabolic in [false, true] {
            let second = block([20.0, 0.0, 0.0], [50.0, 10.0, 10.0], [4, 3, 3], parabolic);
            let first = bar(0.0, [Cell::Brick; 4], parabolic);
            let model = HeatModel {
                bodies: vec![
                    body("Copper", first, HeatMaterial::new(380.0)),
                    body("Steel", second, HeatMaterial::new(16.0)),
                ],
                conditions: vec![
                    act("Hot", 0, "x0", held(500.0)),
                    act("Cold", 1, "x1", held(300.0)),
                ],
                contacts: vec![contact(
                    Face::new(0, "x1"),
                    Face::new(1, "x0"),
                    pass.clone(),
                )],
                ..HeatModel::default()
            };
            let q = 200.0 / (20.0 / 380.0 + 30.0 / 16.0 + own);
            let state = solve(&model);
            near(state.flows.contacts[0].heat, 100.0 * q, 1e-9);
            near(state.flows.contacts[0].area, 100.0, 1e-9);
        }
    }
}

/// A film on the four-sided faces of bricks: the heat through a wall.
#[test]
fn a_film_on_bricks_gives_the_heat_through_the_wall() {
    for parabolic in [false, true] {
        let model = HeatModel {
            bodies: vec![body(
                "Wall",
                bar(0.0, [Cell::Brick; 4], parabolic),
                HeatMaterial::new(16.0),
            )],
            conditions: vec![
                act("Gas", 0, "x0", fluid(0.5, 900.0)),
                act("Water", 0, "x1", fluid(4.0, 300.0)),
            ],
            ..HeatModel::default()
        };
        let q = 600.0 / (1.0 / 0.5 + 20.0 / 16.0 + 1.0 / 4.0);
        near(solve(&model).flows.conditions[0], 100.0 * q, 1e-9);
    }
}

/// Over time the elements with middle nodes are cut in pieces. A body that is
/// even inside follows one exponential; the answer keeps the nodes it was
/// given.
#[test]
fn a_body_of_all_shapes_cools_evenly() {
    let (capacity, film, area) = (3.5, 0.05, 1000.0);
    let material = HeatMaterial::new(1e5).with_capacity(capacity);
    for parabolic in [false, true] {
        let mesh = bar(0.0, ALL, parabolic);
        let nodes = mesh.nodes.len();
        let sides = ["x0", "x1", "y0", "y1", "z0", "z1"];
        let model = HeatModel {
            bodies: vec![body("Block", mesh, material.clone())],
            conditions: sides.map(|s| act(s, 0, s, fluid(film, 300.0))).to_vec(),
            ..HeatModel::default()
        };
        // Heat stored for a kelvin over heat lost for a kelvin.
        let time = capacity * 2000.0 / (film * area);
        // Steps that may each be off by a thousandth of the 100 K, as they may by
        // themselves, are 19 here and end 0.9 % too low (worked out apart with the
        // two stages by hand); these are 37 and end 0.05 % too low.
        let mut span = span(2.0 * time, 400.0);
        span.size.accuracy = Some(1e-3);
        let history = run(&model, &span);
        let last = history.temperature[0].values(history.temperature[0].len() - 1);
        assert_eq!(last.len(), nodes);
        for t in last.iter() {
            near(t - 300.0, 100.0 * (-2.0f64).exp(), 1e-3);
        }
    }
}
