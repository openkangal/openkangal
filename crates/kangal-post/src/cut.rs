// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a function over the solid passes through zero: the triangles of a
//! section and of a surface of equal value, and the skin on one side.

use glam::DVec3;

use crate::element::{kind, sub_tets, sub_triangles};
use crate::error::PostError;
use crate::field::{Location, ResultField};
use crate::measure::Measure;
use crate::model::Model;
use crate::sheet::{node_corner, Corner, Sheet, SheetTriangle};
use crate::spots;

/// A function over the solid. A node on the surface has exactly zero, and zero
/// counts as the positive side.
pub(crate) struct Level<'a> {
    /// At the nodes, then at the other spots of the model.
    at_node: Vec<f64>,
    at: &'a dyn Fn(u32, DVec3) -> f64,
}

impl<'a> Level<'a> {
    /// `at_node` per node of the mesh, `at` inside elements; values below
    /// `rounding` are zero.
    pub fn new(
        model: &Model,
        mut at_node: Vec<f64>,
        rounding: f64,
        at: &'a dyn Fn(u32, DVec3) -> f64,
    ) -> Self {
        let others = model.spots().places().iter();
        at_node.extend(others.map(|&(element, natural)| at(element, natural)));
        for v in &mut at_node {
            if v.abs() <= rounding {
                *v = 0.0;
            }
        }
        Level { at_node, at }
    }

    /// Where the line between two local nodes passes through zero. One of them
    /// is negative, the other is not. Both elements at a common line find the
    /// same point.
    fn crossing(&self, model: &Model, element: u32, a: usize, b: usize) -> Corner {
        let nodes = model.spots_of(element);
        let (a, b) = if nodes[a] < nodes[b] { (a, b) } else { (b, a) };
        let (fa, fb) = (
            self.at_node[nodes[a] as usize],
            self.at_node[nodes[b] as usize],
        );
        if fa == 0.0 {
            return node_corner(model, element, a);
        }
        if fb == 0.0 {
            return node_corner(model, element, b);
        }
        let count = model.element(element).len();
        let (from, to) = (spots::natural(count, a), spots::natural(count, b));
        let natural =
            from + root(fa, fb, |t| (self.at)(element, from + t * (to - from))) * (to - from);
        Corner {
            key: (nodes[a], nodes[b]),
            natural,
            point: model.position(element, natural),
        }
    }

    /// The triangles of the surface, turned to the positive side. A surface
    /// along element faces takes them from the elements on the negative side.
    pub fn surface(&self, model: &Model) -> Sheet {
        let mut sheet = Sheet::default();
        for element in 0..model.element_count() as u32 {
            let count = model.element(element).len();
            let nodes = model.spots_of(element);
            for tet in sub_tets(count) {
                let positive = tet.map(|i| self.at_node[nodes[i] as usize] >= 0.0);
                let above = positive.iter().filter(|p| **p).count();
                if above == 0 || above == 4 {
                    continue;
                }
                let mut add = |lines: [(usize, usize); 3]| {
                    let corners = lines.map(|(a, b)| self.crossing(model, element, a, b));
                    let [a, b, c] = corners.map(|c| c.key);
                    if a != b && b != c && c != a {
                        sheet.triangles.push(SheetTriangle { element, corners });
                    }
                };
                if above == 2 {
                    // Negative a, b and positive c, d, as an even order of the
                    // corners: a c, a d, b d, b c go round the positive side.
                    let [a, b, c, d] = even_order(positive).map(|i| tet[i]);
                    add([(a, c), (a, d), (b, d)]);
                    add([(a, c), (b, d), (b, c)]);
                } else {
                    // The three lines from the corner alone on its side; the
                    // face opposite it is ordered to look away from it.
                    let alone = (0..4).find(|&i| positive[i] == (above == 1)).unwrap_or(0);
                    let [p, q, r] = kangal_field::TET_FACES[alone].map(|i| tet[i]);
                    let alone = tet[alone];
                    if above == 1 {
                        add([(alone, p), (alone, r), (alone, q)]);
                    } else {
                        add([(alone, p), (alone, q), (alone, r)]);
                    }
                }
            }
        }
        sheet
    }

    /// Outer faces lying in the surface with their solid on the positive side,
    /// turned to it: the part of a surface that [`Level::surface`] leaves out.
    pub fn outer_faces_in_surface(&self, model: &Model) -> Sheet {
        let mut sheet = Sheet::default();
        for &(element, face) in model.outer_faces() {
            let count = model.element(element).len();
            let nodes = model.spots_of(element);
            // The corner across the face of a tetrahedron, else the middle.
            let ty = kind(count);
            let inside = match ty.is_tet() {
                true => face as usize,
                false => spots::middle(ty),
            };
            let opposite = self.at_node[nodes[inside] as usize];
            if opposite <= 0.0 {
                continue;
            }
            for t in sub_triangles(count, face as usize) {
                if t.iter().all(|&i| self.at_node[nodes[i] as usize] == 0.0) {
                    let [a, b, c] = t.map(|i| node_corner(model, element, i));
                    sheet.triangles.push(SheetTriangle {
                        element,
                        corners: [a, c, b],
                    });
                }
            }
        }
        sheet
    }

