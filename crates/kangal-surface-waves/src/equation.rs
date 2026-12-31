// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of the currents. On a skin of metal the electric field has no
//! part along it, and inside a closed one there is no magnetic field; the mean
//! of both has one solution at every frequency (A. Tzoulis, T. F. Eibert, Adv.
//! Radio Sci. 2 (2004) 93).

use crate::element::{cross_c, dot_c};
use crate::means::{inner, Means, NEAR};
use crate::skin::Triangle;
use crate::{Case, SkinError};
use faer::c64;
use kangal_field::vec3::{cross, dot, norm, sub, V3};
use kangal_linsolve::in_parallel;
use kangal_waves::{C3, J, Z0};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;

/// Triangles worked on between two questions whether to stop.
const AT_ONCE: usize = 256;

/// A point of a triangle with what does not change in the sums.
struct Point {
    at: V3,
    of: usize,
    /// For each edge: the way from the corner opposite, and it across the normal.
    ways: [(V3, V3); 3],
}

fn points(triangles: &[Triangle]) -> Vec<Point> {
    let of = |(of, t): (usize, &Triangle)| {
        let (corners, normal) = (t.corners, t.normal);
        t.points().map(|at| Point {
            at,
            of,
            ways: corners.map(|c| {
                let way = sub(at, c);
                (way, cross(way, normal))
            }),
        })
    };
    triangles.iter().enumerate().flat_map(of).collect()
}

/// What the currents of the triangle `from` add to the three columns of its edges.
fn columns(case: &Case, points: &[Point], shares: &[V3], from: usize, out: &mut [Vec<c64>; 3]) {
    let (k, electric) = (case.wave_number, case.electric);
    let triangles = &case.skin.triangles;
    let own = &triangles[from];
    let image = case.ground.as_ref().and_then(|g| g.triangle(own));
    let near = NEAR * case.skin.longest;
    for (mirrored, t) in std::iter::once(own).chain(&image).enumerate() {
        let sources = t.points();
        for p in points {
            let test = &triangles[p.of];
            let means = if norm(sub(test.centre, t.centre)) < near {
                Means::near(t, shares, p.at, k, mirrored == 0 && p.of == from)
            } else {
                Means::far(&sources, p.at, k)
            };
            // Both have the half of a length and a mean over an area; a third of a point.
            for (i, (way, across)) in p.ways.iter().enumerate() {
                let Some(row) = test.sides[i] else { continue };
                let along = dot_c(means.along, *way);
                for (j, column) in out.iter_mut().enumerate() {
                    let Some(side) = t.sides[j] else { continue };
                    let times = row.times * side.times / 12.0;
                    let to = t.corners[j];
                    let e = along - means.whole * (dot(*way, to) + 4.0 / (k * k));
                    let mut sum = J * e * (electric * k * Z0);
                    if electric < 1.0 {
                        let turned = cross_c(means.slope, sub(p.at, to));
                        sum -= dot_c(turned, *across) * ((1.0 - electric) * Z0);
                    }
                    column[row.edge] += sum * times;
                }
            }
        }
    }
    if electric < 1.0 {
        // Half of the current itself, on the triangle alone.
        for p in &points[3 * from..3 * from + 3] {
            for (i, column) in out.iter_mut().enumerate() {
                for j in 0..3 {
                    let (Some(a), Some(b)) = (own.sides[j], own.sides[i]) else {
                        continue;
                    };
                    let over = dot(p.ways[j].0, p.ways[i].0) / (24.0 * own.area);
                    column[a.edge] += (1.0 - electric) * Z0 * a.times * b.times * over;
                }
            }
        }
    }
}

/// The matrix, by columns.
pub(crate) fn matrix(case: &Case, stopped: &dyn Fn() -> bool) -> Result<Vec<c64>, SkinError> {
    let n = case.skin.edges;
    let mut whole = vec![c64::default(); n * n];
    let places: Vec<Mutex<&mut [c64]>> = whole.chunks_mut(n).map(Mutex::new).collect();
    let (points, shares) = (points(&case.skin.triangles), inner());
    let all: Vec<usize> = (0..case.skin.triangles.len()).collect();
    let broken = AtomicBool::new(false);
    for some in all.chunks(AT_ONCE) {
        if stopped() {
            return Err(SkinError::Stopped);
        }
        in_parallel(some.to_vec(), |from| {
            let mut out: [Vec<c64>; 3] = std::array::from_fn(|_| vec![c64::default(); n]);
            columns(case, &points, &shares, from, &mut out);
            for (side, own) in case.skin.triangles[from].sides.iter().zip(&out) {
                let Some(side) = side else { continue };
                let Ok(mut column) = places[side.edge].lock() else {
                    broken.store(true, Relaxed);
                    continue;
                };
                column.iter_mut().zip(own).for_each(|(a, b)| *a += b);
            }
        });
    }
    drop(places);
    if broken.load(Relaxed) || whole.iter().any(|v| !v.is_finite()) {
        return Err(SkinError::Solve("the equations hold no numbers".into()));
    }
    Ok(whole)
}

/// The right side of a wave with these fields.
pub(crate) fn pushed(case: &Case, fields: impl Fn(V3) -> (C3, C3)) -> Vec<c64> {
    let mut out = vec![c64::default(); case.skin.edges];
    for p in points(&case.skin.triangles) {
        let (e, h) = fields(p.at);
        for (side, (way, across)) in case.skin.triangles[p.of].sides.iter().zip(p.ways) {
            let Some(side) = side else { continue };
            let electric = dot_c(e, way) * case.electric;
            let magnetic = dot_c(h, across) * ((1.0 - case.electric) * Z0);
            out[side.edge] += (electric + magnetic) * (side.times / 6.0);
        }
    }
    out
}
