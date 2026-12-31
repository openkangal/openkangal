// SPDX-License-Identifier: AGPL-3.0-or-later
//! A turning body that a piece breaks off
//! (docs/design/impact-cases.md, "A piece that breaks off"): its mesh is
//! taken apart, the piece becomes the last of the bodies and what is left
//! turns on. Both keep the state the whole body started from.

use super::Standing;
use crate::analysis::{Hit, ItemId, StudyKind};
use glam::DVec3;
use kangal_analysis::structure::{Joint, JointKind, Motion, Structure};
use kangal_analysis::{AnalysisError, Meshed, Part};

pub(super) struct Apart {
    /// The number of the body it breaks off.
    pub body: usize,
    rest: Part,
    piece: Part,
    /// Which bodies turned until the start; the piece is the last one.
    turning: Vec<bool>,
}

fn refused<T>(why: String) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(why))
}

/// The impact `kind` is, when a piece breaks off in it.
pub(super) fn breaking(kind: StudyKind) -> Option<Hit> {
    match kind {
        StudyKind::Impact(hit) => hit.thrown.and_then(|t| t.piece).map(|_| hit),
        _ => None,
    }
}

/// The number of the body the piece breaks off: the named one, else the only
/// one that is no shield.
fn broken_body(hit: &Hit, bodies: &[ItemId]) -> Result<usize, AnalysisError> {
    if hit.shields.is_empty() {
        return refused("say which body should hold the piece".into());
    }
    if let Some(id) = hit.flies {
        let at = bodies.iter().position(|b| *b == id);
        let gone = "the body the piece breaks off takes no part any more: choose another one";
        return at.ok_or_else(|| AnalysisError::Condition(gone.into()));
    }
    let mut others = (0..bodies.len()).filter(|b| !hit.shields.contains(bodies[*b]));
    match (others.next(), others.next()) {
        (Some(one), None) => Ok(one),
        _ => refused("say which body the piece breaks off".into()),
    }
}

/// The two bodies `joint` keeps together; `None` when one of them can slide,
/// part or turn, or when it holds on to the ground.
fn kept_together(joint: &Joint) -> Option<[usize; 2]> {
    let lets_go = match &joint.kind {
        JointKind::Faces { behaviour, .. } => behaviour.opens(),
        JointKind::Connector(c) => c.motions[3..].contains(&Motion::Free),
        JointKind::Spring(s) => s.turning == DVec3::ZERO,
        JointKind::Strut(_) => true,
        JointKind::Bolt(_) | JointKind::Weld(_) => false,
    };
    if lets_go {
        return None;
    }
    let [a, b] = joint.kind.sides().map(|s| s.first().map(|f| f.body));
    Some([a?, b?])
}

/// Body `body` and all that joints keep together with it, but not beyond
/// one that `holds`.
fn turning_with(body: usize, count: usize, joints: &[Joint], holds: &[bool]) -> Vec<bool> {
    let mut out = vec![false; count];
    out[body] = true;
    let pairs: Vec<[usize; 2]> = joints.iter().filter_map(kept_together).collect();
    loop {
        let mut more = false;
        for [a, b] in &pairs {
            for (from, to) in [(*a, *b), (*b, *a)] {
                if out[from] && !out[to] && !holds[to] {
                    out[to] = true;
                    more = true;
                }
            }
        }
        if !more {
            return out;
        }
    }
}

/// Takes the body apart; `None` when nothing breaks off in this study.
pub(super) fn apart(
    kind: StudyKind,
    bodies: &[ItemId],
    structure: &Structure,
    on: &[&Meshed],
) -> Result<Option<Apart>, AnalysisError> {
    let Some(hit) = breaking(kind) else {
        return Ok(None);
    };
    let Some(piece) = hit.thrown.and_then(|t| t.piece) else {
        return Ok(None);
    };
    let body = broken_body(&hit, bodies)?;
    let [at, toward] = [piece.at, piece.direction()].map(DVec3::from_array);
    let beyond = on[body].beyond(at, toward, piece.of.map(DVec3::from_array));
    let left: Vec<bool> = beyond.iter().map(|b| !b).collect();
    let name = &structure.bodies[body].name;
    let Some(piece) = on[body].part(&beyond) else {
        return refused(format!(
            "nothing of {name} lies beyond the plane it breaks along: move the plane, turn it \
             round, or take smaller elements there"
        ));
    };
    let Some(rest) = on[body].part(&left) else {
        return refused(format!(
            "all of {name} lies beyond the plane it breaks along: move the plane, or let the \
             whole body fly"
        ));
    };
    let holds: Vec<bool> = bodies.iter().map(|b| hit.shields.contains(*b)).collect();
    let mut turning = turning_with(body, bodies.len(), &structure.joints, &holds);
    turning.push(true);
    Ok(Some(Apart {
        body,
        rest,
        piece,
        turning,
    }))
}

