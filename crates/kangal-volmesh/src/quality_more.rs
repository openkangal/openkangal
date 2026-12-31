// SPDX-License-Identifier: AGPL-3.0-or-later
//! Measures beside angles, shape and Jacobian: how far an element is
//! stretched (condition number), how thin it is for its edges, how sharp its
//! corners are, how much larger it is than its neighbour and how far its
//! middle nodes stand off.
//!
//! Formulas and their usual good ranges: Stimpson and others, "The Verdict
//! geometric quality library", SAND2007-1751.
//! Design: `docs/design/mesh-quality.md`.

use glam::DVec3;
use kangal_field::{ElementType, Mesh};

/// The measures of the straight tet on the corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stretch {
    pub condition: f64,
    pub edge_to_volume: f64,
    pub corner_jacobian: f64,
}

/// Those of a tet without volume.
pub(crate) const FLAT: Stretch = Stretch {
    condition: f64::INFINITY,
    edge_to_volume: f64::INFINITY,
    corner_jacobian: 0.0,
};

/// `six_v`: six times the signed volume; `squares`: the sum of the squared
/// lengths of the edges.
pub(crate) fn stretch(p: [DVec3; 4], six_v: f64, squares: f64) -> Stretch {
    let around = |i: usize| -> f64 {
        let others = (0..4).filter(|&k| k != i);
        others.map(|k| p[k].distance(p[i])).product()
    };
    let largest = (0..4).map(around).fold(six_v.abs(), f64::max);
    let corner_jacobian = six_v * 2f64.sqrt() / largest;
    if six_v <= 0.0 {
        return Stretch {
            corner_jacobian,
            ..FLAT
        };
    }
    let mean = (squares / 6.0).sqrt();
    Stretch {
        condition: condition(p),
        edge_to_volume: (mean.powi(3) * 2f64.sqrt() / (2.0 * six_v)).max(1.0),
        corner_jacobian,
    }
}

/// `|T| |T⁻¹| / 3` of the map from the regular tet onto this one.
fn condition(p: [DVec3; 4]) -> f64 {
    let [u, v, w] = [p[1] - p[0], p[2] - p[0], p[3] - p[0]];
    // The edges times the inverse of those of the regular tet.
    let t = [
        u,
        (v * 2.0 - u) / 3f64.sqrt(),
        w * 1.5f64.sqrt() - (u + v) / 6f64.sqrt(),
    ];
    // The rows of the inverse, times the determinant.
    let r = [t[1].cross(t[2]), t[2].cross(t[0]), t[0].cross(t[1])];
    let size = |m: &[DVec3; 3]| m.iter().map(|c| c.length_squared()).sum::<f64>().sqrt();
    let det = t[0].dot(r[0]);
    if det > 0.0 {
        (size(&t) * size(&r) / (3.0 * det)).max(1.0)
    } else {
        f64::INFINITY
    }
}

/// The farthest a middle node of a parabolic tet stands from the middle of
/// its two corners, over their distance.
pub(crate) fn middle_offset(x: &[DVec3; 10]) -> f64 {
    offset_of_middles(ElementType::Tet10, x)
}

/// The same for a parabolic element of any shape.
pub(crate) fn offset_of_middles(ty: ElementType, x: &[DVec3]) -> f64 {
    let of = |(k, &(a, b)): (usize, &(usize, usize))| {
        let chord = x[a].distance(x[b]);
        let off = x[ty.corner_count() + k].distance((x[a] + x[b]) * 0.5);
        if off > 0.0 {
            off / chord
        } else {
            0.0
        }
    };
    ty.edges()
        .iter()
        .enumerate()
        .map(of)
        .fold(0.0, kangal_field::larger)
}

/// The volume of an element whose edges are all 1 long, over that of a tetrahedron.
pub(crate) fn of_even_shape(ty: ElementType) -> f64 {
    let own = match ty.linear() {
        ElementType::Hex8 => 1.0,
        ElementType::Wedge6 => 0.75f64.sqrt() / 2.0,
        ElementType::Pyramid5 => 0.5f64.sqrt() / 3.0,
        _ => return 1.0,
    };
    own * 72f64.sqrt()
}

/// For each element of `volumes`, counted through the blocks, the largest
/// ratio of its volume and that of a neighbour over a side, the larger over
/// the smaller; 1 for one without a neighbour. Each volume counts against that of
/// its shape with all edges alike: a tetrahedron on a brick of its size is no jump.
pub(crate) fn size_jumps(mesh: &Mesh, volumes: &[f64]) -> Vec<f64> {
    let mut sides: Vec<([u32; 4], u32)> = Vec::with_capacity(4 * volumes.len());
    let mut volumes = volumes.to_vec();
    for (e, ty, c) in mesh.elements() {
        volumes[e] /= of_even_shape(ty);
        for f in ty.faces() {
            // A side with three corners keeps the last place empty.
            let mut n = [u32::MAX; 4];
            n.iter_mut().zip(*f).for_each(|(n, i)| *n = c[*i]);
            n.sort_unstable();
            sides.push((n, e as u32));
        }
    }
    sides.sort_unstable();
    let mut out = vec![1.0f64; volumes.len()];
    for w in sides.windows(2) {
        if w[0].0 != w[1].0 {
            continue;
        }
        let [a, b] = [w[0].1 as usize, w[1].1 as usize];
        let (small, large) = (volumes[a].min(volumes[b]), volumes[a].max(volumes[b]));
        let jump = if small > 0.0 {
            large / small
        } else {
            f64::INFINITY
        };
        out[a] = out[a].max(jump);
        out[b] = out[b].max(jump);
    }
    out
}

#[cfg(test)]
#[path = "quality_more_tests.rs"]
mod tests;
