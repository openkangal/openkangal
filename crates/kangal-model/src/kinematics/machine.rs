// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mechanism that can be moved (docs/design/kinematics.md "Moving it"):
//! the components as rigid bodies held by the constraints of the joints, the
//! gears, racks, cables and threads between their angles and lengths, the
//! curves some stand on, their stops and the commands, over `kangal_solve::rigid`. It works on placements
//! of its own: the product changes only when the caller writes them.

use super::axis::{axis_of, Axis, Seat};
use super::drive::{Counted, Stop};
use super::follow::Follower;
use super::on_curve::Laid;
use super::{JointId, JointKind, Mechanism, Motion};
use crate::asm_constraint::{model_of, options, transform_of, ConstraintKind, State};
use crate::asm_flexible::AsBuilt;
use crate::product::{ComponentId, Product};
use kangal_kernel::transform::Transform;
use kangal_solve::joint::{Coordinate, Linked, Trail};
use kangal_solve::rigid::{Pose, Relation, Rigid};
use kangal_solve::track::Curved;
use std::f64::consts::TAU;

/// A command as it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Command {
    pub joint: JointId,
    pub motion: Motion,
    pub value: f64,
    pub lower: f64,
    pub upper: f64,
    /// -1 for a reversed joint: its values count against the axis.
    pub(super) sign: f64,
    /// Its relation in the solver.
    pub(super) relation: usize,
}

