// SPDX-License-Identifier: AGPL-3.0-or-later
//! A block around a straight front whose sides are moved as M. L. Williams'
//! solution says for a K1 and a K2: those must come back.

use super::{block_of, cracked};
use glam::{DVec2, DVec3};
use kangal_crack::front::{lines, measure, Reading, Solved, RINGS};
use kangal_crack::Contour;
use kangal_fe::{Material, Problem, Restraint};
use kangal_field::generate::Cell;
use std::f64::consts::PI;

const YOUNG: f64 = 210_000.0;
const POISSON: f64 = 0.3;
const K: [f64; 2] = [100.0, 50.0];

/// How a point moves, out of the crack and square to it.
fn moves(r: f64, angle: f64) -> [f64; 2] {
    let mu = 0.5 * YOUNG / (1.0 + POISSON);
    let kappa = 3.0 - 4.0 * POISSON;
    let (s, c) = (0.5 * angle).sin_cos();
    let size = (r / (2.0 * PI)).sqrt() / (2.0 * mu);
    let first = [
        c * (kappa - 1.0 + 2.0 * s * s),
        s * (kappa + 1.0 - 2.0 * c * c),
    ];
    let second = [
        s * (kappa + 1.0 + 2.0 * c * c),
        -c * (kappa - 1.0 - 2.0 * s * s),
    ];
    [0, 1].map(|i| size * (K[0] * first[i] + K[1] * second[i]))
}

#[test]
fn the_k_of_the_sides_comes_back_at_the_front() {
    comes_back(Cell::Tets);
}

/// The same block meshed with bricks and with wedges.
#[test]
fn it_comes_back_in_a_body_of_other_shapes() {
    comes_back(Cell::Brick);
    comes_back(Cell::Wedges);
}

fn comes_back(cell: Cell) {
    let size = 0.5;
    let (lo, hi) = (DVec3::new(-4.0, -4.0, 0.0), DVec3::new(4.0, 4.0, 2.0));
    let ends = [DVec2::new(-6.0, -2.0), DVec2::new(0.0, 4.0)];
    let contour = Contour::rectangle(DVec3::ZERO, DVec3::X, DVec3::Z, ends).unwrap();
    let up = contour.normal();
    let c = cracked(&block_of(cell, lo, hi, 2.0), &contour, size).unwrap();

    // Which side of the crack each node belongs to.
    let block = &c.mesh.blocks[0];
    let place = |n: u32| DVec3::from(c.mesh.nodes[n as usize]);
    let mut above = vec![true; c.mesh.nodes.len()];
    for e in 0..block.len() {
        let conn = block.element(e);
        let middle: f64 = conn[..4].iter().map(|n| place(*n).dot(up)).sum();
        conn.iter().for_each(|n| above[*n as usize] = middle > 0.0);
    }
    let mut problem = Problem::new(Material {
        e: YOUNG,
        nu: POISSON,
    });
    for (n, above) in (0u32..).zip(above) {
        let p = place(n);
        let mut hold = |dof: u8, value: f64| {
            let node = n;
            problem.restraints.push(Restraint { node, dof, value });
        };
        let height = p.dot(up);
        if p.x.abs() > 4.0 - 1e-9 || p.y.abs() > 4.0 - 1e-9 {
            // On the crack itself the side decides, not the rounding.
            let height = match (height.abs() < 1e-9, above) {
                (true, true) => 1e-14,
                (true, false) => -1e-14,
                _ => height,
            };
            let [out, square] = moves(p.x.hypot(height), height.atan2(p.x));
            let moved = out * DVec3::X + square * up;
            hold(0, moved.x);
            hold(1, moved.y);
        }
        if p.z < 1e-9 || p.z > 2.0 - 1e-9 {
            hold(2, 0.0);
        }
    }
    let solution = kangal_fe::solve(&c.mesh, &problem).unwrap();
    let displacement: Vec<DVec3> = solution
        .displacement
        .chunks_exact(3)
        .map(DVec3::from_slice)
        .collect();
    let solved = Solved {
        mesh: &c.mesh,
        displacement: &displacement,
        young: YOUNG,
        poisson: POISSON,
        free: 0.0,
        uneven: &[],
        yields: None,
        pull: &|_| DVec3::ZERO,
        pressure: 0.0,
    };
    let line = &lines(&c.front)[0];
    let reading = Reading {
        size,
        places: 41,
        rings: RINGS,
    };
    let points = measure(&solved, &contour, &c.front, line, reading, &|| false).unwrap();
    // The energy of both together, E' = E / (1 - ν²).
    let energy = (K[0].powi(2) + K[1].powi(2)) * (1.0 - POISSON * POISSON) / YOUNG;
    let mut seen = 0;
    for p in points.iter().filter(|p| (p.place.z - 1.0).abs() < 0.3) {
        assert!((p.k[0] - K[0]).abs() < 3.0, "{:?}", p.k);
        assert!((p.k[1] - K[1]).abs() < 3.0, "{:?}", p.k);
        assert!(p.k[2].abs() < 2.0, "{:?}", p.k);
        assert!((p.j / energy - 1.0).abs() < 0.03, "{} {energy}", p.j);
        assert!(p.spread < 0.04, "{}", p.spread);
        // It turns towards the side that is pulled.
        let angle = p.turns().to_degrees();
        assert!((angle + 40.2).abs() < 1.5, "{angle}");
        seen += 1;
    }
    assert!(seen > 0);

    // The same body warmer along x: its free strain `c x` bends it without
    // any stress. What it does to J and K is made up for by the slope of that
    // strain alone; without it J would not stay as it was.
    let rise = 1e-4;
    let places = || solved.mesh.nodes.iter().map(|p| DVec3::from(*p));
    let bent = |p: DVec3| {
        let along = 0.5 * (p.x * p.x - p.y * p.y - p.z * p.z);
        rise * DVec3::new(along, p.x * p.y, p.x * p.z)
    };
    let warm: Vec<f64> = places().map(|p| rise * p.x).collect();
    let displacement: Vec<DVec3> = places()
        .zip(&displacement)
        .map(|(p, u)| *u + bent(p))
        .collect();
    let warmed = Solved {
        displacement: &displacement,
        uneven: &warm,
        ..solved
    };
    let after = measure(&warmed, &contour, &c.front, line, reading, &|| false).unwrap();
    for (p, was) in after.iter().zip(&points) {
        if (p.place.z - 1.0).abs() < 0.3 {
            assert!((p.k[0] - was.k[0]).abs() < 1.0, "{:?} {:?}", p.k, was.k);
            assert!((p.k[1] - was.k[1]).abs() < 1.0, "{:?} {:?}", p.k, was.k);
            assert!((p.j / was.j - 1.0).abs() < 0.02, "{} {}", p.j, was.j);
        }
    }
}
