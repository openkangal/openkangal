// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes of boxes and of what they can be bent into, for the tests.
#![allow(dead_code)]

use kangal_field::generate::box_tet4;
use kangal_field::vec3::V3;
use kangal_field::TET_FACES;
use kangal_waves::{Fill, Medium, WallKind, WaveMesh, WaveModel};
use std::collections::HashMap;

/// The box with cells between the coordinates; `region` is asked at the
/// middle of every element.
pub fn grid(xs: &[f64], ys: &[f64], zs: &[f64], region: impl Fn(V3) -> u32) -> WaveMesh {
    let made = box_tet4(xs, ys, zs);
    let mut out = WaveMesh {
        nodes: made.nodes,
        ..WaveMesh::default()
    };
    for c in made.blocks[0].conn.chunks(4) {
        out.tets.push([c[0], c[1], c[2], c[3]]);
    }
    out.region = (0..out.tets.len()).map(|t| region(out.centre(t))).collect();
    out
}

/// `count` equal steps from `a` to `b`.
pub fn steps(a: f64, b: f64, count: usize) -> Vec<f64> {
    (0..=count)
        .map(|i| a + (b - a) * i as f64 / count as f64)
        .collect()
}

/// Every triangle of the mesh whose three nodes fit, once. Ask it before the
/// mesh is bent.
pub fn faces(mesh: &WaveMesh, on: impl Fn(V3) -> bool) -> Vec<[u32; 3]> {
    let good: Vec<bool> = mesh.nodes.iter().map(|p| on(*p)).collect();
    let mut found: HashMap<[u32; 3], ()> = HashMap::new();
    let mut out = Vec::new();
    for t in &mesh.tets {
        for f in TET_FACES {
            let mut own = f.map(|i| t[i]);
            own.sort_unstable();
            if own.iter().all(|v| good[*v as usize]) && found.insert(own, ()).is_none() {
                out.push(own);
            }
        }
    }
    out
}

/// Moves the nodes; elements that are turned inside out by it are put right.
pub fn bend(mesh: &mut WaveMesh, to: impl Fn(V3) -> V3) {
    for p in &mut mesh.nodes {
        *p = to(*p);
    }
    for t in 0..mesh.tets.len() {
        if mesh.volume(t) < 0.0 {
            mesh.tets[t].swap(1, 2);
        }
    }
}

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// Empty space in `mesh`, metal all around.
pub fn model(mesh: &WaveMesh, rest: WallKind) -> WaveModel<'_> {
    WaveModel {
        mesh,
        fills: vec![Fill::Wave(Medium::EMPTY)],
        walls: Vec::new(),
        ports: Vec::new(),
        rest,
        open: None,
    }
}

#[track_caller]
pub fn close(value: f64, wanted: f64, part: f64) {
    assert!(
        (value - wanted).abs() <= part * wanted.abs(),
        "{value} is not {wanted}"
    );
}
