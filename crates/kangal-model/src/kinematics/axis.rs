// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the constraints of a joint leave free (docs/design/kinematics.md
//! "The axis"): which kind of joint that is, and the angle and the length
//! it has.

use super::{Joint, JointKind};
use crate::asm_constraint::{options, pose_of, transform_of};
use kangal_solve::joint::{Along, Coordinate};
use kangal_solve::rigid::{Freedom, Pose, Relation, Rigid, V3};

/// The angle and the length of a joint, as the solver counts them.
#[derive(Clone, Copy, Debug)]
pub(super) struct Axis {
    pub turn: Coordinate,
    pub slide: Coordinate,
}

/// Where a joint of any kind is: a point and a direction of its first part
/// and a direction across, each with the number of the body that carries it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Seat {
    pub point: (usize, V3),
    pub axis: (usize, V3),
    pub across: (usize, V3),
}

/// The point where the lines of two turns meet.
fn meeting(free: &[Freedom]) -> Option<glam::DVec3> {
    let v = |a: &V3| glam::DVec3::from_array(*a);
    let mut lines = free.iter().filter_map(|f| match f {
        Freedom::Rotation { point, axis } => Some((v(point), v(axis))),
        Freedom::Translation(_) => None,
    });
    let ((p, d), (q, e)) = (lines.next()?, lines.next()?);
    let square = d.cross(e);
    let way = (q - p).cross(e).dot(square) / square.length_squared();
    way.is_finite().then(|| p + d * way)
}

/// Where `joint` is, its motions being `free` in the pair of its bodies with
/// the first where it is by itself. `None`: its constraints do not tell.
fn seat_of(
    kind: JointKind,
    (ia, ib): (usize, usize),
    free: &[Freedom],
    pair: &Rigid,
    relations: &[Relation],
) -> Option<Seat> {
    let in_first = |point: V3, axis: V3| Seat {
        point: (ia, point),
        axis: (ia, axis),
        across: (ia, across(glam::DVec3::from_array(axis)).to_array()),
    };
    if kind == JointKind::Universal {
        // One direction of each part, which stay square to each other.
        let square = relations.iter().find_map(|r| match *r {
            Relation::Cosine { a, b, cos } if cos.abs() < 1e-9 => Some((a, b)),
            _ => None,
        });
        let (a, b) = square?;
        let (axis, across) = if a.0 == ia { (a, b) } else { (b, a) };
        return (axis.0 == ia && across.0 == ib).then_some(Seat {
            point: (ia, meeting(free)?.to_array()),
            axis,
            across,
        });
    }
    if let Some(point) = (kind == JointKind::Spherical).then(|| meeting(free)) {
        return Some(in_first(point?.to_array(), [0.0, 0.0, 1.0]));
    }
    let turn = free.iter().find_map(|f| match f {
        Freedom::Rotation { point, axis } => Some(in_first(*point, *axis)),
        Freedom::Translation(_) => None,
    });
    let slide = free.iter().find_map(|f| match f {
        Freedom::Translation(t) => Some(in_first(pair.bodies[1].pose.t, *t)),
        Freedom::Rotation { .. } => None,
    });
    turn.or(slide)
}

/// Any direction across `d`.
fn across(d: glam::DVec3) -> glam::DVec3 {
    d.any_orthogonal_vector().normalize()
}

/// Whether the motions `free` are turns about axes through one point.
fn about_one_point(free: &[Freedom]) -> bool {
    let v = |a: &V3| glam::DVec3::from_array(*a);
    let line = |f: &Freedom| match f {
        Freedom::Rotation { point, axis } => Some((v(point), v(axis))),
        Freedom::Translation(_) => None,
    };
    let Some(lines) = free.iter().map(line).collect::<Option<Vec<_>>>() else {
        return false;
    };
    let near = |(p, d): &(glam::DVec3, glam::DVec3), (q, e): &(glam::DVec3, glam::DVec3)| {
        let across = d.cross(*e);
        across.length() > 1e-6 && (*q - *p).dot(across.normalize()).abs() < 1e-6
    };
    (1..lines.len()).all(|i| lines[..i].iter().all(|l| near(l, &lines[i])))
}

