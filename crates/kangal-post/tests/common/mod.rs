// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes and fields with known values for the result tools.
#![allow(dead_code)] // each test file uses a part of it

use std::sync::Arc;

use glam::DVec3;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::{FieldKind, Mesh};
use kangal_post::{FieldInfo, Location, Model, Patch, ResultField};

pub fn model(mesh: Mesh) -> Model {
    Model::new(Arc::new(mesh)).unwrap()
}

/// A slanted block with uneven elements, linear or parabolic. Its volume is 24.
pub fn slanted_block(parabolic: bool) -> Model {
    let mut mesh = box_tet4(
        &[0.0, 1.0, 2.5, 4.0],
        &[0.0, 1.2, 2.0],
        &[0.0, 0.7, 1.9, 3.0],
    );
    if parabolic {
        mesh = mesh.to_tet10();
    }
    mesh.map_nodes(|[x, y, z]| [x + 0.3 * y, y + 0.2 * z, z]);
    model(mesh)
}

/// A quarter of a tube, radii 1 and 2, height 1, with curved elements. Side
/// faces: see [`faces_where`].
pub fn quarter_tube() -> Model {
    let quarter = std::f64::consts::FRAC_PI_2;
    let mut mesh = box_tet4(
        &linspace(1.0, 2.0, 4),
        &linspace(0.0, quarter, 8),
        &linspace(0.0, 1.0, 2),
    )
    .to_tet10();
    mesh.map_nodes(|[r, angle, z]| [r * angle.cos(), r * angle.sin(), z]);
    model(mesh)
}

/// A cantilever along x, clamped at x = 0, with the force V along y at its
/// end, and its stress by beam theory.
pub struct Beam {
    pub model: Model,
    pub stress: ResultField,
}

pub const LENGTH: f64 = 100.0;
pub const WIDTH: f64 = 10.0;
/// Half of the height.
pub const HALF: f64 = 10.0;
pub const V: f64 = 600.0;
/// Second moment of area.
pub const INERTIA: f64 = WIDTH * 8.0 * HALF * HALF * HALF / 12.0;

pub fn beam_stress(p: DVec3) -> [f64; 6] {
    let bending = -V * (LENGTH - p.x) * p.y / INERTIA;
    let shear = V / (2.0 * INERTIA) * (HALF * HALF - p.y * p.y);
    [bending, 0.0, 0.0, 0.0, 0.0, shear]
}

pub fn beam() -> Beam {
    let mesh = box_tet4(
        &linspace(0.0, LENGTH, 5),
        &linspace(-HALF, HALF, 2),
        &linspace(0.0, WIDTH, 1),
    )
    .to_tet10();
    let model = model(mesh);
    let stress = tensor(&model, "stress", beam_stress);
    Beam { model, stress }
}

pub fn info(name: &str) -> FieldInfo {
    FieldInfo {
        name: name.into(),
        unit: "MPa".into(),
        ..FieldInfo::default()
    }
}

fn at_nodes<const N: usize>(
    model: &Model,
    name: &str,
    kind: FieldKind,
    f: impl Fn(DVec3) -> [f64; N],
) -> ResultField {
    let data = (0..model.node_count())
        .flat_map(|n| f(model.node(n as u32)))
        .collect();
    ResultField::new(model, info(name), Location::Node, kind, data).unwrap()
}

pub fn scalar(model: &Model, f: impl Fn(DVec3) -> f64) -> ResultField {
    at_nodes(model, "value", FieldKind::Scalar, |p| [f(p)])
}

pub fn vector(model: &Model, f: impl Fn(DVec3) -> DVec3) -> ResultField {
    at_nodes(model, "vector", FieldKind::Vector, |p| f(p).to_array())
}

pub fn tensor(model: &Model, name: &str, f: impl Fn(DVec3) -> [f64; 6]) -> ResultField {
    at_nodes(model, name, FieldKind::Tensor, f)
}

/// Outer faces whose corners all pass the test.
pub fn faces_where(model: &Model, test: impl Fn(DVec3) -> bool) -> Vec<(u32, u8)> {
    model
        .outer_faces()
        .iter()
        .copied()
        .filter(|&(e, f)| {
            kangal_field::TET_FACES[f as usize]
                .iter()
                .all(|&i| test(model.node(model.element(e)[i])))
        })
        .collect()
}

/// Volume enclosed by triangles that look outward.
pub fn volume(patches: &[&Patch]) -> f64 {
    patches
        .iter()
        .flat_map(|patch| {
            patch.triangles.iter().map(|t| {
                let [a, b, c] = t.map(|i| patch.points[i as usize]);
                a.dot(b.cross(c)) / 6.0
            })
        })
        .sum()
}

pub fn area(patch: &Patch) -> f64 {
    patch
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| patch.points[i as usize]);
            0.5 * (b - a).cross(c - a).length()
        })
        .sum()
}

pub fn close(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a} is not {b}");
}
