// SPDX-License-Identifier: AGPL-3.0-or-later
//! Integration over elements, faces and edges for the loads. The rules have
//! four Gauss points per direction: exact to degree 5 in an element and 6
//! on a triangle, enough for loads that vary linearly on curved elements. What
//! has to balance the stiffness or the mass takes the points of that.
//! Design: `docs/design/fe-conditions.md`.

use super::vector::{add, cross, dot, norm, scale, M3, V3};
use super::{position, ConditionError, Side};
use crate::element::{balance_rule, shape};
use crate::elements::Points as Which;
use crate::face_shape::{face_corners, face_functions, face_halves, FACE_NODES};
use crate::mass::mass_rule;
use crate::FeError;
use kangal_field::solid::MOST_NODES;
use kangal_field::{ElementType, Mesh};

/// Gauss-Legendre points and weights on `[0, 1]`.
const GAUSS: [(f64, f64); 4] = [
    (0.069_431_844_202_973_71, 0.173_927_422_568_726_93),
    (0.330_009_478_207_571_87, 0.326_072_577_431_273_07),
    (0.669_990_521_792_428_1, 0.326_072_577_431_273_07),
    (0.930_568_155_797_026_3, 0.173_927_422_568_726_93),
];

/// The position and the rows `dx/dr`, `dx/ds`, `dx/dt` at a local point.
pub(crate) fn local_map(mesh: &Mesh, conn: &[u32], n: &[f64], dn: &[V3]) -> (V3, M3) {
    let mut x = [0.0; 3];
    let mut j = [[0.0; 3]; 3];
    for (a, &node) in conn.iter().enumerate() {
        let p = mesh.nodes[node as usize];
        x = add(x, scale(p, n[a]));
        for (row, d) in j.iter_mut().zip(dn[a]) {
            *row = add(*row, scale(p, d));
        }
    }
    (x, j)
}

/// A point of an element: shape functions, gradients in space, position
/// and volume. The entries after the last node are 0.
pub(crate) struct VolumePoint {
    pub n: [f64; MOST_NODES],
    pub gradient: [V3; MOST_NODES],
    pub x: V3,
    pub dv: f64,
}

type Points = Vec<([f64; MOST_NODES], [V3; MOST_NODES], f64)>;

/// What is summed at the points.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of {
    Loads,
    Stiffness,
    Mass,
}

/// The integration points of the elements of a mesh.
pub(crate) struct VolumeRule {
    /// For each block of the mesh its type and points.
    blocks: Vec<(ElementType, Points)>,
    /// The bricks that stand alone, and what they take in the stiffness.
    alone: Option<(Which, Points)>,
}

impl VolumeRule {
    /// Of the loads.
    pub fn new(mesh: &Mesh) -> Self {
        VolumeRule::for_blocks(mesh, Of::Loads)
    }

    /// Of the stiffness, for all that it balances. With other points a strain
    /// the elements can follow freely leaves a stress in bent ones.
    pub fn of_stiffness(mesh: &Mesh) -> Self {
        VolumeRule::for_blocks(mesh, Of::Stiffness)
    }

    /// Of the mass.
    pub fn of_mass(mesh: &Mesh) -> Self {
        VolumeRule::for_blocks(mesh, Of::Mass)
    }

    fn for_blocks(mesh: &Mesh, of: Of) -> Self {
        let block = |b: &kangal_field::ElementBlock| {
            let places = match of {
                Of::Loads => load_rule(b.ty),
                Of::Stiffness => balance_rule(b.ty, false),
                Of::Mass => mass_rule(b.ty),
            };
            (b.ty, points(b.ty, &places))
        };
        let which = (of == Of::Stiffness).then(|| Which::of(mesh));
        let brick = ElementType::Hex20;
        VolumeRule {
            blocks: mesh.blocks.iter().map(block).collect(),
            alone: which.map(|w| (w, points(brick, &balance_rule(brick, true)))),
        }
    }

    /// The points of element `e`.
    fn points(&self, e: usize, ty: ElementType) -> &Points {
        if let Some((_, all)) = self.alone.as_ref().filter(|a| a.0.alone(e)) {
            return all;
        }
        let own = self.blocks.iter().find(|b| b.0 == ty);
        &own.expect("the rule was made for this mesh").1
    }

    /// Calls `visit` at each point of element `e` of the mesh it was made for.
    pub fn visit(
        &self,
        mesh: &Mesh,
        e: usize,
        mut visit: impl FnMut(&VolumePoint),
    ) -> Result<(), ConditionError> {
        let (ty, conn) = mesh.find_element(e).ok_or(FeError::BadReference)?;
        // Linear wedges and pyramids with one change of volume need nothing
        // else here: the mean of a constant stress is the same.
        for (n, dn, w) in self.points(e, ty) {
            let (x, j) = local_map(mesh, conn, n, dn);
            let c = [cross(j[1], j[2]), cross(j[2], j[0]), cross(j[0], j[1])];
            let det = dot(j[0], c[0]);
            if !(det > 0.0 && det.is_finite()) {
                return Err(FeError::BadElement(e).into());
            }
            let mut gradient = [[0.0; 3]; MOST_NODES];
            for (g, d) in gradient.iter_mut().zip(dn).take(conn.len()) {
                for (c, d) in c.iter().zip(d) {
                    *g = add(*g, scale(*c, d / det));
                }
            }
            visit(&VolumePoint {
                n: *n,
                gradient,
                x,
                dv: w * det,
            });
        }
        Ok(())
    }
}

