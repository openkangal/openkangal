// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places on the faces of an element, and integration points there.

use super::rules::{face_square, face_triangle};
use super::{corners, functions, Local, Solid, MOST_NODES};
use crate::vec3::{cross, V3};
use crate::ElementType;

/// A point of a face to integrate at.
#[derive(Clone, Copy, Debug)]
pub struct FacePoint {
    /// The place in the element.
    pub local: Local,
    pub place: V3,
    /// The shape functions of the element's nodes; 0 at those not on the face.
    pub n: [f64; MOST_NODES],
    /// The area that belongs to the point along the outward normal.
    pub area: V3,
}

/// The place in the element of the point `(u, v)` of face `face`, and the way
/// there along `u` and `v`. On a triangle both begin at the first corner and
/// reach 1 at the next and the last; on a four-sided face they go from -1 to
/// 1 along the first and the last edge.
pub fn face_place(ty: ElementType, face: usize, [u, v]: [f64; 2]) -> (Local, [Local; 2]) {
    let own = ty.faces()[face];
    let at = |i: usize| corners(ty)[own[i]];
    let (first, next, last) = (at(0), at(1), at(own.len() - 1));
    let half = if own.len() == 3 { 1.0 } else { 0.5 };
    let along: [Local; 2] =
        [next, last].map(|to| std::array::from_fn(|k| half * (to[k] - first[k])));
    let [u, v] = if own.len() == 3 {
        [u, v]
    } else {
        [u + 1.0, v + 1.0]
    };
    let local = std::array::from_fn(|k| first[k] + u * along[0][k] + v * along[1][k]);
    (local, along)
}

impl Solid {
    /// The points of a load on face `face`; exact for a constant one on a bent
    /// face too.
    pub fn face_points(&self, face: usize) -> Vec<FacePoint> {
        let parabolic = self.ty.is_parabolic();
        let rule = if self.ty.faces()[face].len() == 3 {
            face_triangle(parabolic)
        } else {
            face_square(parabolic)
        };
        let point = |(at, w): ([f64; 2], f64)| {
            let (local, n, area) = self.on_face(face, at);
            FacePoint {
                local,
                place: self.sum(&n),
                n,
                area: area.map(|x| w * x),
            }
        };
        rule.into_iter().map(point).collect()
    }

    /// The area of `face` for a unit of the coordinates of [`face_place`] at
    /// `at`, along the outward normal.
    pub fn face_area(&self, face: usize, at: [f64; 2]) -> V3 {
        self.on_face(face, at).2
    }

    fn on_face(&self, face: usize, at: [f64; 2]) -> (Local, [f64; MOST_NODES], V3) {
        let (local, along) = face_place(self.ty, face, at);
        let f = functions(self.ty, local);
        let axes = self.along(&f.slopes);
        let [a, b] = along.map(|d| {
            let part = |k: usize| (0..3).map(|i| axes[i][k] * d[i]).sum::<f64>();
            [part(0), part(1), part(2)]
        });
        (local, f.n, cross(a, b))
    }
}
