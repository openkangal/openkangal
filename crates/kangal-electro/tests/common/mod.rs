// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes of boxes for the tests, with a region for each element.
#![allow(dead_code)]

use kangal_electro::{ElectroMesh, OuterFace, Outside, RoundEdge, WallEdge, ROUND};
use kangal_field::generate::box_tet4;
use kangal_field::vec3::V3;

/// The box with cells between the coordinates; `region` is asked at the middle
/// of every element. The sides are the flat ones of a room.
pub fn grid(xs: &[f64], ys: &[f64], zs: &[f64], region: impl Fn(V3) -> u32) -> ElectroMesh {
    let made = box_tet4(xs, ys, zs);
    let mut out = ElectroMesh {
        nodes: made.nodes.clone(),
        ..ElectroMesh::default()
    };
    for c in made.blocks[0].conn.chunks(4) {
        out.tets.push([c[0], c[1], c[2], c[3]]);
    }
    out.region = (0..out.tets.len()).map(|t| region(out.centre(t))).collect();
    let ends = [xs, ys, zs].map(|c| [c[0], c[c.len() - 1]]);
    for (e, face) in made.boundary_faces(0) {
        let nodes = kangal_field::TET_FACES[face].map(|k| out.tets[e][k]);
        let on = |axis: usize, end: usize| {
            let at = |v: &u32| (out.nodes[*v as usize][axis] - ends[axis][end]).abs() < 1e-9;
            nodes.iter().all(at)
        };
        let side = (0..6)
            .find(|s| on(s / 2, s % 2))
            .expect("a side of the box");
        out.outer.push(OuterFace {
            nodes,
            side: side as u8,
        });
    }
    out
}

/// `count` equal steps from `a` to `b`.
pub fn steps(a: f64, b: f64, count: usize) -> Vec<f64> {
    (0..=count)
        .map(|i| a + (b - a) * i as f64 / count as f64)
        .collect()
}

/// A room with flat sides only.
pub fn walls(walls: [WallEdge; 6]) -> Outside {
    Outside {
        radius: 1.0,
        free: [false; 3],
        walls,
        round: RoundEdge::Open,
    }
}

/// The coordinates of a column of radius 6 as [`column`] takes them, all of
/// it and the half from the middle on.
pub const WHOLE: [f64; 13] = [
    -6.0, -5.0, -4.0, -3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
];
pub const HALF: [f64; 7] = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0];

/// A slice of a column of radius 6 around Z, 1 high, its squares bent to
/// circles; flat at x = 0 and y = 0 where the coordinates begin there. Region
/// 1 is what `wire` says of the squares.
pub fn column(
    across: [&[f64]; 2],
    flat: [WallEdge; 2],
    wire: impl Fn(V3) -> bool,
) -> (ElectroMesh, Outside) {
    layered_column(across, 1, flat, wire)
}

/// The same with elements in so many `layers`.
pub fn layered_column(
    [xs, ys]: [&[f64]; 2],
    layers: usize,
    flat: [WallEdge; 2],
    wire: impl Fn(V3) -> bool,
) -> (ElectroMesh, Outside) {
    let mut mesh = grid(xs, ys, &steps(0.0, 1.0, layers), |c| u32::from(wire(c)));
    let is_flat = [xs, ys].map(|c| c[0] == 0.0);
    for f in &mut mesh.outer {
        let cut = [0, 2].contains(&f.side) && is_flat[usize::from(f.side) / 2];
        if f.side < 4 && !cut {
            f.side = ROUND;
        }
    }
    for p in &mut mesh.nodes {
        let far = p[0].hypot(p[1]);
        if far > 0.0 {
            let part = p[0].abs().max(p[1].abs()) / far;
            (p[0], p[1]) = (part * p[0], part * p[1]);
        }
    }
    let outside = Outside {
        radius: 6.0,
        free: [true, true, false],
        walls: [
            flat[0],
            flat[0],
            flat[1],
            flat[1],
            WallEdge::Along,
            WallEdge::Along,
        ],
        round: RoundEdge::Open,
    };
    (mesh, outside)
}

/// The triangles of a side.
pub fn side(mesh: &ElectroMesh, side: u8) -> Vec<[u32; 3]> {
    let own = mesh.outer.iter().filter(|f| f.side == side);
    own.map(|f| f.nodes).collect()
}

#[track_caller]
pub fn close(value: f64, wanted: f64, part: f64) {
    assert!(
        (value - wanted).abs() <= part * wanted.abs(),
        "{value} is not {wanted}"
    );
}
