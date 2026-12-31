// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moves every vertex of an exact piece onto the surfaces it must lie on:
//! its pieces' surfaces and the cut plane of a seam. One surface: the
//! closest point; two: the nearest point of their intersection; more: the
//! least-squares corner, which must be on all of them.

use super::work::{Work, FREE};
use crate::intersect::refine_point;
use crate::surface::Surface;
use crate::tol;
use glam::{DMat3, DVec3};
use std::collections::BTreeSet;

/// The surfaces vertex `v` must lie on: piece surfaces (by region) and its
/// cut plane.
pub(crate) fn constraints(w: &Work<'_>, around: &[Vec<u32>], v: usize) -> Vec<Surface> {
    let regions: BTreeSet<u32> = around[v]
        .iter()
        .map(|&t| t as usize)
        .filter(|&t| w.piece[t] != FREE)
        .map(|t| w.label[t])
        .collect();
    let mut out: Vec<Surface> = regions.iter().map(|&r| w.surface(r).clone()).collect();
    if let Some(&c) = w.cut_of.get(&(v as u32)) {
        out.push(w.cut_planes[c as usize].clone());
    }
    out
}

/// The live triangles around every vertex.
pub(crate) fn around(w: &Work<'_>) -> Vec<Vec<u32>> {
    let mut a = vec![Vec::new(); w.pos.len()];
    for (t, tri) in w.tris.iter().enumerate() {
        if w.alive[t] {
            for &v in tri {
                a[v as usize].push(t as u32);
            }
        }
    }
    a
}

/// Snaps the vertices of exact pieces. Returns the pieces of the vertices
/// that could not be snapped within `reach` of where they were.
pub(crate) fn snap(w: &mut Work<'_>, reach: f64) -> BTreeSet<u32> {
    let around = around(w);
    let mut failed = BTreeSet::new();
    for v in 0..w.pos.len() {
        let on_piece = around[v].iter().any(|&t| w.piece[t as usize] != FREE);
        if !on_piece {
            continue;
        }
        let cs = constraints(w, &around, v);
        let p = w.pos[v];
        match corner(&cs, p) {
            Some(q) if q.distance(p) <= reach => w.pos[v] = q,
            _ => {
                for &t in &around[v] {
                    if w.piece[t as usize] != FREE {
                        failed.insert(w.piece[t as usize]);
                    }
                }
            }
        }
    }
    failed
}

/// The point nearest `p` on all of `cs`.
pub(crate) fn corner(cs: &[Surface], p: DVec3) -> Option<DVec3> {
    match cs {
        [] => Some(p),
        [s] => Some(s.closest(p).1),
        [a, b] => refine_point(a, b, p, None),
        _ => {
            let mut x = p;
            for _ in 0..100 {
                let mut m = DMat3::ZERO;
                let mut r = DVec3::ZERO;
                let mut worst: f64 = 0.0;
                for s in cs {
                    let (uv, q) = s.closest(x);
                    let n = s.normal(uv);
                    worst = worst.max(q.distance(x));
                    let nn = DMat3::from_cols(n * n.x, n * n.y, n * n.z);
                    m += nn;
                    r += nn * (q - x);
                }
                if worst <= 0.01 * tol::LINEAR {
                    return Some(x);
                }
                // Damped: surfaces meeting along a common line leave the
                // corner free along it; stay near `x` there.
                x += (m + DMat3::IDENTITY * 1e-9).inverse() * r;
                if !x.is_finite() {
                    return None;
                }
            }
            cs.iter()
                .all(|s| s.distance(x) <= 0.01 * tol::LINEAR)
                .then_some(x)
        }
    }
}
