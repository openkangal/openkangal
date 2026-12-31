// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes and models the tests are made of.
#![allow(dead_code)]

use kangal_field::generate::{box_tet4, linspace};
use kangal_field::{Mesh, TET_FACES};
use kangal_heat::*;
use std::borrow::Cow;

pub fn near(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() <= part * b.abs(), "{a} is not {b}");
}

/// Every node set of the box as a side set of the same name.
fn with_sides(mut mesh: Mesh) -> Mesh {
    let faces = mesh.boundary_faces(0);
    for (name, nodes) in mesh.node_sets.clone() {
        let on = |(e, f): &(usize, usize)| {
            let conn = mesh.blocks[0].element(*e);
            TET_FACES[*f].iter().all(|c| nodes.contains(&conn[*c]))
        };
        let sides = faces.iter().filter(|f| on(f));
        let sides = sides.map(|(e, f)| (*e as u32, *f as u8)).collect();
        mesh.side_sets.insert(name, sides);
    }
    mesh
}

/// A block between two corners with side sets `x0 x1 y0 y1 z0 z1`.
pub fn block(from: [f64; 3], to: [f64; 3], cells: [usize; 3], parabolic: bool) -> Mesh {
    let [x, y, z] = [0, 1, 2].map(|k| linspace(from[k], to[k], cells[k]));
    let mesh = with_sides(box_tet4(&x, &y, &z));
    if parabolic {
        mesh.to_tet10()
    } else {
        mesh
    }
}

/// A quarter of a tube about z: `x0` is its inside and `x1` its outside.
pub fn tube(inner: f64, outer: f64, height: f64, cells: [usize; 3], parabolic: bool) -> Mesh {
    let turn = std::f64::consts::FRAC_PI_2;
    let mut mesh = block([inner, 0.0, 0.0], [outer, turn, height], cells, parabolic);
    mesh.map_nodes(|[r, a, z]| [r * a.cos(), r * a.sin(), z]);
    mesh
}

/// A sixth of a hollow ball, seen from its middle through the side of a
/// cube: `x0` is its inside and `x1` its outside.
pub fn shell(inner: f64, outer: f64, cells: [usize; 3], parabolic: bool) -> Mesh {
    let mut mesh = block([inner, -1.0, -1.0], [outer, 1.0, 1.0], cells, parabolic);
    mesh.map_nodes(|[r, a, b]| {
        // Even angles, so the elements are alike.
        let [u, v] = [a, b].map(|t| (t * std::f64::consts::FRAC_PI_4).tan());
        let l = (1.0 + u * u + v * v).sqrt();
        [r / l, r * u / l, r * v / l]
    });
    mesh
}

pub fn body(name: &str, mesh: Mesh, material: HeatMaterial) -> HeatBody<'static> {
    HeatBody {
        name: name.into(),
        mesh: Cow::Owned(mesh),
        material,
    }
}

pub fn act(name: &str, body: usize, set: &str, action: FaceAction) -> Condition {
    Condition {
        name: name.into(),
        faces: vec![Face::new(body, set)],
        action,
    }
}

pub fn fluid(film: f64, around: f64) -> FaceAction {
    FaceAction::Convection {
        film: film.into(),
        around: around.into(),
    }
}

pub fn held(t: f64) -> FaceAction {
    FaceAction::Temperature(t.into())
}

pub fn contact(first: Face, second: Face, pass: Pass) -> HeatContact {
    HeatContact {
        name: "Contact.1".into(),
        first: vec![first],
        second: vec![second],
        pass,
        reach: None,
    }
}

/// The value at the node nearest to `p`, which must lie there.
pub fn at(mesh: &Mesh, values: &[f64], p: [f64; 3]) -> f64 {
    let off = |q: &[f64; 3]| (0..3).map(|k| (q[k] - p[k]).powi(2)).sum::<f64>();
    let (k, d) = (mesh.nodes.iter().map(off).enumerate())
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("nodes");
    assert!(d < 1e-12, "no node at {p:?}");
    values[k]
}

/// The mean and the largest difference to it of `values` on a face.
pub fn on_face(mesh: &Mesh, set: &str, values: &[f64]) -> (f64, f64) {
    let on: Vec<f64> = mesh.node_sets[set]
        .iter()
        .map(|n| values[*n as usize])
        .collect();
    let mean = on.iter().sum::<f64>() / on.len() as f64;
    (
        mean,
        on.iter().map(|v| (v - mean).abs()).fold(0.0, f64::max),
    )
}

pub fn solve(model: &HeatModel) -> HeatState {
    let state = steady(model, &SolveOptions::default()).expect("a steady state");
    let b = state.flows.balance();
    assert!(b.error < 1e-6, "out of balance: {b:?}");
    state
}

/// From a temperature until `end`, every step kept.
pub fn span(end: f64, start: f64) -> TimeSpan {
    TimeSpan {
        end,
        start: Start::Even(start),
        size: StepSize::default(),
        keep: Keep::All,
        ends: Ends::default(),
    }
}

pub fn run(model: &HeatModel, span: &TimeSpan) -> HeatHistory {
    let h = over_time(model, span, &SolveOptions::default(), &mut |_| true).expect("a history");
    let b = h.quality.balance;
    assert!(b.error < 1e-6, "out of balance: {b:?}");
    h
}