impl Apart {
    /// The meshes of all bodies then.
    pub(super) fn meshes<'m>(&'m self, on: &[&'m Meshed]) -> Vec<&'m Meshed> {
        let mut out = on.to_vec();
        out[self.body] = &self.rest.meshed;
        out.push(&self.piece.meshed);
        out
    }

    /// Puts the piece into `stands`, whose bodies had the meshes `on`, and
    /// lets go what would stop the turning.
    pub(super) fn put(&self, stands: &mut Standing, on: &[&Meshed]) {
        let structure = &mut stands.structure;
        let mut own = structure.bodies[self.body].clone();
        own.name = format!("{}, the piece", own.name);
        structure.bodies.push(own);
        if let Some(before) = &mut stands.before {
            before.displacement = self.moved(&before.displacement, on);
        }
        let turns = |b: usize| self.turning[b];
        let mut gone = Vec::new();
        for r in &mut structure.restraints {
            r.faces.retain(|f| !turns(f.body));
            r.narrow.retain(|n| !turns(n.0));
        }
        let held = structure.restraints.len();
        let left = structure
            .restraints
            .iter()
            .map(|r| !(r.faces.is_empty() && r.narrow.is_empty()));
        let left: Vec<bool> = left.collect();
        let mut each = left.iter();
        stands.moved.retain(|_| each.next() != Some(&false));
        (structure.restraints).retain(|r| !(r.faces.is_empty() && r.narrow.is_empty()));
        if structure.restraints.len() < held {
            gone.push("supports".to_owned());
        }
        let stops = |joint: &Joint| kept_together(joint).is_some_and(|[a, b]| turns(a) != turns(b));
        let kept: Vec<bool> = structure.joints.iter().map(|j| !stops(j)).collect();
        let torn = structure.joints.iter().filter(|j| stops(j));
        gone.extend(torn.map(|j| j.name.clone()));
        let mut each = kept.iter();
        structure.joints.retain(|_| each.next() == Some(&true));
        if let Some(before) = &mut stands.before {
            let mut each = kept.iter();
            before.tensions.retain(|_| each.next() == Some(&true));
        }
        if !gone.is_empty() {
            stands.notes.push(format!(
                "What turns would be stopped by these, so they do not act here: {}",
                gone.join(", ")
            ));
        }
        stands.turning = Some(self.turning.clone());
    }

    /// The displacements of the nodes of all bodies, as the parts have them.
    fn moved(&self, whole: &[DVec3], on: &[&Meshed]) -> Vec<DVec3> {
        let first: usize = on[..self.body].iter().map(|m| m.nodes()).sum();
        let after = first + on[self.body].nodes();
        let of = |p: &Part| -> Vec<DVec3> {
            let own = p.nodes.iter();
            own.map(|n| whole[first + *n as usize]).collect()
        };
        let mut out = whole[..first].to_vec();
        out.extend(of(&self.rest));
        out.extend_from_slice(&whole[after..]);
        out.extend(of(&self.piece));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Piece, Shields, Thrown};
    use kangal_analysis::structure::{BodyFace, FaceJoint, StartGap};

    fn joined(a: usize, b: usize, behaviour: FaceJoint) -> Joint {
        let face = |body| vec![BodyFace { body, face: 0 }];
        Joint {
            name: format!("{a}-{b}"),
            kind: JointKind::Faces {
                first: face(a),
                second: face(b),
                behaviour,
                start: StartGap::default(),
                reach: None,
            },
        }
    }

    /// A wheel on a shaft that carries another wheel; the shaft lies in a
    /// casing, which has a cover.
    #[test]
    fn what_hangs_on_the_body_turns_and_the_shield_does_not() {
        let joints = [
            joined(1, 0, FaceJoint::Bonded),
            joined(1, 2, FaceJoint::Bonded),
            joined(1, 3, FaceJoint::Bonded),
            joined(3, 4, FaceJoint::Bonded),
            joined(0, 5, FaceJoint::Touching),
        ];
        let holds = [false, false, false, true, false, false];
        let turning = turning_with(0, 6, &joints, &holds);
        assert_eq!(turning, [true, true, true, false, false, false]);
    }

    #[test]
    fn the_body_it_breaks_off_is_named_or_the_only_one() {
        let hit = |flies, shields: &[ItemId]| Hit {
            flies,
            shields: Shields::try_from(shields.to_vec()).unwrap(),
            thrown: Some(Thrown {
                piece: Some(Piece::half([0.0; 3], [0.0, 0.0, 1.0])),
                ..Thrown::USUAL
            }),
            ..Hit::USUAL
        };
        let of = |hit: Hit, bodies: &[ItemId]| broken_body(&hit, bodies).ok();
        assert_eq!(of(hit(None, &[5]), &[4, 5]), Some(0));
        assert_eq!(of(hit(None, &[5]), &[4, 5, 6]), None);
        assert_eq!(of(hit(Some(6), &[5]), &[4, 5, 6]), Some(2));
        assert_eq!(of(hit(Some(4), &[]), &[4, 5]), None);
        assert!(breaking(StudyKind::Impact(hit(None, &[5]))).is_some());
        assert!(breaking(StudyKind::Impact(Hit::USUAL)).is_none());
    }
}
