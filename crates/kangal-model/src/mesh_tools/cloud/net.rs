// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface between the inside and the outside of a cloud, as triangles: a
//! lattice about the points, a corner in every cell the surface goes through.

use super::near::Near;
use super::normals::Around;
use glam::{DVec3, IVec3};
use kangal_voxel::threads;
use kangal_voxel::triangle_tree::{Tree, Triangle};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Nodes of the lattice about every point, each way.
const ABOUT: i32 = 3;
const SHARE: usize = 256;

/// Every point as a triangle of the area it stands for: together they go round
/// what the cloud encloses.
fn scales(points: &[DVec3], a: &Around) -> Tree {
    let scale = |k: usize| -> Triangle {
        let (x, y) = a.normals[k].any_orthonormal_pair();
        let y = if x.cross(y).dot(a.normals[k]) < 0.0 {
            -y
        } else {
            y
        };
        // An equilateral triangle: its area is 3/4 sqrt 3 of the square of this.
        let r = (a.areas[k] / (0.75 * 3f64.sqrt())).sqrt();
        [0.0, 1.0, 2.0].map(|i: f64| {
            let (s, c) = (i * std::f64::consts::TAU / 3.0).sin_cos();
            points[k] + r * (c * x + s * y)
        })
    };
    let known = (0..points.len()).filter(|k| a.normals[*k] != DVec3::ZERO && a.areas[*k] > 0.0);
    Tree::new(known.map(scale).collect())
}

/// Work on a list in shares, side by side.
fn each<T: Sync, R: Send + Clone>(list: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let share = |s: usize| {
        let own = &list[s * SHARE..list.len().min((s + 1) * SHARE)];
        own.iter().map(&f).collect::<Vec<_>>()
    };
    threads::map(list.len().div_ceil(SHARE), share).concat()
}

/// The corners and triangles of the surface, by a lattice of `cell`.
pub(super) fn net(
    points: &[DVec3],
    a: &Around,
    near: &Near,
    cell: f64,
) -> (Vec<DVec3>, Vec<[u32; 3]>) {
    let mut nodes: BTreeSet<[i32; 3]> = BTreeSet::new();
    for p in points {
        let middle = super::near::of(*p, cell);
        for x in -ABOUT + 1..=ABOUT {
            for y in -ABOUT + 1..=ABOUT {
                for z in -ABOUT + 1..=ABOUT {
                    nodes.insert((middle + IVec3::new(x, y, z)).to_array());
                }
            }
        }
    }
    let nodes: Vec<[i32; 3]> = nodes.into_iter().collect();
    let place = |n: &[i32; 3]| cell * IVec3::from_array(*n).as_dvec3();
    let scales = scales(points, a);
    // Below 0 inside; the size by the plane of the nearest point.
    let value = |n: &[i32; 3]| {
        let p = place(n);
        let k = near.nearest(p, 1)[0].1 as usize;
        let far = (p - points[k]).dot(a.normals[k]).abs().max(1e-6 * cell);
        if scales.winding(p) > 0.5 {
            -far
        } else {
            far
        }
    };
    let values: HashMap<[i32; 3], f64> = (nodes.iter().copied()).zip(each(&nodes, value)).collect();
    // A corner in every cell with both sides, in the middle of its crossings.
    let mut corners: Vec<DVec3> = Vec::new();
    let mut numbers: BTreeMap<[i32; 3], u32> = BTreeMap::new();
    for n in &nodes {
        let at = |c: usize| {
            [
                n[0] + (c & 1) as i32,
                n[1] + (c >> 1 & 1) as i32,
                n[2] + (c >> 2 & 1) as i32,
            ]
        };
        let own: Vec<f64> = (0..8).filter_map(|c| values.get(&at(c)).copied()).collect();
        if own.len() < 8 {
            continue;
        }
        let (mut sum, mut count) = (DVec3::ZERO, 0.0);
        for c in 0..8usize {
            for axis in 0..3 {
                let d = c | 1 << axis;
                if d != c && (own[c] < 0.0) != (own[d] < 0.0) {
                    let s = own[c] / (own[c] - own[d]);
                    sum += place(&at(c)).lerp(place(&at(d)), s);
                    count += 1.0;
                }
            }
        }
        if count > 0.0 {
            numbers.insert(*n, corners.len() as u32);
            corners.push(sum / count);
        }
    }
    // Four cells about every edge of the lattice that is crossed.
    let mut triangles = Vec::new();
    for n in &nodes {
        let here = values[n];
        for axis in 0..3 {
            let mut next = *n;
            next[axis] += 1;
            let Some(there) = values.get(&next) else {
                continue;
            };
            if (here < 0.0) == (*there < 0.0) {
                continue;
            }
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let cell = |a: i32, b: i32| {
                let mut c = *n;
                c[u] -= a;
                c[v] -= b;
                numbers.get(&c).copied()
            };
            // Seen from the far end of the edge they go round to the left.
            let [Some(p), Some(q), Some(r), Some(s)] =
                [cell(1, 1), cell(0, 1), cell(0, 0), cell(1, 0)]
            else {
                continue;
            };
            let [p, q, r, s] = if here < 0.0 {
                [p, q, r, s]
            } else {
                [p, s, r, q]
            };
            triangles.extend([[p, q, r], [p, r, s]]);
        }
    }
    (corners, triangles)
}

