// SPDX-License-Identifier: AGPL-3.0-or-later
//! What can be refused before any meshing, each time with the name of the
//! body or joint (docs/design/analysis-bodies.md).

use super::check_fastener;
use super::{edges, held, masses as masses_carried};
use super::{Body, BodyFace, Bolt, FaceJoint, Joint, JointKind, Load, StartGap, Structure};
use crate::compute::{check_hold, check_material, check_mesh, positive};
use crate::AnalysisError;

/// How the bodies hold on to each other is worked out in one dense matrix, six
/// numbers a body: 290 MB for this many.
const MOST_BODIES: usize = 1000;

/// An error in words.
pub(super) fn refuse(words: String) -> AnalysisError {
    AnalysisError::Condition(words)
}

/// `error` with the name of what it is about.
fn about(name: &str, error: AnalysisError) -> AnalysisError {
    refuse(match error {
        AnalysisError::BadInput(what) => format!("{name}: {what} cannot be used"),
        error => format!("{name}: {error}"),
    })
}

/// Checks bodies, joints and restraints.
pub(super) fn check(structure: &Structure) -> Result<(), AnalysisError> {
    if structure.bodies.is_empty() {
        return Err(AnalysisError::BadInput("there is no body"));
    }
    if structure.bodies.len() > MOST_BODIES {
        return Err(refuse(format!(
            "{} bodies are too many for one analysis (at most {MOST_BODIES}): leave out those \
             that do not count",
            structure.bodies.len()
        )));
    }
    for body in &structure.bodies {
        check_material(body.material).map_err(|e| about(&body.name, e))?;
        check_mesh(body.solid, &body.mesh).map_err(|e| about(&body.name, e))?;
    }
    for joint in &structure.joints {
        check_joint(structure, joint)?;
    }
    for r in &structure.restraints {
        check_hold(r.hold)?;
    }
    masses_carried::check(structure)?;
    held::check(structure)
}

pub(super) fn known(
    structure: &Structure,
    what: &str,
    faces: &[BodyFace],
) -> Result<(), AnalysisError> {
    if faces.is_empty() {
        return Err(refuse(format!("{what} has no face")));
    }
    let there = |f: &BodyFace| {
        let body = structure.bodies.get(f.body);
        body.is_some_and(|b| f.face < b.solid.faces.len())
    };
    if faces.iter().all(there) {
        Ok(())
    } else {
        Err(refuse(format!("{what} stands on a face that is not there")))
    }
}

fn check_joint(structure: &Structure, joint: &Joint) -> Result<(), AnalysisError> {
    let name = &joint.name;
    let bad = |what: &str| Err(refuse(format!("{name}: {what}")));
    match &joint.kind {
        JointKind::Faces {
            first,
            second,
            behaviour,
            start,
            reach,
        } => {
            known(structure, name, first)?;
            known(structure, name, second)?;
            if first.iter().any(|f| second.contains(f)) {
                return bad("the same face is on both sides");
            }
            if matches!(behaviour, FaceJoint::Friction(f) if !(*f >= 0.0 && f.is_finite())) {
                return bad("the friction must be zero or more");
            }
            if let FaceJoint::FrictionUpTo(f, most) = behaviour {
                if !(*f >= 0.0 && f.is_finite() && positive(*most)) {
                    return bad("the friction must be zero or more, and its limit above zero");
                }
            }
            if let FaceJoint::Glued(glue) = behaviour {
                check_fastener::glue(name, glue)?;
                if *start != StartGap::Closed {
                    return bad("glue fills the gap: the faces of its joint start closed");
                }
            }
            if matches!(start, StartGap::Set(g) if !g.is_finite()) {
                return bad("the gap cannot be used");
            }
            if reach.is_some_and(|r| !positive(r)) {
                return bad("the distance up to which faces are joined must be above zero");
            }
        }
        JointKind::Bolt(bolt) => check_bolt(structure, name, bolt)?,
        JointKind::Weld(weld) => check_fastener::weld(structure, name, weld)?,
        JointKind::Connector(c) => check_fastener::connector(structure, name, c)?,
        JointKind::Strut(strut) => check_fastener::strut(structure, name, strut)?,
        JointKind::Spring(spring) => {
            known(structure, name, &spring.ends[0])?;
            if !spring.ends[1].is_empty() {
                known(structure, name, &spring.ends[1])?;
            }
            for end in &spring.ends {
                if end.iter().any(|f| f.body != end[0].body) {
                    return bad("the faces of one end must belong to one body");
                }
            }
            let all = spring.stiffness.to_array().into_iter();
            let mut all = all.chain(spring.turning.to_array());
            if !all.all(|k| k >= 0.0 && k.is_finite()) {
                return bad("the stiffness must be zero or more");
            }
        }
    }
    Ok(())
}

