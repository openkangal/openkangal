// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mechanism as plain geometry, for whoever computes with it without the
//! constraints, such as the forces of its motion (docs/design/motion.md):
//! which components move as one, where each joint is and what a gear, a rack
//! or a cable ties. All in the frame of the product, as the parts are now.

use super::axis::Seat;
use super::machine::Machine;
use super::{JointId, JointKind, Mechanism, Motion};
use crate::product::ComponentId;
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// A joint and where it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointPlace {
    pub joint: JointId,
    /// The groups of its first and its second part.
    pub groups: [usize; 2],
    pub at: DVec3,
    /// The way its values count.
    pub axis: DVec3,
    /// Across the axis; of a universal joint the axis of the second part.
    pub across: DVec3,
    /// The angle and the length it has now, 0 for one it does not have.
    pub values: [f64; 2],
}

/// `first + ratio * second` stays the same, in the values of the joints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Couple {
    /// The gear, rack or cable.
    pub joint: JointId,
    pub first: (JointId, Motion),
    pub second: (JointId, Motion),
    pub ratio: f64,
}

/// A mechanism as it stands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    /// Components that move as one. The first group stands still.
    pub groups: Vec<Vec<ComponentId>>,
    pub joints: Vec<JointPlace>,
    pub couples: Vec<Couple>,
    /// Joints whose constraints do not tell where they are.
    pub unplaced: Vec<JointId>,
}

impl Geometry {
    /// The group component `c` moves with.
    pub fn group_of(&self, c: ComponentId) -> Option<usize> {
        self.groups.iter().position(|g| g.contains(&c))
    }
}

/// For each of `count` bodies the lowest number of those `ties` hold to it.
fn joined(count: usize, ties: &[[usize; 2]]) -> Vec<usize> {
    let mut of: Vec<usize> = (0..count).collect();
    for &[a, b] in ties {
        let (low, high) = (of[a].min(of[b]), of[a].max(of[b]));
        for g in of.iter_mut().filter(|g| **g == high) {
            *g = low;
        }
    }
    of
}

/// The two joints `kind` ties, in the order `Machine::couple` has them.
fn tied(kind: &JointKind) -> Option<[(JointId, Motion); 2]> {
    use Motion::{Angle, Length};
    match *kind {
        JointKind::Gear { first, second, .. } | JointKind::Belt { first, second, .. } => {
            Some([(first, Angle), (second, Angle)])
        }
        JointKind::Rack { turn, slide, .. } => Some([(slide, Length), (turn, Angle)]),
        JointKind::Cable { first, second, .. } => Some([(second, Length), (first, Length)]),
        _ => None,
    }
}

impl Machine {
    /// Mechanism `m`, which this machine was made of, as it stands. `None`:
    /// nothing is there.
    pub fn geometry(&self, m: &Mechanism) -> Option<Geometry> {
        let ground = self.ground?;
        let of = joined(self.bodies.len(), &self.welds);
        let moves = |i: usize| i == ground || !self.rigid.bodies[i].fixed;
        let mut leads: Vec<usize> = vec![of[ground]];
        for (i, lead) in of.iter().enumerate() {
            if moves(i) && !leads.contains(lead) {
                leads.push(*lead);
            }
        }
        let group = |body: usize| leads.iter().position(|l| *l == of[body]);
        let groups = leads.iter().map(|lead| {
            let own = (0..of.len()).filter(|i| of[*i] == *lead);
            own.map(|i| self.bodies[i]).collect()
        });

        let poses = self.poses();
        let sign = |id| match m.joint(id) {
            Some(j) if j.reversed => -1.0,
            _ => 1.0,
        };
        let point = |(b, p): (usize, _)| DVec3::from_array(poses[b].point(p));
        let direction = |(b, d): (usize, _)| DVec3::from_array(poses[b].direction(d));
        let place = |id: JointId, ends: [usize; 2], seat: &Seat| {
            let groups = [group(ends[0])?, group(ends[1])?];
            let value = |c: &kangal_solve::joint::Coordinate| sign(id) * c.value(&poses);
            Some(JointPlace {
                joint: id,
                groups,
                at: point(seat.point),
                axis: sign(id) * direction(seat.axis),
                across: direction(seat.across),
                values: self
                    .axis(id)
                    .map_or([0.0; 2], |a| [value(&a.turn), value(&a.slide)]),
            })
        };
        let (mut joints, mut unplaced) = (Vec::new(), Vec::new());
        for (id, ends, seat) in &self.seats {
            match seat.as_ref().and_then(|s| place(*id, *ends, s)) {
                // One inside a group holds nothing that moves.
                Some(j) if j.groups[0] == j.groups[1] => {}
                Some(j) => joints.push(j),
                None => unplaced.push(*id),
            }
        }
        // A joint without a length has none that counts.
        for j in &mut joints {
            let motions = m.joint(j.joint).map_or(&[][..], |k| k.kind.motions());
            for (v, motion) in j.values.iter_mut().zip([Motion::Angle, Motion::Length]) {
                if !motions.contains(&motion) {
                    *v = 0.0;
                }
            }
        }

        let couple = |(id, kind): (JointId, JointKind)| {
            let [first, second] = tied(&kind)?;
            let (_, (_, ratio)) = self.couple(m, &kind).ok()?;
            Some(Couple {
                joint: id,
                first,
                second,
                // The machine counts along the axes, a reversed joint
                // against its own.
                ratio: ratio * sign(first.0) * sign(second.0),
            })
        };
        // A belt ties each of its wheels to the first.
        let kinds = |j: &super::Joint| {
            let more = j.wheels.iter().filter_map(|w| j.with_first(w));
            let all = std::iter::once(j.kind).chain(more);
            all.map(|k| (j.id, k)).collect::<Vec<_>>()
        };
        let couples = m.joints.iter().flat_map(kinds).filter_map(couple);
        Some(Geometry {
            groups: groups.collect(),
            couples: couples.collect(),
            joints,
            unplaced,
        })
    }

    /// How far a point of the space at distance `reach` from the origin of a
    /// component would go to where the joints hold: 0 when the product is
    /// up to date.
    pub fn off(&self, p: &crate::product::Product, reach: f64) -> f64 {
        let moved = |(c, now): (ComponentId, kangal_kernel::transform::Transform)| {
            let was = p.world(c)?;
            let turned = (now.rot.x_axis - was.rot.x_axis).length()
                + (now.rot.y_axis - was.rot.y_axis).length();
            Some((now.translation - was.translation).length() + reach * turned)
        };
        let all = self.placements().into_iter().filter_map(moved);
        all.fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_held_together_are_one_group_whatever_the_order() {
        assert_eq!(joined(5, &[[3, 4], [1, 3]]), [0, 1, 2, 1, 1]);
        assert_eq!(joined(3, &[]), [0, 1, 2]);
    }

    /// A cable is told the second joint first, a rack the slide.
    #[test]
    fn what_is_tied_stands_in_the_order_of_the_machine() {
        let cable = JointKind::Cable {
            first: 4,
            second: 7,
            ratio: 2.0,
            phase: 0.0,
        };
        assert_eq!(
            tied(&cable),
            Some([(7, Motion::Length), (4, Motion::Length)])
        );
        assert_eq!(tied(&JointKind::Revolute), None);
    }
}
