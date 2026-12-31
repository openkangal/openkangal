// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a skin pushes a node back that is below it, also at its edges. The push
//! is the slope of an energy that nowhere jumps: a node that leaves a face
//! over its edge, or comes below it there, is let go or taken little by little.
//! A push that begins or ends all at once makes energy out of nothing. Design:
//! `docs/design/impact.md`, "Contact".

use crate::vec3::{add_to, dot, length, scale, V3};

/// Beside the edge of a face the push fades over this part of the deepest
/// place a node is looked for, and twice its depth: edges of bodies that lie
/// on each other move a little and still hold.
const FADES: f64 = 0.05;
/// Facets around a place whose directions differ; more say nothing new.
const MOST: usize = 12;
/// Directions closer than this (one less the cosine) are one.
const ONE: f64 = 1e-12;
/// Rounds of the search for the part of a way that goes along the directions.
const ROUNDS: usize = 30;

/// The directions of the facets that are nearest to a node, all as near.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Sides {
    normals: [V3; MOST],
    count: usize,
}

impl Sides {
    pub fn add(&mut self, normal: V3) {
        let known = |n: &V3| dot(*n, normal) > 1.0 - ONE;
        if self.count < MOST && !self.all().iter().any(known) {
            self.normals[self.count] = normal;
            self.count += 1;
        }
    }

    fn all(&self) -> &[V3] {
        &self.normals[..self.count]
    }
}

/// How a node is below a skin. Push and energy are those of a spring of
/// stiffness 1.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Under {
    /// How deep below the faces, not counting how far beside them.
    pub depth: f64,
    /// Out of the skin.
    pub normal: V3,
    pub push: f64,
    /// The push away from an edge the node is beside.
    pub beside: V3,
    pub energy: f64,
}

/// Of a node with the way `off` to the nearest place of the skin, where the
/// faces look along `sides`. `None`: it is outside.
pub(crate) fn under(off: V3, sides: &Sides, deepest: f64) -> Option<Under> {
    // Above one of the faces that meet there it is outside.
    let above = |n: &V3| dot(off, *n) < -1e-9 * length(off);
    if sides.all().iter().any(above) {
        return None;
    }
    // The way out is made of the directions of the faces; what is left of it
    // leads along them, back from beside the edge.
    let mut left = off;
    let mut parts = [0.0; MOST];
    for _ in 0..ROUNDS {
        let mut moved = 0.0f64;
        for (n, part) in sides.all().iter().zip(&mut parts) {
            let more = (*part + dot(left, *n)).max(0.0) - *part;
            *part += more;
            add_to(&mut left, *n, -more);
            moved = kangal_field::larger(moved, more.abs());
        }
        if sides.count < 2 || moved <= 1e-9 * deepest {
            break;
        }
    }
    let mut out = off;
    add_to(&mut out, left, -1.0);
    let (depth, beside) = (length(out), dot(left, left));
    if depth <= 0.0 {
        return None;
    }
    // Energy: ½ depth² (1 - q)², q = beside² / (fades² + (2 depth)²).
    let reach = (FADES * deepest).powi(2) + 4.0 * depth * depth;
    let q = beside / reach;
    if q >= 1.0 {
        return None;
    }
    let on = 1.0 - q;
    Some(Under {
        depth,
        normal: scale(out, 1.0 / depth),
        push: depth * on * (on + 8.0 * q * depth * depth / reach),
        beside: scale(left, -2.0 * depth * depth * on / reach),
        energy: 0.5 * depth * depth * on * on,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sides(normals: &[V3]) -> Sides {
        let mut out = Sides::default();
        normals.iter().for_each(|n| out.add(*n));
        out
    }

    /// The push is the slope of the energy, straight below, beside an edge,
    /// and in a groove of two faces.
    #[test]
    fn the_push_is_the_slope_of_the_energy() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let flat = sides(&[[0.0, 0.0, 1.0]]);
        let groove = sides(&[[half, 0.0, half], [-half, 0.0, half]]);
        for (sides, off) in [
            (flat, [0.0, 0.0, 0.02]),
            (flat, [0.03, 0.01, 0.02]),
            (flat, [0.01, -0.03, 0.001]),
            (groove, [0.01, 0.0, 0.02]),
            (groove, [0.01, 0.02, 0.02]),
        ] {
            let own = under(off, &sides, 1.0).unwrap();
            let mut force = scale(own.normal, own.push);
            add_to(&mut force, own.beside, 1.0);
            for k in 0..3 {
                // The way out gets shorter as the node goes along it.
                let at = |by: f64| {
                    let mut off = off;
                    off[k] -= by;
                    under(off, &sides, 1.0).unwrap().energy
                };
                let slope = (at(1e-7) - at(-1e-7)) / 2e-7;
                assert!((force[k] + slope).abs() < 1e-7, "{off:?} {k}: {force:?}");
            }
        }
    }

    /// From below a face to beyond its edge the energy goes to nothing, and
    /// does not jump on the way.
    #[test]
    fn it_is_let_go_little_by_little() {
        let flat = sides(&[[0.0, 0.0, 1.0]]);
        let of = |x: f64| under([x, 0.0, 0.01], &flat, 1.0).map_or(0.0, |u| u.energy);
        assert_eq!(of(0.0), 0.5e-4);
        for i in 0..200 {
            let x = f64::from(i) * 5e-4;
            assert!(of(x + 5e-4) <= of(x) && of(x) - of(x + 5e-4) < 2e-6);
        }
        assert_eq!(of(0.06), 0.0);
        // Around an outer edge it is outside when it is above one of the faces.
        let edge = sides(&[[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]]);
        assert!(under([-0.001, 0.0, 0.01], &edge, 1.0).is_none());
        assert!(under([0.001, 0.0, 0.01], &edge, 1.0).is_some());
    }
}