/// A mechanism as rigid bodies.
#[derive(Clone, Debug)]
pub struct Machine {
    pub(super) rigid: Rigid,
    pub(super) bodies: Vec<ComponentId>,
    /// The body that stands still for the others.
    pub(super) ground: Option<usize>,
    /// The joints that work, with their bodies and where they are.
    pub(super) seats: Vec<(JointId, [usize; 2], Option<Seat>)>,
    /// Bodies a Fix Together holds to each other.
    pub(super) welds: Vec<[usize; 2]>,
    axes: Vec<(JointId, Axis)>,
    /// The joint that each of the first relations of `rigid` belongs to.
    pub(crate) joint_of: Vec<Option<JointId>>,
    pub commands: Vec<Command>,
    pub(super) stops: Vec<Stop>,
    /// What the joints on curves stand on.
    pub(super) laid: Vec<(JointId, Laid)>,
    /// The commands that go by a table over another one.
    pub(super) followers: Vec<Follower>,
    /// The joints that do not work, with the i18n key of why.
    pub broken: Vec<(JointId, &'static str)>,
    /// The joints hold: the parts could be brought to where they all do.
    pub assembled: bool,
    /// The degrees of freedom without the commands.
    pub free: usize,
    /// Those left with every command held.
    pub left: usize,
    /// The poses one step ago, which carry it past a position where it
    /// could go two ways.
    pub(super) last: Option<Trail>,
}

impl Machine {
    /// Mechanism `m` of `p` from where the components are now, which the
    /// view `built` shows the elements of.
    pub fn new(p: &Product, built: &AsBuilt, m: &Mechanism) -> Machine {
        let own = |id| m.joints.iter().any(|j| j.constraints.contains(&id));
        let model = model_of(p, built, m.owner, &|k| {
            own(k.id) || (k.active && k.kind == ConstraintKind::FixTogether)
        });
        let bodies = model.bodies;
        let index = |c: ComponentId| bodies.iter().position(|&b| b == c);
        let all = model.rigid.relations;
        let mut rigid = Rigid {
            bodies: model.rigid.bodies,
            relations: Vec::new(),
            ..Rigid::default()
        };

        // The joints whose constraints are there and suit them.
        let mut broken = Vec::new();
        let mut axes: Vec<(JointId, Axis)> = Vec::new();
        let mut seats = Vec::new();
        let mut on_curves = Vec::new();
        for j in &m.joints {
            let ends = match j.parts[..] {
                [a, b] => index(a).zip(index(b)),
                _ => continue,
            };
            if j.parts.iter().any(|c| !p.state_of(*c).on) {
                broken.push((j.id, "kin_part_off"));
                continue;
            }
            // A copy of a row goes with its original.
            if j.parts.iter().any(|c| p.leader(*c) != *c) {
                broken.push((j.id, "kin_part_row"));
                continue;
            }
            let Some(ends) = ends else {
                broken.push((j.id, "kin_part_gone"));
                continue;
            };
            if j.kind.on_curve() {
                on_curves.push((j, [ends.0, ends.1]));
                continue;
            }
            let state = |id: &u64| match model.states.iter().find(|(k, _)| k == id) {
                Some((_, State::Inactive)) => Some("kin_constraint_off"),
                Some((_, State::Broken(why))) => Some(*why),
                _ if !model.tagged.contains(id) => Some("kin_constraint_gone"),
                _ => None,
            };
            if let Some(why) = j.constraints.iter().find_map(state) {
                broken.push((j.id, why));
                continue;
            }
            if j.kind == JointKind::Rigid {
                let seat = Seat {
                    point: (ends.1, [0.0; 3]),
                    axis: (ends.0, [0.0, 0.0, 1.0]),
                    across: (ends.0, [1.0, 0.0, 0.0]),
                };
                seats.push((j.id, [ends.0, ends.1], Some(seat)));
                continue;
            }
            let relations: Vec<Relation> = all
                .iter()
                .filter(|(_, tag)| j.constraints.contains(&model.tagged[*tag as usize]))
                .map(|(r, _)| *r)
                .collect();
            match axis_of(j, ends, &relations) {
                Ok((axis, seat)) => {
                    axes.extend(axis.map(|a| (j.id, a)));
                    seats.push((j.id, [ends.0, ends.1], seat));
                }
                Err(why) => broken.push((j.id, why)),
            }
        }

        let welds = (all.iter())
            .filter(|(_, tag)| !own(model.tagged[*tag as usize]))
            .filter_map(|(r, _)| r.bodies())
            .collect();

        // The parts of the joints and what is welded to them move; no
        // other component does, and its relations say nothing here.
        let mut moving = vec![false; bodies.len()];
        for i in m.parts().into_iter().filter_map(index) {
            moving[i] = true;
        }
        loop {
            let mut grew = false;
            for (r, _) in &all {
                let Some([a, b]) = r.bodies() else { continue };
                if moving[a] != moving[b] {
                    (moving[a], moving[b]) = (true, true);
                    grew = true;
                }
            }
            if !grew {
                break;
            }
        }
        rigid
            .relations
            .extend((all.into_iter()).filter(|(r, _)| r.bodies().is_some_and(|b| moving[b[0]])));
        let joint = |tag: u32| {
            let id = model.tagged.get(tag as usize)?;
            let mut joints = m.joints.iter();
            joints.find(|j| j.constraints.contains(id)).map(|j| j.id)
        };
        let joint_of = rigid.relations.iter().map(|(_, tag)| joint(*tag)).collect();
        // Without a fixed part the first one stands in for it: the count
        // of the freedom is then the mechanism's own.
        let ground = m
            .fixed
            .and_then(index)
            .or_else(|| moving.iter().position(|&k| k));
        for (i, b) in rigid.bodies.iter_mut().enumerate() {
            b.fixed = !moving[i] || Some(i) == ground;
        }

        let mut machine = Machine {
            rigid,
            bodies,
            ground,
            seats,
            welds,
            axes,
            joint_of,
            commands: Vec::new(),
            stops: Vec::new(),
            laid: Vec::new(),
            followers: Vec::new(),
            broken,
            assembled: false,
            free: 0,
            left: 0,
            last: None,
        };
        for j in &m.joints {
            if let JointKind::Screw { pitch } = j.kind {
                let axis = machine.axis(j.id);
                if let Some(Axis { turn, slide }) = axis {
                    machine.link(slide, (turn, -pitch / TAU), 0.0);
                }
            }
            if let JointKind::Even { shafts } = j.kind {
                let seat = machine.seats.iter().find(|s| s.0 == j.id);
                if let Some([a, b]) = seat.map(|s| s.1) {
                    match super::even::relation(j, shafts, (a, b)) {
                        Some(r) => machine.rigid.relate(r, u32::MAX),
                        None => machine.broken.push((j.id, "kin_joint_freedom")),
                    }
                }
            }
            let Some(phase) = j.kind.phase() else {
                continue;
            };
            match machine.couple(m, &j.kind) {
                Ok((first, second)) => machine.link(first, second, phase),
                Err(why) => machine.broken.push((j.id, why)),
            }
            for w in &j.wheels {
                let pair = j.with_first(w).ok_or("kin_gear_joints");
                match pair.and_then(|kind| machine.couple(m, &kind)) {
                    Ok((first, second)) => machine.link(first, second, w.phase),
                    Err(why) => machine.broken.push((j.id, why)),
                }
            }
        }
        for (j, ends) in &on_curves {
            if let Err(why) = machine.lay(p, built, j, *ends) {
                machine.broken.push((j.id, why));
            }
        }
        machine.assembled = machine.rigid.solve(&options()).converged;
        machine.remember();
        for (j, _) in &on_curves {
            machine.roll(j);
        }
        machine.free = machine.rigid.freedom(&options());
        for j in &m.joints {
            let sign = if j.reversed { -1.0 } else { 1.0 };
            let along: Box<dyn Fn(Motion) -> Counted> =
                match (machine.axis(j.id), machine.laid_of(j.id)) {
                    (Some(axis), _) => Box::new(move |motion| {
                        Counted::Joint(match motion {
                            Motion::Angle => axis.turn,
                            Motion::Length => axis.slide,
                        })
                    }),
                    (None, Some(Laid::Way(i))) => Box::new(move |_| Counted::Way(i)),
                    _ => continue,
                };
            let stops = j.stops.iter().map(|s| Stop {
                joint: j.id,
                at: along(s.motion),
                sign,
                lower: s.lower,
                upper: s.upper,
            });
            machine.stops.extend(stops);
            let Some(d) = j.command else { continue };
            let at = along(d.motion);
            let now = machine.value_of(&at);
            let held = match at {
                Counted::Joint(c) => Relation::Linked(Linked::held(c, now)),
                Counted::Way(i) => Relation::Curved(Curved::At(i, now)),
                Counted::Room(_) => continue,
            };
            machine.commands.push(Command {
                joint: j.id,
                motion: d.motion,
                value: sign * now,
                lower: d.lower,
                upper: d.upper,
                sign,
                relation: machine.rigid.relations.len(),
            });
            machine.rigid.relate(held, u32::MAX);
        }
        machine.find_followers(m);
        machine.left = machine.rigid.freedom(&options());
        machine
    }