/// The points of a load that changes evenly over an element.
pub(crate) fn load_rule(ty: ElementType) -> Vec<(V3, f64)> {
    if !ty.is_tet() {
        return kangal_field::solid::product_rule(ty);
    }
    let mut places = Vec::with_capacity(64);
    for (u, wu) in GAUSS {
        for (v, wv) in GAUSS {
            for (t, wt) in GAUSS {
                let p = [u, v * (1.0 - u), t * (1.0 - u) * (1.0 - v)];
                places.push((p, wu * wv * wt * (1.0 - u) * (1.0 - u) * (1.0 - v)));
            }
        }
    }
    places
}

fn points(ty: ElementType, places: &[(V3, f64)]) -> Points {
    let at = |&(p, w): &(V3, f64)| {
        let (n, dn) = shape(ty, p);
        (n, dn, w)
    };
    places.iter().map(at).collect()
}

/// The nodes of an element face: corners, then the middles of its sides.
#[derive(Clone, Copy)]
pub(crate) struct FaceNodes {
    ids: [u32; FACE_NODES],
    count: usize,
    x: [V3; FACE_NODES],
}

impl FaceNodes {
    pub fn new(mesh: &Mesh, side: Side) -> Result<Self, ConditionError> {
        let own = mesh.face_nodes(side.0 as usize, side.1 as usize);
        let own = own.ok_or(FeError::BadReference)?;
        let mut out = FaceNodes {
            ids: [0; FACE_NODES],
            count: own.len(),
            x: [[0.0; 3]; FACE_NODES],
        };
        for (i, id) in own.into_iter().enumerate() {
            (out.ids[i], out.x[i]) = (id, position(mesh, id)?);
        }
        Ok(out)
    }

    pub fn ids(&self) -> &[u32] {
        &self.ids[..self.count]
    }

    pub fn corners(&self) -> &[V3] {
        &self.x[..face_corners(self.count)]
    }

    /// The flat pieces of its coordinates.
    fn halves(&self) -> &'static [Piece] {
        face_halves(face_corners(self.count))
    }

    /// The shape functions, the position and the area vector (outward, per
    /// unit of the local coordinates) at a local point.
    pub fn at(&self, p: [f64; 2]) -> ([f64; FACE_NODES], V3, V3) {
        let s = self.stretched(p);
        (s.n, s.x, cross(s.along[0], s.along[1]))
    }

    /// The same with how the face lies along its local coordinates.
    pub fn stretched(&self, p: [f64; 2]) -> Stretched {
        let (n, dn) = face_functions(self.count, p);
        let (mut x, mut t1, mut t2) = ([0.0; 3], [0.0; 3], [0.0; 3]);
        for i in 0..self.count {
            x = add(x, scale(self.x[i], n[i]));
            t1 = add(t1, scale(self.x[i], dn[i][0]));
            t2 = add(t2, scale(self.x[i], dn[i][1]));
        }
        Stretched {
            n,
            dn,
            x,
            along: [t1, t2],
        }
    }

    /// Calls `visit` with its integration points and their weights.
    pub fn visit(&self, mut visit: impl FnMut(&Stretched, f64)) {
        for piece in self.halves() {
            for (p, w) in in_piece(piece) {
                visit(&self.stretched(p), w);
            }
        }
    }
}

/// The integration points of a piece of a face, the weights in its area.
fn in_piece([a, b, c]: &Piece) -> Vec<([f64; 2], f64)> {
    let (e1, e2) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let size = (e1[0] * e2[1] - e1[1] * e2[0]).abs();
    let mut out = Vec::with_capacity(16);
    for (u, wu) in GAUSS {
        for (v, wv) in GAUSS {
            let v = v * (1.0 - u);
            let p = [0, 1].map(|k| a[k] + u * e1[k] + v * e2[k]);
            out.push((p, wu * wv * (1.0 - u) * size));
        }
    }
    out
}

/// A point of a face with the slopes of position and shape functions along
/// its local coordinates.
pub(crate) struct Stretched {
    pub n: [f64; FACE_NODES],
    pub dn: [[f64; 2]; FACE_NODES],
    pub x: V3,
    pub along: [V3; 2],
}

/// A point of a loaded face.
pub(crate) struct FacePoint<'a> {
    pub nodes: &'a [u32],
    pub n: &'a [f64],
    pub x: V3,
    /// Out of the material, length one.
    pub normal: V3,
    pub da: f64,
}