    /// The outer faces on the negative side, trimmed at the surface. Triangles
    /// lying in the surface belong to it, not to the skin.
    pub fn skin_below(&self, model: &Model) -> Sheet {
        let mut sheet = Sheet::default();
        for &(element, face) in model.outer_faces() {
            let count = model.element(element).len();
            let nodes = model.spots_of(element);
            let value = |i: usize| self.at_node[nodes[i] as usize];
            for t in sub_triangles(count, face as usize) {
                if t.iter().all(|&i| value(i) >= 0.0) {
                    continue;
                }
                let mut border: Vec<Corner> = Vec::with_capacity(4);
                for i in 0..3 {
                    let (a, b) = (t[i], t[(i + 1) % 3]);
                    if value(a) <= 0.0 {
                        border.push(node_corner(model, element, a));
                    }
                    if value(a) * value(b) < 0.0 {
                        border.push(self.crossing(model, element, a, b));
                    }
                }
                for i in 2..border.len() {
                    sheet.triangles.push(SheetTriangle {
                        element,
                        corners: [border[0], border[i - 1], border[i]],
                    });
                }
            }
        }
        sheet
    }
}

/// The two negative corners, then the two positive ones, as an even
/// permutation of 0 1 2 3.
fn even_order(positive: [bool; 4]) -> [usize; 4] {
    let mut order = [0, 1, 2, 3];
    order.sort_by_key(|&i| positive[i]);
    let mut swaps = 0;
    for i in 0..4 {
        swaps += order[i + 1..]
            .iter()
            .filter(|&&later| later < order[i])
            .count();
    }
    if swaps % 2 == 1 {
        order.swap(2, 3);
    }
    order
}

/// Where `f` passes through zero between 0 and 1, given its values at both,
/// which have opposite signs. Regula falsi with the Illinois correction: exact
/// at once for a straight `f`.
fn root(at_zero: f64, at_one: f64, f: impl Fn(f64) -> f64) -> f64 {
    let (mut a, mut fa, mut b, mut fb) = (0.0, at_zero, 1.0, at_one);
    let close = 1e-15 * (at_zero.abs() + at_one.abs());
    let mut t = 0.0;
    for _ in 0..100 {
        t = (a * fb - b * fa) / (fb - fa);
        let ft = f(t);
        if ft.abs() <= close || b - a <= 1e-15 {
            break;
        }
        if (ft > 0.0) == (fb > 0.0) {
            (b, fb) = (t, ft);
            fa *= 0.5;
        } else {
            (a, fa) = (t, ft);
            fb *= 0.5;
        }
    }
    t
}

/// The surface where a quantity has the value `level`, turned to the larger
/// values. It needs a field at nodes: one per element has no such surface;
/// average it first.
pub fn iso_surface(
    model: &Model,
    field: &ResultField,
    measure: impl Into<Measure>,
    level: f64,
) -> Result<Sheet, PostError> {
    let measure = measure.into();
    if field.location() != Location::Node {
        return Err(PostError::Measure {
            field: field.name().into(),
            reason: "a surface of equal value needs values at nodes; average them first",
        });
    }
    if !level.is_finite() {
        return Err(PostError::Input("The value of the surface is not a number"));
    }
    let values = measure.values(model, field)?;
    let largest = values.iter().fold(level.abs(), |m, v| m.max(v.abs()));
    let at = |element: u32, natural: DVec3| {
        let p = model.position(element, natural);
        measure.at(model, field, element, natural, p) - level
    };
    let below = values.iter().map(|v| v - level).collect();
    Ok(Level::new(model, below, 1e-13 * largest, &at).surface(model))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_of_straight_and_curved_functions() {
        assert!((root(-1.0, 3.0, |t| 4.0 * t - 1.0) - 0.25).abs() < 1e-15);
        let curved = |t: f64| t * t + 0.1 * t - 0.5;
        let t = root(curved(0.0), curved(1.0), curved);
        assert!(curved(t).abs() < 1e-14);
    }

    #[test]
    fn orders_are_even() {
        for a in 0..4 {
            for b in a + 1..4 {
                let positive = [0, 1, 2, 3].map(|i| i != a && i != b);
                let [p, q, r, s] = even_order(positive).map(|i| spots::natural(4, i));
                assert!((q - p).cross(r - p).dot(s - p) > 0.0);
            }
        }
    }
}