/// Whether they are a slide on a plane and a turn about its normal.
fn on_a_plane(free: &[Freedom]) -> bool {
    let v = |a: &V3| glam::DVec3::from_array(*a);
    matches!(free, [Freedom::Translation(a), Freedom::Translation(b), Freedom::Rotation { axis, .. }]
        if v(axis).dot(v(a)).abs() < 1e-6 && v(axis).dot(v(b)).abs() < 1e-6)
}

/// The kind of joint that leaves the motions `free`; the pitch of a thread
/// is not among what motions tell.
pub(super) fn kind_of(free: &[Freedom]) -> Option<JointKind> {
    let v = |a: &V3| glam::DVec3::from_array(*a);
    match free {
        [] => Some(JointKind::Rigid),
        [Freedom::Translation(_)] => Some(JointKind::Prismatic),
        [Freedom::Rotation { .. }] => Some(JointKind::Revolute),
        [Freedom::Translation(t), Freedom::Rotation { axis, .. }]
            if v(t).cross(v(axis)).length() < 1e-6 =>
        {
            Some(JointKind::Cylindrical)
        }
        [_, _] if about_one_point(free) => Some(JointKind::Universal),
        [_, _, _] if about_one_point(free) => Some(JointKind::Spherical),
        _ if on_a_plane(free) => Some(JointKind::Planar),
        _ => None,
    }
}

/// The axis of `joint` between bodies `ia` and `ib`, from the `relations`
/// its constraints make: what they leave free, seen from the first part
/// with the second where it was when the joint was made. So it does not
/// depend on where the mechanism stands now. `None`: a joint without an
/// angle or a length of its own, and one whose place is not told.
pub(super) fn axis_of(
    joint: &Joint,
    (ia, ib): (usize, usize),
    relations: &[Relation],
) -> Result<(Option<Axis>, Option<Seat>), &'static str> {
    let zero = joint.zero.transform().ok_or("kin_joint_freedom")?;
    let mut pair = Rigid::new();
    pair.body(Pose::IDENTITY, true);
    pair.body(pose_of(&zero), false);
    for r in relations {
        pair.relate(r.between(|b| usize::from(b == ib)), 0);
    }
    // A part edited since: the nearest place where the joint holds.
    if !pair.solve(&options()).converged {
        return Err("kin_joint_freedom");
    }
    let dir = |v: V3| glam::DVec3::from_array(v);
    let free = pair.freedoms(1, &options());
    // A thread stands on the constraints of a cylindrical joint.
    let held_as = match joint.kind {
        JointKind::Screw { .. } => JointKind::Cylindrical,
        // Its shafts only come together there; what makes it even is beside.
        JointKind::Even { .. } => JointKind::Spherical,
        kind => kind,
    };
    if kind_of(&free) != Some(held_as) {
        return Err("kin_joint_freedom");
    }
    let seat = seat_of(held_as, (ia, ib), &free, &pair, relations);
    let (point, axis) = match free[..] {
        [Freedom::Translation(t)] => (pair.bodies[1].pose.t, t),
        [Freedom::Rotation { point, axis }]
        | [Freedom::Translation(_), Freedom::Rotation { point, axis }] => (point, axis),
        _ => return Ok((None, seat)),
    };
    let back = transform_of(&pair.bodies[1].pose).inverse();
    let u = across(dir(axis));
    let turn = Coordinate {
        along: Along::Turn,
        a: (ia, point),
        axis,
        b: (ib, back.point(dir(point)).to_array()),
        zero: (u.to_array(), back.direction(u).to_array()),
        near: joint.turned,
    };
    let axis = Axis {
        turn,
        slide: Coordinate {
            along: Along::Slide,
            ..turn
        },
    };
    Ok((Some(axis), seat))
}
