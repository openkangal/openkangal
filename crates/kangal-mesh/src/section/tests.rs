// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sections of a tube and of a plate with round corners, clean and with noise.

use super::outline::{outline, Piece};
use super::*;
use std::f64::consts::{FRAC_PI_2, TAU};

/// A wall of `high` over the closed way `at`, in `rows` rows.
fn wall(at: &[DVec2], high: f64, rows: usize) -> (Vec<DVec3>, Vec<[u32; 3]>) {
    let n = at.len();
    let mut points = Vec::new();
    for k in 0..=rows {
        points.extend(at.iter().map(|p| p.extend(high * k as f64 / rows as f64)));
    }
    let mut triangles = Vec::new();
    for k in 0..rows {
        for i in 0..n {
            let j = (i + 1) % n;
            let [a, b, c, d] = [k * n + i, k * n + j, (k + 1) * n + j, (k + 1) * n + i];
            triangles.push([a, b, c].map(|x| x as u32));
            triangles.push([a, c, d].map(|x| x as u32));
        }
    }
    (points, triangles)
}

const FLAT: [DVec3; 3] = [DVec3::new(0.0, 0.0, 4.0), DVec3::X, DVec3::Y];

/// 60 x 40 with corners of 8, a point every 0.5 mm, off by `noise`.
fn plate(noise: f64) -> Vec<DVec2> {
    let mut seed = 3u32;
    let mut off = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        2.0 * noise * (f64::from(seed >> 16) / 65536.0 - 0.5)
    };
    let mut out = Vec::new();
    let corners = [(22.0, 12.0), (-22.0, 12.0), (-22.0, -12.0), (22.0, -12.0)];
    for (k, c) in corners.iter().enumerate() {
        let c = DVec2::new(c.0, c.1);
        for i in 0..25 {
            let a = (k as f64 + i as f64 / 25.0) * FRAC_PI_2;
            out.push(c + 8.0 * DVec2::from_angle(a));
        }
        let from = c + 8.0 * DVec2::from_angle((k + 1) as f64 * FRAC_PI_2);
        let next = corners[(k + 1) % 4];
        let to = DVec2::new(next.0, next.1) + 8.0 * DVec2::from_angle((k + 1) as f64 * FRAC_PI_2);
        let n = (from.distance(to) / 0.5) as usize;
        out.extend((0..n).map(|i| from.lerp(to, i as f64 / n as f64)));
    }
    out.iter().map(|p| *p + DVec2::new(off(), off())).collect()
}

#[test]
fn a_tube_is_cut_in_a_circle() {
    let ring: Vec<DVec2> = (0..90)
        .map(|k| DVec2::new(5.0, 2.0) + 12.0 * DVec2::from_angle(k as f64 / 90.0 * TAU))
        .collect();
    let (points, triangles) = wall(&ring, 10.0, 3);
    let chains = section(&points, &triangles, FLAT, 0.1);
    assert_eq!(chains.len(), 1);
    assert!(chains[0].closed);
    match outline(&chains[0], 0.05)[..] {
        [Piece::Arc { center, ends, turn }] => {
            assert!(center.distance(DVec2::new(5.0, 2.0)) < 0.01);
            assert!((center.distance(ends[0]) - 12.0).abs() < 0.02);
            assert_eq!(turn.abs(), TAU);
        }
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn a_plane_through_corners_of_the_mesh_cuts_it_once() {
    let (points, triangles) = wall(&plate(0.0), 8.0, 2); // A row at 4.
    let chains = section(&points, &triangles, FLAT, 0.1);
    assert_eq!(chains.len(), 1);
    assert!(chains[0].closed);
}

fn check_plate(noise: f64, tolerance: f64, close: f64) {
    let (points, triangles) = wall(&plate(noise), 10.0, 3);
    let chains = section(&points, &triangles, FLAT, 0.1);
    assert_eq!(chains.len(), 1);
    let pieces = outline(&chains[0], tolerance);
    let ends = |p: &Piece| match *p {
        Piece::Line(e) => e,
        Piece::Arc { ends, .. } => ends,
    };
    for (k, p) in pieces.iter().enumerate() {
        assert_eq!(ends(p)[1], ends(&pieces[(k + 1) % pieces.len()])[0]);
    }
    let arcs: Vec<f64> = (pieces.iter())
        .filter_map(|p| match p {
            Piece::Arc { center, ends, .. } => Some(center.distance(ends[0])),
            Piece::Line(_) => None,
        })
        .collect();
    assert_eq!((pieces.len(), arcs.len()), (8, 4), "{pieces:?}");
    assert!(arcs.iter().all(|r| (r - 8.0).abs() < close), "{arcs:?}");
}

#[test]
fn a_plate_gives_four_lines_and_four_corners() {
    check_plate(0.0, 0.02, 0.05);
}

#[test]
fn a_noisy_plate_gives_no_more_pieces() {
    check_plate(0.05, 0.25, 1.5);
}

#[test]
fn a_torn_wall_is_cut_in_one_chain() {
    let (points, triangles) = wall(&plate(0.0), 10.0, 1);
    // Every triangle by itself, two places of 0.5 mm missing.
    let own: Vec<DVec3> = (triangles.iter().enumerate())
        .filter(|(k, _)| k / 2 != 40 && k / 2 != 90)
        .flat_map(|(_, t)| t.map(|i| points[i as usize]))
        .collect();
    let loose: Vec<[u32; 3]> = (0..own.len() as u32 / 3)
        .map(|k| [3 * k, 3 * k + 1, 3 * k + 2])
        .collect();
    let chains = section(&own, &loose, FLAT, 0.6);
    assert_eq!(chains.len(), 1);
    assert!(chains[0].closed);
}
