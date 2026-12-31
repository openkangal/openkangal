// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joints on curves in a machine (docs/design/kinematics.md "Joints on
//! curves"): a point of one part on edges of another, and edges of two parts
//! that touch in a plane and roll on each other.

use super::drive::{Counted, Stop};
use super::edge_track::{to_body, EdgeTrack, Lie};
use super::machine::Machine;
use super::{Joint, JointId, JointKind};
use crate::asm_constraint::{transform_of, Element, ElementRef};
use crate::asm_datum::ElementName;
use crate::asm_flexible::{AsBuilt, Paths};
use crate::build::Shape;
use crate::command::SelItem;
use crate::naming::SubRef;
use crate::product::{component_of, part_of, ComponentId, Product};
use glam::DVec3;
use kangal_kernel::curve::Curve;
use kangal_solve::rigid::Relation;
use kangal_solve::track::{Curved, OnTrack, Touching, Track};
use std::sync::Arc;

/// Planes that lean to each other by more are not parallel, radians.
const LEANS: f64 = 1e-4;
const GONE: &str = "kin_curve_gone";

/// The edge `item` is, of any curve, as an element of a component.
pub fn edge_of_item(
    p: &Product,
    shapes: &[Shape],
    paths: &Paths,
    item: &SelItem,
) -> Option<ElementRef> {
    let SelItem::Sub { feature, name } = item else {
        return None;
    };
    crate::product::component_at(p, *feature)?;
    let shape = shapes.iter().find(|s| s.feature == *feature)?;
    let SubRef::Edge(_) = shape.resolve(name).ok()? else {
        return None;
    };
    Some(ElementRef {
        component: component_of(*feature),
        path: paths.path(part_of(*feature)).to_vec(),
        name: name.clone().into(),
    })
}

/// The point element `r` stands for, where the view has it: a vertex, or the
/// middle of a ball or of a round edge.
pub fn point_of(built: &AsBuilt, r: &ElementRef) -> Option<DVec3> {
    match built.element(r)? {
        Element::Point(p) => return Some(p),
        Element::Sphere { center, .. } => return Some(center),
        _ => {}
    }
    let (shape, edge) = edge_of(built, r)?;
    match &shape.solid.edges.get(edge)?.curve {
        Curve::Circle(c) => Some(c.center),
        _ => None,
    }
}

fn edge_of<'a>(built: &AsBuilt<'a>, r: &ElementRef) -> Option<(&'a Shape, usize)> {
    let shape = built.shape_of(r)?;
    let ElementName::Topology(name) = &r.name else {
        return None;
    };
    match shape.resolve(name).ok()? {
        SubRef::Edge(e) => Some((shape, e)),
        _ => None,
    }
}

/// The curve of edge `r` and all that go on from it, where the view has them.
pub fn curve_of(built: &AsBuilt, r: &ElementRef) -> Option<EdgeTrack> {
    let (shape, edge) = edge_of(built, r)?;
    EdgeTrack::new(&shape.solid, edge, Default::default())
}

/// What a joint on curves has made of a machine.
#[derive(Clone, Copy, Debug)]
pub(super) enum Laid {
    /// The place on a curve, by its number.
    Way(usize),
    /// Curves that touch, by their number.
    Touch(usize),
}

