// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of a pressure that turns with its face against the forces of the same
//! pressure on faces that have really moved.

use super::*;
use crate::conditions::pressure;
use kangal_field::generate::{box_tet4, linspace};
use std::f64::consts::TAU;

const PRESSURE: f64 = 3.0;

/// Values with nothing special about them.
fn any(count: usize, seed: f64) -> Vec<f64> {
    (0..count)
        .map(|i| (1.7 * i as f64 + seed).sin() * 0.1)
        .collect()
}

fn all_faces(mesh: &Mesh) -> Vec<Side> {
    let faces = mesh.boundary_faces(0).into_iter();
    faces.map(|(e, f)| (e as u32, f as u8)).collect()
}

/// The forces of the pressure when the nodes have gone `part` of `way`.
fn forces(mesh: &Mesh, faces: &[Side], way: &[f64], part: f64) -> Vec<f64> {
    let mut to = mesh.clone();
    for (n, w) in to.nodes.iter_mut().zip(way.chunks_exact(3)) {
        n.iter_mut().zip(w).for_each(|(n, w)| *n += part * w);
    }
    let made = pressure(&to, faces, |_| PRESSURE).unwrap();
    made.values().to_vec()
}

/// Minus the change of the forces along `way`: they go with its square, so the difference is
/// exact.
fn seen(mesh: &Mesh, faces: &[Side], way: &[f64]) -> Vec<f64> {
    let [up, down] = [0.5, -0.5].map(|part| forces(mesh, faces, way, part));
    up.iter().zip(&down).map(|(a, b)| b - a).collect()
}

fn turning(mesh: &Mesh, copies: usize, faces: &[Side]) -> Turning {
    let pressure = PRESSURE;
    Turning::of(
        mesh,
        copies,
        &[Following {
            body: 0,
            faces,
            pressure,
        }],
    )
    .unwrap()
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

#[track_caller]
fn same(got: &[f64], want: &[f64]) {
    let most = want.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    assert!(most > 0.0);
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert!((g - w).abs() < 1e-9 * most, "{i}: {g}, not {w}");
    }
}

/// A block with bent sides, straight and curved triangles.
fn blocks() -> [Mesh; 2] {
    let grid = box_tet4(
        &linspace(0.0, 2.0, 2),
        &linspace(0.0, 1.0, 1),
        &linspace(0.0, 1.5, 2),
    );
    [grid.clone(), grid.to_tet10()].map(|mut mesh| {
        for p in &mut mesh.nodes {
            let [x, y, z] = *p;
            *p = [x + 0.1 * y * y, y + 0.15 * x * z, z - 0.1 * x * x];
        }
        mesh
    })
}

/// On one open side every entry has to be right, the half without a potential too.
#[test]
fn it_is_the_change_of_the_forces() {
    for mesh in blocks() {
        let mut faces = all_faces(&mesh);
        faces.truncate(5);
        let way = any(3 * mesh.nodes.len(), 0.4);
        let [own, _] = turning(&mesh, 1, &faces).both(&way);
        same(&own, &seen(&mesh, &faces, &way));
    }
}

/// All round a body there is no rim: both halves are the same, and what is added is the
/// change of the forces itself.
#[test]
fn around_a_closed_body_it_is_symmetric() {
    for mesh in blocks() {
        let faces = all_faces(&mesh);
        let way = any(3 * mesh.nodes.len(), 2.2);
        let own = turning(&mesh, 1, &faces);
        let [one, other] = own.both(&way);
        same(&one, &other);
        let mut added = vec![0.0; way.len()];
        own.add(&way, &mut added);
        same(&added, &seen(&mesh, &faces, &way));
    }
}

const SECTORS: usize = 5;
const CELLS: usize = 2;

/// `count` sectors of a ring, whose nodes keep their places around it when more are made;
/// with the angle of each node.
fn ring(count: usize) -> (Mesh, Vec<f64>) {
    let pitch = TAU / SECTORS as f64;
    let mut mesh = box_tet4(
        &[10.0, 12.0],
        &linspace(0.0, pitch * count as f64, CELLS * count),
        &[0.0, 3.0],
    )
    .to_tet10();
    let angles = mesh.nodes.iter().map(|p| p[1]).collect();
    for p in &mut mesh.nodes {
        let (s, c) = p[1].sin_cos();
        *p = [p[0] * c, p[0] * s, p[2]];
    }
    (mesh, angles)
}

/// The faces of the ring on its outer side.
fn outside(mesh: &Mesh) -> Vec<Side> {
    let far = |side: &Side| {
        let own = mesh.face_nodes(side.0 as usize, side.1 as usize).unwrap();
        own.iter().all(|&n| {
            let [x, y, _] = mesh.nodes[n as usize];
            x.hypot(y) > 12.0 - 1e-9
        })
    };
    all_faces(mesh).into_iter().filter(far).collect()
}

/// A motion with `h` waves around the axis, and the one a quarter of a wave on.
fn wave((mesh, angles): &(Mesh, Vec<f64>), h: usize, seed: f64) -> [Vec<f64>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    for (p, angle) in mesh.nodes.iter().zip(angles) {
        let (s, c) = angle.sin_cos();
        let radius = p[0].hypot(p[1]);
        for (part, out) in out.iter_mut().enumerate() {
            // Along the radius, around the axis and along it, each beginning elsewhere.
            let [r, t, z] = [0.9, 0.5, 0.7].map(|size| {
                let begins = seed * size + 0.2 * p[2] + 0.1 * radius;
                let at = h as f64 * angle + begins;
                0.1 * size * if part == 0 { at.cos() } else { at.sin() }
            });
            out.extend([r * c - t * s, r * s + t * c, z]);
        }
    }
    out
}

/// Two waves on a whole ring whose pressed faces really move, against the two copies of one
/// sector: the work of the whole is `N / 2` times that of both copies, `N` times without
/// waves.
#[test]
fn a_sector_with_waves_stands_for_the_whole_ring() {
    let (one, whole) = (ring(1), ring(SECTORS));
    // The nodes where the ring closes are there twice; they move alike, so the sums are the
    // same.
    let (few, all) = (outside(&one.0), outside(&whole.0));
    assert_eq!(all.len(), SECTORS * few.len());
    for h in 0..=SECTORS / 2 {
        let ([u, _], [v, _]) = (wave(&whole, h, 0.3), wave(&whole, h, 1.9));
        let want = dot(&v, &seen(&whole.0, &all, &u));
        let copies = if h == 0 { 1 } else { 2 };
        let of = |seed: f64| wave(&one, h, seed)[..copies].concat();
        let [own, _] = turning(&one.0, copies, &few).both(&of(0.3));
        let got = SECTORS as f64 / copies as f64 * dot(&of(1.9), &own);
        assert!((got - want).abs() < 1e-9 * want.abs(), "{h}: {got} {want}");
    }
}
