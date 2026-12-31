// SPDX-License-Identifier: AGPL-3.0-or-later
//! Elements of every shape: shape functions, integration points and geometry
//! in local coordinates. Tetrahedra are among them, so an engine that takes
//! mixed meshes needs nothing else; the engines on tetrahedra alone keep to
//! [`crate::tet`]. Design: `docs/design/element-shapes.md`.
//!
//! Local coordinates `r, s, t`:
//!
//! | Shape | Range |
//! |---|---|
//! | tetrahedron | `r, s, t >= 0`, `r + s + t <= 1` |
//! | brick | each from -1 to 1 |
//! | wedge | `r, s >= 0`, `r + s <= 1`, `t` from -1 to 1 |
//! | pyramid | `t` from 0 to 1, `r` and `s` from `t - 1` to `1 - t` |

mod brick;
mod element;
mod faces;
mod pyramid;
mod quad;
mod rules;
#[cfg(test)]
mod tests;
mod wedge;

pub use element::{Solid, SolidPoint};
pub use faces::{face_place, FacePoint};
pub use rules::{product_rule, stiffness_rule};

pub(crate) use quad::QuadFace;

use crate::{local_slopes, shape_values, ElementType};

/// A place in an element, `r, s, t`.
pub type Local = [f64; 3];

/// The most nodes an element has.
pub const MOST_NODES: usize = 20;

/// The shape functions at a place, and their slopes along `r`, `s` and `t`.
/// The entries after the nodes of the element are 0.
#[derive(Clone, Copy, Debug)]
pub struct Functions {
    pub n: [f64; MOST_NODES],
    pub slopes: [[f64; 3]; MOST_NODES],
}

impl Functions {
    const NONE: Functions = Functions {
        n: [0.0; MOST_NODES],
        slopes: [[0.0; 3]; MOST_NODES],
    };

    fn set(&mut self, node: usize, value: f64, slope: [f64; 3]) {
        self.n[node] = value;
        self.slopes[node] = slope;
    }

    /// Takes half of each middle function off the two corners of its edge:
    /// that makes the corner functions of the linear shape parabolic.
    fn hand_over(&mut self, ty: ElementType) {
        let first = ty.corner_count();
        for (k, &(a, b)) in ty.edges().iter().enumerate() {
            for corner in [a, b] {
                self.n[corner] -= 0.5 * self.n[first + k];
                for d in 0..3 {
                    self.slopes[corner][d] -= 0.5 * self.slopes[first + k][d];
                }
            }
        }
    }
}

/// The shape functions of an element of type `ty` at `p`.
pub fn functions(ty: ElementType, p: Local) -> Functions {
    let mut out = match ty.linear() {
        ElementType::Hex8 => brick::linear(p),
        ElementType::Wedge6 => wedge::linear(p),
        ElementType::Pyramid5 => pyramid::linear(p),
        _ => return of_tet(ty, p),
    };
    match ty {
        ElementType::Hex20 => brick::middles(p, &mut out),
        ElementType::Wedge15 => wedge::middles(p, &mut out),
        ElementType::Pyramid13 => pyramid::middles(p, &mut out),
        _ => return out,
    }
    out.hand_over(ty);
    out
}

fn of_tet(ty: ElementType, p: Local) -> Functions {
    let l = [1.0 - p[0] - p[1] - p[2], p[0], p[1], p[2]];
    let mut out = Functions::NONE;
    out.n[..10].copy_from_slice(&shape_values(ty, &l));
    out.slopes[..10].copy_from_slice(&local_slopes(ty, &l));
    out
}

/// The places of the corners.
pub fn corners(ty: ElementType) -> &'static [Local] {
    const TET: [Local; 4] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    match ty.linear() {
        ElementType::Hex8 => &brick::CORNERS,
        ElementType::Wedge6 => &wedge::CORNERS,
        ElementType::Pyramid5 => &pyramid::CORNERS,
        _ => &TET,
    }
}

/// The place of node `node`.
///
/// # Panics
/// When the type has no such node.
pub fn node_place(ty: ElementType, node: usize) -> Local {
    let corners = corners(ty);
    match node.checked_sub(corners.len()) {
        None => corners[node],
        Some(k) => {
            let (a, b) = ty.edges()[k];
            std::array::from_fn(|i| 0.5 * (corners[a][i] + corners[b][i]))
        }
    }
}

/// A place in the middle.
pub fn centre(ty: ElementType) -> Local {
    const THIRD: f64 = 1.0 / 3.0;
    match ty.linear() {
        ElementType::Hex8 => [0.0; 3],
        ElementType::Wedge6 => [THIRD, THIRD, 0.0],
        ElementType::Pyramid5 => [0.0, 0.0, 0.25],
        _ => [0.25; 3],
    }
}

/// How deep `p` lies in the element in its own coordinates; below 0 outside.
pub fn depth(ty: ElementType, p: Local) -> f64 {
    let [r, s, t] = p;
    match ty.linear() {
        ElementType::Hex8 => p.iter().map(|v| 1.0 - v.abs()).fold(1.0, f64::min),
        ElementType::Wedge6 => r.min(s).min(1.0 - r - s).min(1.0 - t.abs()),
        ElementType::Pyramid5 => t.min(1.0 - t - r.abs().max(s.abs())),
        _ => r.min(s).min(t).min(1.0 - r - s - t),
    }
}

/// Is `p` in the element, or outside by no more than `slack`?
pub fn holds(ty: ElementType, p: Local, slack: f64) -> bool {
    p.iter().all(|v| v.is_finite()) && depth(ty, p) >= -slack
}