/// Each of `corners` on the smooth surface through the points around it.
pub(super) fn settle(corners: &[DVec3], points: &[DVec3], a: &Around, near: &Near) -> Vec<DVec3> {
    each(corners, |p| {
        let once = on_quadric(*p, points, a, near);
        on_quadric(once, points, a, near)
    })
}

/// Points a quadric is laid through.
const LOCAL: usize = 24;

/// `p` moved along the direction of the surface onto the quadric through the
/// nearest points. A plane alone would lie outside of a round skin.
fn on_quadric(p: DVec3, points: &[DVec3], a: &Around, near: &Near) -> DVec3 {
    let found = near.nearest(p, LOCAL);
    let first = a.normals[found[0].1 as usize];
    let alike = |k: &u32| a.normals[*k as usize].dot(first) > 0.5;
    let own: Vec<u32> = found.iter().map(|f| f.1).filter(alike).collect();
    let normal: DVec3 = own.iter().map(|k| a.normals[*k as usize]).sum();
    let Some(normal) = normal.try_normalize() else {
        return p;
    };
    let (x, y) = normal.any_orthonormal_pair();
    let size = found[found.len() - 1].0.sqrt();
    if !size.is_normal() {
        return p;
    }
    // Over the place itself the quadric has the height of its first number.
    let rows = own.iter().map(|k| {
        let d = (points[*k as usize] - p) / size;
        let (u, v) = (d.dot(x), d.dot(y));
        ([1.0, u, v, u * u, u * v, v * v], d.dot(normal))
    });
    let rows: Vec<([f64; 6], f64)> = rows.collect();
    let wide = if rows.len() >= 12 { 6 } else { 1 };
    let height = least_squares(&rows, wide).or_else(|| least_squares(&rows, 1));
    match height {
        // Farther than the points themselves lie it is no surface of theirs.
        Some(h) if h.abs() <= 1.0 => p + size * h * normal,
        _ => p,
    }
}

/// The first of the `wide` numbers that fit `rows` best.
fn least_squares(rows: &[([f64; 6], f64)], wide: usize) -> Option<f64> {
    let mut m = [[0.0; 7]; 6];
    for (row, value) in rows {
        for i in 0..wide {
            for j in 0..wide {
                m[i][j] += row[i] * row[j];
            }
            m[i][6] += row[i] * value;
        }
    }
    // From the last number to the first, so that the first comes out alone.
    for k in (1..wide).rev() {
        let pivot = m[k][k];
        if pivot <= 1e-9 * rows.len() as f64 {
            return None;
        }
        for i in 0..k {
            let share = m[i][k] / pivot;
            for j in 0..k {
                m[i][j] -= share * m[k][j];
            }
            m[i][6] -= share * m[k][6];
        }
    }
    (m[0][0] > 1e-9 * rows.len() as f64).then(|| m[0][6] / m[0][0])
}