    /// The bodies as the joints and what links them hold them, without the
    /// commands.
    pub(crate) fn held(&self) -> Rigid {
        let mut rigid = self.rigid.clone();
        let driven = |k: usize| self.commands.iter().any(|c| c.relation == k);
        let mut k = 0;
        rigid.relations.retain(|_| {
            k += 1;
            !driven(k - 1)
        });
        rigid
    }

    pub(super) fn poses(&self) -> Vec<Pose> {
        self.rigid.bodies.iter().map(|b| b.pose).collect()
    }

    pub(super) fn axis(&self, joint: JointId) -> Option<Axis> {
        self.axes.iter().find(|(j, _)| *j == joint).map(|(_, a)| *a)
    }

    /// The line joint `joint` turns about: a point and a direction.
    pub fn turns_about(&self, joint: JointId) -> Option<(glam::DVec3, glam::DVec3)> {
        let c = self.axis(joint)?.turn;
        let pose = &self.rigid.bodies[c.a.0].pose;
        let v = glam::DVec3::from_array;
        Some((
            v(pose.point(c.a.1)),
            v(pose.direction(c.axis)).try_normalize()?,
        ))
    }

    /// Keeps `first + ratio * second` at `value`.
    fn link(&mut self, first: Coordinate, second: (Coordinate, f64), value: f64) {
        let linked = Linked {
            first,
            second: Some(second),
            value,
        };
        self.rigid.relate(Relation::Linked(linked), u32::MAX);
    }

