// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an element makes of a temperature or a free strain given at its nodes.
//! It can only follow a strain one degree below its displacements, so it takes
//! the best fit of that degree: the mean, or an even slope in space. The rest
//! would come out as a false stress. Design: `docs/design/element-shapes.md`,
//! "Warmth".

use super::thermal::rise_of_tet;
use super::vector::{dot, solve3, sub, V3};
use crate::element::{shape, solid_of};
use kangal_field::solid::{self, Solid};
use kangal_field::{ElementType, Mesh};

/// The most corners an element has.
pub(crate) const CORNERS: usize = 8;

/// One value for each corner; 0 after the last one. In between the linear
/// functions of the corners hold.
pub(crate) type AtCorners = [f64; CORNERS];

/// The fit in element `e` of the values `of` at its nodes.
pub(crate) fn fitted(mesh: &Mesh, e: usize, of: impl Fn(u32) -> f64) -> AtCorners {
    let (ty, conn) = (mesh.element_type(e), mesh.element(e));
    let value = |a: usize| of(conn[a]);
    if ty.is_tet() {
        let mut out = [0.0; CORNERS];
        out[..4].copy_from_slice(&rise_of_tet(ty, &value));
        return out;
    }
    let solid = solid_of(ty, &mesh.nodes, conn);
    let values: Vec<f64> = (0..conn.len()).map(value).collect();
    slope(&solid, &values)
}

/// Least squares over the volume: the mean, and with middle nodes a slope.
fn slope(solid: &Solid, values: &[f64]) -> AtCorners {
    let mut out = [0.0; CORNERS];
    let corners = solid.ty.corner_count();
    // Each point with its volume, place and value.
    let point = |(p, volume): ([f64; 3], f64)| {
        let n = solid::functions(solid.ty, p).n;
        let value: f64 = n.iter().zip(values).map(|(n, v)| n * v).sum();
        (volume, solid.place(p), value)
    };
    let points: Vec<(f64, V3, f64)> = solid.volume_points().into_iter().map(point).collect();
    let volume: f64 = points.iter().map(|p| p.0).sum();
    let mean = points.iter().map(|p| p.0 * p.2).sum::<f64>() / volume;
    let mut along = [0.0; 3];
    let mut middle = [0.0; 3];
    if solid.ty.is_parabolic() {
        middle = [0, 1, 2].map(|k| points.iter().map(|p| p.0 * p.1[k]).sum::<f64>() / volume);
        let mut square = [[0.0; 3]; 3];
        let mut right = [0.0; 3];
        for (volume, place, value) in &points {
            let arm = sub(*place, middle);
            for i in 0..3 {
                right[i] += volume * arm[i] * (value - mean);
                (0..3).for_each(|j| square[i][j] += volume * arm[i] * arm[j]);
            }
        }
        // A flat element has no slope across it; the engine refuses it anyway.
        along = solve3(&square, right).unwrap_or([0.0; 3]);
    }
    for (out, x) in out.iter_mut().zip(&solid.x).take(corners) {
        *out = mean + dot(along, sub(*x, middle));
    }
    out
}

/// The linear functions of the corners at `p`.
pub(crate) fn linear_at(ty: ElementType, p: [f64; 3]) -> AtCorners {
    corner_weights(ty.linear(), &shape(ty.linear(), p).0)
}

/// The linear functions of the corners where the shape functions are `n`: a
/// linear function is its value at the corners (1) and at the middles of its
/// edges (1/2).
pub(crate) fn corner_weights(ty: ElementType, n: &[f64]) -> AtCorners {
    let mut l = [0.0; CORNERS];
    let corners = ty.corner_count();
    l[..corners].copy_from_slice(&n[..corners]);
    if ty.is_parabolic() {
        for (own, &(a, b)) in n[corners..].iter().zip(ty.edges()) {
            l[a] += 0.5 * own;
            l[b] += 0.5 * own;
        }
    }
    l
}

/// The same at node `a`.
pub(crate) fn weights_at_node(ty: ElementType, a: usize) -> AtCorners {
    let mut l = [0.0; CORNERS];
    match a.checked_sub(ty.corner_count()) {
        None => l[a] = 1.0,
        Some(k) => {
            let (i, j) = ty.edges()[k];
            (l[i], l[j]) = (0.5, 0.5);
        }
    }
    l
}

pub(crate) fn at_corners(values: &AtCorners, weights: &AtCorners) -> f64 {
    values.iter().zip(weights).map(|(v, w)| v * w).sum()
}

/// `value` everywhere.
pub(crate) fn even(value: f64) -> AtCorners {
    [value; CORNERS]
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::generate::{box_mixed, linspace, Cell};

    /// An even slope of the temperature is its own fit in a pushed element of
    /// every shape, and the mean stays when it is not even.
    #[test]
    fn an_even_slope_is_its_own_fit() {
        let line = linspace(0.0, 2.0, 2);
        let kinds = [Cell::Brick, Cell::Joint];
        let mut mesh = box_mixed(&line, &line, &line, |[i, _, _]| kinds[i]).to_parabolic();
        mesh.map_nodes(|[x, y, z]| [x + 0.1 * y * z, y - 0.05 * x * z, z + 0.08 * x * y]);
        let even = |p: V3| 3.0 + 2.0 * p[0] - p[1] + 0.5 * p[2];
        for e in 0..mesh.element_count() {
            let found = fitted(&mesh, e, |n| even(mesh.nodes[n as usize]));
            for (c, n) in mesh.element(e).iter().enumerate() {
                if c < mesh.element_type(e).corner_count() {
                    let want = even(mesh.nodes[*n as usize]);
                    assert!((found[c] - want).abs() < 1e-10, "{e} {c}");
                }
            }
        }
    }

    #[test]
    fn corner_functions_come_back_from_the_parabolic_ones() {
        for ty in ElementType::ALL {
            let p = solid::centre(ty).map(|v| 0.8 * v + 0.02);
            let (from, own) = (corner_weights(ty, &shape(ty, p).0), linear_at(ty, p));
            assert!(
                (0..CORNERS).all(|c| (from[c] - own[c]).abs() < 1e-14),
                "{ty:?}"
            );
        }
    }
}