/// A triangle in the local coordinates of a face.
type Piece = [[f64; 2]; 3];

/// Where a load acts: positive inside. Arguments: position, outward normal.
pub(crate) type Region<'a> = &'a dyn Fn(V3, V3) -> f64;

/// Calls `visit` at the integration points of `faces`; with a `region`,
/// only over the part where it is positive, cut along its zero line
/// (exactly for a linear region on straight elements).
pub(crate) fn visit_faces(
    mesh: &Mesh,
    faces: &[Side],
    region: Option<Region>,
    mut visit: impl FnMut(&FacePoint),
) -> Result<(), ConditionError> {
    if faces.is_empty() {
        return Err(ConditionError::Empty("faces"));
    }
    for &side in faces {
        let face = FaceNodes::new(mesh, side)?;
        let whole = face.halves();
        let pieces: Vec<Piece> = match region {
            Some(level) => {
                let level = |p: [f64; 2]| {
                    let (_, x, area) = face.at(p);
                    level(x, scale(area, 1.0 / norm(area)))
                };
                let of = |half: &Piece| positive_pieces(&level, half);
                whole.iter().flat_map(of).collect()
            }
            None => whole.to_vec(),
        };
        for piece in &pieces {
            for (p, weight) in in_piece(piece) {
                let (n, x, area) = face.at(p);
                let length = norm(area);
                if !(length > 0.0 && length.is_finite()) {
                    return Err(FeError::BadElement(side.0 as usize).into());
                }
                visit(&FacePoint {
                    nodes: face.ids(),
                    n: &n[..face.count],
                    x,
                    normal: scale(area, 1.0 / length),
                    da: weight * length,
                });
            }
        }
    }
    Ok(())
}

/// The part of the piece `whole` where `level` is positive.
fn positive_pieces(level: &dyn Fn([f64; 2]) -> f64, whole: &Piece) -> Vec<Piece> {
    const CUTS: usize = 4;
    let step = 1.0 / CUTS as f64;
    let [a, b, c] = *whole;
    let at = |i: usize, j: usize| {
        let (u, v) = (i as f64 * step, j as f64 * step);
        [0, 1].map(|k| a[k] + u * (b[k] - a[k]) + v * (c[k] - a[k]))
    };
    let mut value = [[0.0; CUTS + 1]; CUTS + 1];
    let (mut some, mut all) = (false, true);
    for (i, row) in value.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate().take(CUTS + 1 - i) {
            *v = level(at(i, j));
            some |= *v > 0.0;
            all &= *v >= 0.0;
        }
    }
    if !some {
        return Vec::new();
    }
    if all {
        return vec![*whole];
    }
    let mut out = Vec::new();
    let mut cut = |corners: [(usize, usize); 3]| {
        clip(corners.map(|(i, j)| (at(i, j), value[i][j])), &mut out);
    };
    for i in 0..CUTS {
        for j in 0..CUTS - i {
            cut([(i, j), (i + 1, j), (i, j + 1)]);
            if i + j + 2 <= CUTS {
                cut([(i + 1, j), (i + 1, j + 1), (i, j + 1)]);
            }
        }
    }
    out
}

/// Adds the part of a triangle where the linear function with the given
/// corner values is positive.
fn clip(corners: [([f64; 2], f64); 3], out: &mut Vec<Piece>) {
    let mut polygon: Vec<[f64; 2]> = Vec::with_capacity(4);
    for k in 0..3 {
        let ((p, a), (q, b)) = (corners[k], corners[(k + 1) % 3]);
        if a >= 0.0 {
            polygon.push(p);
        }
        if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
            let t = a / (a - b);
            polygon.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
        }
    }
    for k in 2..polygon.len() {
        out.push([polygon[0], polygon[k - 1], polygon[k]]);
    }
}

/// Calls `visit(shape functions, position, length)` at the integration
/// points of the curve through `x`: its ends, then its middle if it has one.
pub(crate) fn visit_curve(x: &[V3], mut visit: impl FnMut(&[f64], V3, f64)) {
    for (s, w) in GAUSS {
        let (n, d) = if x.len() == 3 {
            (
                [
                    (1.0 - s) * (1.0 - 2.0 * s),
                    s * (2.0 * s - 1.0),
                    4.0 * s * (1.0 - s),
                ],
                [4.0 * s - 3.0, 4.0 * s - 1.0, 4.0 - 8.0 * s],
            )
        } else {
            ([1.0 - s, s, 0.0], [-1.0, 1.0, 0.0])
        };
        let (mut p, mut t) = ([0.0; 3], [0.0; 3]);
        for (i, x) in x.iter().enumerate() {
            p = add(p, scale(*x, n[i]));
            t = add(t, scale(*x, d[i]));
        }
        visit(&n[..x.len()], p, w * norm(t));
    }
}
