// SPDX-License-Identifier: AGPL-3.0-or-later
//! The per-direction squash of a free-form face's parameter chart for
//! tessellation (docs/design/nurbs-face.md §3).

use super::RULING_COMPRESSION;
use crate::surface::Surface;
use glam::{DVec2, DVec3};

/// How much each parameter direction of a free-form face (extrusion, sweep,
/// B-spline) is compressed in its chart: the square root of the direction's
/// largest normal curvature over the face's parameter box (sampled) relative to
/// the other's, at least `1 / RULING_COMPRESSION`. Chord error grows with the
/// square of an edge's length times the curvature along it, so a long thin tube
/// swept along a gentle curve may have triangles that much longer along its
/// centre line than around it: isotropic triangles of the tube's small radius
/// would be over a hundred thousand per face (a pipe of radius 2 along a 300
/// long spline). Only the shape follows this; the chord tolerance is checked on
/// every triangle. `(1, 1)` for every other surface.
pub(super) fn squash(surface: &Surface, rings: &[Vec<(DVec2, DVec3)>]) -> DVec2 {
    if !matches!(
        surface,
        Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_)
    ) {
        return DVec2::ONE;
    }
    let mut all = rings.iter().flatten().map(|q| q.0);
    let Some(first) = all.next() else {
        return DVec2::ONE;
    };
    let (lo, hi) = all.fold((first, first), |(lo, hi), q| (lo.min(q), hi.max(q)));
    const N: usize = 8;
    let mut k = DVec2::ZERO;
    for i in 0..=N {
        for j in 0..=N {
            let f = DVec2::new(i as f64, j as f64) / N as f64;
            let uv = lo + (hi - lo) * f;
            let [su, sv] = surface.d1(uv);
            let [suu, _, svv] = surface.d2(uv);
            let (lu, lv) = (su.length_squared(), sv.length_squared());
            let Some(n) = su.cross(sv).try_normalize() else {
                continue;
            };
            if !(lu > 0.0 && lv > 0.0) {
                continue;
            }
            let (ku, kv) = ((suu.dot(n) / lu).abs(), (svv.dot(n) / lv).abs());
            if ku.is_finite() && kv.is_finite() {
                k = k.max(DVec2::new(ku, kv));
            }
        }
    }
    let top = k.max_element();
    if !(top > 0.0 && top.is_finite()) {
        return DVec2::ONE;
    }
    let floor = top / (RULING_COMPRESSION * RULING_COMPRESSION);
    (k.max(DVec2::splat(floor)) / top).map(f64::sqrt)
}