    /// The two coordinates `kind` (a gear, a rack or a cable) links and how
    /// many times the second counts.
    pub(super) fn couple(
        &self,
        m: &Mechanism,
        kind: &JointKind,
    ) -> Result<(Coordinate, (Coordinate, f64)), &'static str> {
        let axis = |id| self.axis(id).ok_or("kin_couple_joints");
        match *kind {
            JointKind::Rack {
                turn,
                slide,
                travel,
                ..
            } => {
                let (turn, slide) = (axis(turn)?.turn, axis(slide)?.slide);
                Ok((slide, (turn, -travel / TAU)))
            }
            JointKind::Cable {
                first,
                second,
                ratio,
                ..
            } => {
                let (a, b) = (axis(first)?.slide, axis(second)?.slide);
                // Two slides in line count the same way.
                let poses = self.poses();
                let dir = |c: &Coordinate| glam::DVec3::from_array(poses[c.a.0].direction(c.axis));
                let against = dir(&a).dot(dir(&b)) < -0.999;
                Ok((b, (a, if against { ratio } else { -ratio })))
            }
            _ => self.gear(m, kind),
        }
    }

    /// The two angles of gear or belt `kind` and how many times the second counts:
    /// `first + ratio * second` stays the same. Seen from the common part
    /// the wheels turn opposite ways, or the same way when one is inside
    /// the other or an open belt runs over both; which way each joint
    /// counts comes from its axis and from which of its parts is the common
    /// one.
    fn gear(
        &self,
        m: &Mechanism,
        kind: &JointKind,
    ) -> Result<(Coordinate, (Coordinate, f64)), &'static str> {
        let (first, second, sizes, together) = match *kind {
            JointKind::Gear {
                first,
                second,
                sizes,
                internal,
                ..
            } => (first, second, sizes, internal),
            JointKind::Belt {
                first,
                second,
                radii,
                crossed,
                ..
            } => (first, second, radii, !crossed),
            _ => return Err("kin_gear_joints"),
        };
        let axis = |id| self.axis(id).ok_or("kin_gear_joints");
        let (a, b) = (axis(first)?, axis(second)?);
        let common = m.common(first, second).ok_or("err_kin_gear_common")?;
        let from_common = |id| {
            let first = m.joint(id).and_then(|j| j.parts.first());
            if first == Some(&common) {
                1.0
            } else {
                -1.0
            }
        };
        let poses = self.poses();
        let dir = |c: &Coordinate| glam::DVec3::from_array(poses[c.a.0].direction(c.axis));
        let same_way = if dir(&a.turn).dot(dir(&b.turn)) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let mesh = if together { -1.0 } else { 1.0 };
        let ratio =
            mesh * sizes[1] / sizes[0] * from_common(first) * from_common(second) * same_way;
        Ok((a.turn, (b.turn, ratio)))
    }

    /// The phase of a gear, a rack or a cable of `kind` made now.
    pub fn phase(&self, m: &Mechanism, kind: &JointKind) -> Result<f64, &'static str> {
        let (first, (second, ratio)) = self.couple(m, kind)?;
        let poses = self.poses();
        Ok(first.value(&poses) + ratio * second.value(&poses))
    }

    /// Counts the turns from where the joints are now.
    pub(super) fn remember(&mut self) {
        self.rigid.remember();
        let poses = self.poses();
        for (_, a) in &mut self.axes {
            a.turn.near = a.turn.value(&poses);
        }
        for s in &mut self.stops {
            if let Counted::Joint(c) = &mut s.at {
                c.near = c.value(&poses);
            }
        }
    }

    /// Where component `c` is now.
    pub fn placement(&self, c: ComponentId) -> Option<Transform> {
        let i = self.bodies.iter().position(|&b| b == c)?;
        Some(transform_of(&self.rigid.bodies[i].pose))
    }

    /// Where the components it moves are, in the frame of the product at
    /// the top.
    pub fn placements(&self) -> Vec<(ComponentId, Transform)> {
        self.bodies
            .iter()
            .zip(&self.rigid.bodies)
            .filter(|(_, b)| !b.fixed)
            .map(|(c, b)| (*c, transform_of(&b.pose)))
            .collect()
    }

    /// The angle of each joint that has one, all turns counted, along its
    /// axis (`Joint::turned`).
    pub fn turned(&self) -> Vec<(JointId, f64)> {
        let poses = self.poses();
        self.axes
            .iter()
            .map(|(j, a)| (*j, a.turn.value(&poses)))
            .collect()
    }
}
