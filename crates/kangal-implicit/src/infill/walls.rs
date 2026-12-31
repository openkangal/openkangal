// SPDX-License-Identifier: AGPL-3.0-or-later
//! The patterns that repeat: how far a place is from the middle of the
//! nearest wall, lengths in cells. All are true distances.

use super::InfillPattern;
use glam::{DVec2, DVec3};
use std::f64::consts::FRAC_1_SQRT_2;

const HALF_ROOT_3: f64 = 0.866_025_403_784_438_6;
const ROOT_1_3: f64 = 0.577_350_269_189_625_8;

/// From `x` to the nearest whole number.
fn off(x: f64) -> f64 {
    (x - x.round()).abs()
}

pub(super) fn distance(pattern: InfillPattern, p: DVec3) -> f64 {
    use InfillPattern as P;
    let flat = p.truncate();
    match pattern {
        P::Lines | P::Rings | P::Spiral | P::Tree => off(p.x),
        P::Grid => off(p.x).min(off(p.y)),
        P::Triangles => three_ways(flat, 0.0),
        P::TriangleHexagons => three_ways(flat, 0.5),
        P::Honeycomb => honeycomb(flat),
        P::Wavy => wavy(flat),
        P::Cross => cross(flat),
        P::CornerCubes => corner_cubes(p),
        P::QuarterCubes => quarter_cubes(p),
        P::SpaceHoneycomb => space_honeycomb(p),
    }
}

/// Walls across three directions 60 degrees apart, the last moved.
fn three_ways(p: DVec2, moved: f64) -> f64 {
    let (a, b) = (0.5 * p.x, HALF_ROOT_3 * p.y);
    off(p.x).min(off(a + b)).min(off(b - a + moved))
}

/// Six-sided cells one across, their middles on two sets of rectangles.
fn honeycomb(p: DVec2) -> f64 {
    let size = DVec2::new(1.0, 2.0 * HALF_ROOT_3);
    let from = |start: DVec2| {
        let q = (p - start) / size;
        (q - q.round()) * size
    };
    let (a, b) = (from(DVec2::ZERO), from(0.5 * size));
    let q = if a.length_squared() <= b.length_squared() {
        a.abs()
    } else {
        b.abs()
    };
    0.5 - q.x.max(0.5 * q.x + HALF_ROOT_3 * q.y)
}

/// Walls of quarter circles, bent to one side and the other in turn; a wave
/// is two cells long.
fn wavy(p: DVec2) -> f64 {
    const R: f64 = FRAC_1_SQRT_2;
    let mut near = f64::INFINITY;
    for wall in -1..=1 {
        let x = p.x - (p.x.round() + f64::from(wall));
        for bend in -1..=1 {
            let k = p.y.round() + f64::from(bend);
            let side = if k.rem_euclid(2.0) == 0.0 { 1.0 } else { -1.0 };
            // From the middle of the circle; its arc lies along +x.
            let q = DVec2::new(side * x + 0.5, p.y - k);
            let d = if q.y.abs() <= q.x {
                (q.length() - R).abs()
            } else {
                q.distance(DVec2::new(0.5, 0.5f64.copysign(q.y)))
            };
            near = near.min(d);
        }
    }
    near
}

/// The middle of the cross that holds the square `i`, `j`.
fn cross_of(i: i64, j: i64) -> (i64, i64) {
    match (i + 3 * j).rem_euclid(5) {
        0 => (i, j),
        1 => (i - 1, j),
        2 => (i, j + 1),
        3 => (i, j - 1),
        _ => (i + 1, j),
    }
}

/// Crosses of five squares, a cell across.
fn cross(p: DVec2) -> f64 {
    let p = 3.0 * p;
    let (i0, j0) = (p.x.floor() as i64, p.y.floor() as i64);
    let mut near = f64::INFINITY;
    // To the side of a square at `line`, from `start` one long.
    let side = |line: i64, start: i64, x: f64, y: f64| {
        let past = y - y.clamp(start as f64, start as f64 + 1.0);
        DVec2::new(x - line as f64, past).length()
    };
    for a in -1..=2 {
        for b in -1..=1 {
            let (i, j) = (i0 + a, j0 + b);
            if cross_of(i - 1, j) != cross_of(i, j) {
                near = near.min(side(i, j, p.x, p.y));
            }
            let (i, j) = (i0 + b, j0 + a);
            if cross_of(i, j - 1) != cross_of(i, j) {
                near = near.min(side(j, i, p.y, p.x));
            }
        }
    }
    near / 3.0
}

fn corner_cubes(p: DVec3) -> f64 {
    const FLAT: f64 = 0.816_496_580_927_726;
    const LESS: f64 = 0.408_248_290_463_863;
    let up = ROOT_1_3 * p.z;
    let back = up - LESS * p.x;
    let side = FRAC_1_SQRT_2 * p.y;
    off(up + FLAT * p.x)
        .min(off(back + side))
        .min(off(back - side))
}

/// Planes across the four directions from the middle of a tetrahedron to its
/// corners, one set moved by half a cell.
fn quarter_cubes(p: DVec3) -> f64 {
    let q = ROOT_1_3 * p;
    off(q.x + q.y + q.z)
        .min(off(q.x - q.y - q.z))
        .min(off(q.y - q.x - q.z))
        .min(off(q.z - q.x - q.y + 0.5))
}

/// The cells round the corners and the middles of cubes.
fn space_honeycomb(p: DVec3) -> f64 {
    let a = (p - p.round()).abs();
    let b = (p - p.floor() - 0.5).abs();
    let q = if a.length_squared() <= b.length_squared() {
        a
    } else {
        b
    };
    let slanted = 0.75 * ROOT_1_3 - (q.x + q.y + q.z) * ROOT_1_3;
    slanted.min(0.5 - q.max_element())
}