fn check_bolt(structure: &Structure, name: &str, bolt: &Bolt) -> Result<(), AnalysisError> {
    let bad = |what: &str| Err(refuse(format!("{name}: {what}")));
    check_material(bolt.material).map_err(|e| about(name, e))?;
    for (end, what) in bolt.ends.iter().zip(["under the head", "under the nut"]) {
        if end.is_empty() {
            return bad(&format!("no face {what}"));
        }
        known(structure, name, end)?;
        if end.iter().any(|f| f.body != end[0].body) {
            return bad(&format!("the faces {what} must belong to one body"));
        }
    }
    if !positive(bolt.diameter) {
        return bad("the diameter must be above zero");
    }
    if !bolt.bearing.iter().all(|r| *r >= 0.0 && r.is_finite()) {
        return bad("the radius its head and nut press on must be zero or more");
    }
    if !positive(bolt.axis[0].distance(bolt.axis[1])) {
        return bad("the bolt has no length");
    }
    if bolt.preload.is_some_and(|p| !(p >= 0.0 && p.is_finite())) {
        return bad("the preload must be zero or more");
    }
    Ok(())
}

/// The density of a body, kg/m³, needed for `what`.
pub(super) fn density(body: &Body, what: &str) -> Result<f64, AnalysisError> {
    match body.density {
        Some(d) if positive(d) => Ok(d),
        Some(_) => Err(refuse(format!(
            "the density of {} is not usable",
            body.name
        ))),
        None => Err(refuse(format!(
            "{} has no density, needed for {what}",
            body.name
        ))),
    }
}

/// Checks what the loads need.
pub(super) fn check_loads(structure: &Structure, loads: &[Load]) -> Result<(), AnalysisError> {
    let unusable = Err(AnalysisError::BadInput("the value of a load"));
    for load in loads {
        match load {
            Load::Faces { action, faces } => {
                if action.on_body() || !action.is_usable() {
                    return unusable;
                }
                known(structure, "a load", faces)?;
            }
            Load::Gravity { pull } if !pull.is_finite() => return unusable,
            Load::Gravity { .. } => masses(structure, "its weight")?,
            Load::Spin {
                direction,
                point,
                speed,
                spin_up,
            } => {
                let turns = direction.try_normalize().is_some() && point.is_finite();
                if !(turns && speed.is_finite() && spin_up.is_finite()) {
                    return unusable;
                }
                masses(structure, "the load of its turning")?;
            }
            Load::Turning {
                bodies,
                point,
                direction,
                speed,
            } => {
                let turns = direction.try_normalize().is_some() && point.is_finite();
                let known = bodies.iter().all(|b| *b < structure.bodies.len());
                if !(turns && known && speed.is_finite()) {
                    return unusable;
                }
                for b in bodies {
                    density(&structure.bodies[*b], "the load of its turning")?;
                }
            }
            Load::Warmed { strain } => {
                let numbers = strain.iter().flatten().all(|e| e.is_finite());
                let twice = (structure.bodies.iter().zip(strain.iter()))
                    .find(|(b, own)| b.by_place.is_some() && own.iter().any(|e| *e != 0.0));
                if let Some((body, _)) = twice {
                    return Err(warm_by_itself(&body.name));
                }
                if strain.len() != structure.bodies.len() || !numbers {
                    return unusable;
                }
            }
            Load::Points { body, forces } => {
                let good = |f: &super::PointForce| f.at.is_finite() && f.force.is_finite();
                if *body >= structure.bodies.len() || !forces.iter().all(good) {
                    return unusable;
                }
            }
            Load::Pressed(pressed) => pressed.check()?,
            Load::Room(room) => room.check(structure)?,
            Load::Spread(spread) => spread.check(structure.bodies.len())?,
            Load::Edges(on) => edges::check(structure, on)?,
            Load::Carried { moves } => {
                let numbers = moves.iter().flatten().all(|m| m.1.is_finite());
                if moves.len() != structure.bodies.len() || !numbers {
                    return unusable;
                }
            }
            Load::Opened { body, pressure, .. } => {
                if *body >= structure.bodies.len() || !pressure.is_finite() {
                    return unusable;
                }
            }
            Load::Heat { rise, bodies } => {
                if !rise.is_finite() || bodies.iter().any(|b| *b >= structure.bodies.len()) {
                    return unusable;
                }
                for i in heated(structure, bodies) {
                    let body = &structure.bodies[i];
                    if body.by_place.is_some() {
                        return Err(warm_by_itself(&body.name));
                    }
                    if !body.expansion.is_some_and(f64::is_finite) {
                        return Err(refuse(format!(
                            "{} has no thermal expansion, needed for its warming",
                            body.name
                        )));
                    }
                }
            }
        }
    }
    Ok(())
}

/// The material by the place brings its own warmth.
fn warm_by_itself(name: &str) -> AnalysisError {
    refuse(format!(
        "{name}: its temperatures come with its material, so no load warms it as well"
    ))
}

fn masses(structure: &Structure, what: &str) -> Result<(), AnalysisError> {
    (structure.bodies.iter()).try_for_each(|b| density(b, what).map(|_| ()))
}

/// The bodies a heat load stands for.
pub(super) fn heated(structure: &Structure, listed: &[usize]) -> Vec<usize> {
    if listed.is_empty() {
        (0..structure.bodies.len()).collect()
    } else {
        listed.to_vec()
    }
}