impl Machine {
    /// Adds joint `j` between bodies `ends`, before the parts are brought
    /// together.
    pub(super) fn lay(
        &mut self,
        p: &Product,
        built: &AsBuilt,
        j: &Joint,
        ends: [usize; 2],
    ) -> Result<(), &'static str> {
        let [a, b] = &j.on[..] else { return Err(GONE) };
        let bodies: [ComponentId; 2] = ends.map(|e| self.bodies[e]);
        let carry = |r: &ElementRef, i: usize| to_body(p, built.placed, p.seat(r), bodies[i]);
        let curve = |r: &ElementRef, i: usize| -> Option<EdgeTrack> {
            let (shape, edge) = edge_of(built, r)?;
            EdgeTrack::new(&shape.solid, edge, carry(r, i)?)
        };
        let poses = self.poses();
        let on = curve(b, 1).ok_or(GONE)?;
        let (relation, laid) = if j.kind == JointKind::PointCurve {
            let point = point_of(built, a).zip(carry(a, 0)).ok_or(GONE)?;
            let at = (ends[0], point.1.point(point.0).to_array());
            let on = OnTrack::new(at, ends[1], Arc::new(on), &poses);
            let curves = &mut self.rigid.curves.on;
            curves.push(on);
            let i = curves.len() - 1;
            (Curved::On(i), Laid::Way(i))
        } else {
            let first = curve(a, 0).ok_or(GONE)?;
            if !(first.measured() && on.measured()) {
                return Err("kin_curve_cut");
            }
            let in_second = |n: DVec3| {
                let n = poses[ends[0]].direction(n.to_array());
                let back = transform_of(&poses[ends[1]]).inverse();
                back.direction(DVec3::from_array(n))
            };
            let normal = match (first.lie(), on.lie()) {
                (Lie::Bent, _) | (_, Lie::Bent) => return Err("kin_curve_bent"),
                (_, Lie::Flat(n)) => n,
                (Lie::Flat(n), Lie::Straight) => in_second(n),
                (Lie::Straight, Lie::Straight) => return Err("kin_curve_alike"),
            };
            let tracks: [Arc<dyn Track>; 2] = [Arc::new(first), Arc::new(on)];
            let touching = Touching::new(ends, tracks, normal.to_array(), &poses);
            let curves = &mut self.rigid.curves.touching;
            curves.push(touching.ok_or("kin_curve_alike")?);
            let i = curves.len() - 1;
            (Curved::Touch(i), Laid::Touch(i))
        };
        self.rigid.relate(Relation::Curved(relation), u32::MAX);
        self.laid.push((j.id, laid));
        Ok(())
    }

    /// Once the parts are together: curves roll from where they touch now, and
    /// an open one has its ends.
    pub(super) fn roll(&mut self, j: &Joint) {
        let Some(laid) = self.laid_of(j.id) else {
            return;
        };
        let poses = self.poses();
        let mut stop = |at: Counted, upper: f64| {
            self.stops.push(Stop {
                joint: j.id,
                at,
                sign: 1.0,
                lower: 0.0,
                upper,
            });
        };
        match laid {
            Laid::Way(i) => {
                let track = &self.rigid.curves.on[i].track;
                if !track.closed() {
                    stop(Counted::Way(i), track.length());
                }
            }
            Laid::Touch(i) => {
                let t = &self.rigid.curves.touching[i];
                if !t.tracks.iter().all(|t| t.closed()) {
                    stop(Counted::Room(i), f64::MAX);
                }
                if !planes_agree(t, &poses) {
                    self.broken.push((j.id, "kin_curve_plane"));
                }
                let rolled = t.rolled(&poses);
                if j.kind == (JointKind::Rolling { slips: false }) && rolled.is_finite() {
                    let roll = Relation::Curved(Curved::Roll(i, rolled));
                    self.rigid.relate(roll, u32::MAX);
                }
            }
        }
    }

    pub(super) fn laid_of(&self, joint: JointId) -> Option<Laid> {
        self.laid.iter().find(|(j, _)| *j == joint).map(|(_, l)| *l)
    }

    /// The place on its curve of the point of joint `joint`.
    pub(super) fn way_of(&self, joint: JointId) -> Option<&OnTrack> {
        match self.laid_of(joint)? {
            Laid::Way(i) => self.rigid.curves.on.get(i),
            Laid::Touch(_) => None,
        }
    }
}

/// Whether the plane of the first curve lies along that of the second, whose
/// normal the pair has.
fn planes_agree(t: &Touching, poses: &[kangal_solve::rigid::Pose]) -> bool {
    let v = DVec3::from_array;
    let z = v(poses[t.bodies[1]].direction(t.normal));
    (0..16).all(|k| {
        let s = t.tracks[0].length() * f64::from(k) / 16.0;
        let along = v(poses[t.bodies[0]].direction(t.tracks[0].at(s).tangent));
        along.dot(z).abs() < LEANS
    })
}
