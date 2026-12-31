// SPDX-License-Identifier: AGPL-3.0-or-later
//! The round joints of a product that have room: a coincidence of two cylinders of
//! different radius that lie in each other (docs/design/tolerance-chain.md, "Play").

use super::{faces, Asked, Changed, What};
use crate::asm_constraint::{v3, ConstraintId, ConstraintKind, Element, ElementRef};
use crate::asm_sides::Side;
use crate::product::ComponentId;
use kangal_solve::rigid_room::Room;

/// A joint with room.
#[derive(Clone, Debug)]
pub(super) struct Joint {
    pub constraint: ConstraintId,
    pub room: Room,
    /// The hole's diameter less the pin's.
    pub play: f64,
    /// How much that grows with each size.
    pub grows: Vec<f64>,
}

/// Two radii further apart than this share of the larger make no joint: one part is
/// centred on the other by something else.
const NEAR: f64 = 0.1;

/// The joints among the constraints that made relations, `tagged` in the order of
/// their tags.
pub(super) fn joints(
    asked: &Asked,
    bodies: &[ComponentId],
    tagged: &[ConstraintId],
    changed: &[Changed],
) -> Vec<Joint> {
    let one = |(tag, id): (usize, &ConstraintId)| {
        let k = asked.product.constraint(*id)?;
        let [a, b] = &k.elements[..] else {
            return None;
        };
        if !matches!(k.kind, ConstraintKind::Coincidence { .. }) {
            return None;
        }
        let radius = |r: &ElementRef| radius(&asked.built.element(r)?);
        let (ra, rb) = (radius(a)?, radius(b)?);
        let ((hole, big), (pin, small)) = if ra >= rb {
            ((a, ra), (b, rb))
        } else {
            ((b, rb), (a, ra))
        };
        if big - small > NEAR * big {
            return None;
        }
        let side = |e| Side::of(asked.product, &asked.built, asked.owner, bodies, e);
        let (hole_side, pin_side) = (side(hole)?, side(pin)?);
        // Where the two lie in each other along the axis.
        let Element::Cylinder { origin, dir, .. } = asked.built.element(hole)? else {
            return None;
        };
        let axis = dir.try_normalize()?;
        let reach = |r| faces::reach(&faces::points(&asked.built, r), axis);
        let ((h0, h1), (p0, p1)) = (reach(hole)?, reach(pin)?);
        let (low, high) = (h0.max(p0), h1.min(p1));
        if high - low < 1e-6 {
            return None;
        }
        let middle = origin + axis * ((low + high) / 2.0 - origin.dot(axis));
        let grows = |c: &Changed| {
            let What::Elements(two) = &c.what else {
                return 0.0;
            };
            let grown = |r: &ElementRef, now: f64| {
                let at = |list: &[(ElementRef, Element)]| {
                    let own = list.iter().find(|(own, _)| own == r);
                    own.and_then(|(_, e)| self::radius(e)).unwrap_or(now)
                };
                at(&two[1]) - at(&two[0])
            };
            // Diameters, over twice the step.
            (grown(hole, big) - grown(pin, small)) / c.step
        };
        Some(Joint {
            constraint: *id,
            room: Room {
                tag: u32::try_from(tag).ok()?,
                hole: (
                    hole_side.body,
                    v3(hole_side.to_body.point(middle)),
                    v3(hole_side.to_body.direction(axis)),
                ),
                pin: pin_side.body,
                depth: high - low,
            },
            play: 2.0 * (big - small),
            grows: changed.iter().map(grows).collect(),
        })
    };
    tagged.iter().enumerate().filter_map(one).collect()
}

fn radius(e: &Element) -> Option<f64> {
    match *e {
        Element::Cylinder { radius, .. } => Some(radius),
        _ => None,
    }
}
