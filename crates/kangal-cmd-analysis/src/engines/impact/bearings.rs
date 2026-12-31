// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaft bearings in an impact (docs/design/impact-cases.md, "Bearings"):
//! springs square to the axis of the seat between it and the ground, which
//! let it turn. What a bearing carries at most says what the lost balance and
//! the blow bring to it.

use super::{Standing, KILO};
use crate::analysis::{BearingPush, Item, Restraint, Study, Uneven};
use crate::analysis_symbols::axis_of;
use crate::build::Shape;
use crate::engines::Job;
use crate::joint_kinds::beside_middle;
use glam::DVec3;
use kangal_analysis::structure::impact::ImpactResult;
use kangal_analysis::structure::{BodyFace, Connector, Joint, JointKind, Motion, Structure};
use kangal_analysis::AnalysisError;

/// `study` without its bearings, which are no restraints of the bodies.
pub(super) fn left_out(study: &Study) -> Study {
    let mut out = study.clone();
    out.restraints.retain(|r| !r.what.is_of_rotor());
    out
}

/// The stiffness at `turns` a minute, N/mm; `None`: it is no bearing.
fn stiffness_at(what: &Restraint, turns: f64) -> Option<f64> {
    let Restraint::ShaftBearing {
        stiffness, faster, ..
    } = *what
    else {
        return None;
    };
    let Some(at) = faster else {
        return Some(stiffness);
    };
    let part = (turns.abs() / at.speed).min(1.0);
    Some(stiffness + part * (at.stiffness - stiffness))
}

/// What it does down, when that is not what it does across.
fn uneven(what: &Restraint) -> Option<Uneven> {
    match *what {
        Restraint::ShaftBearing { uneven, .. } => uneven,
        _ => None,
    }
}

/// Has the bearing a damping, at rest or when it turns?
fn slows(what: &Restraint) -> bool {
    let Restraint::ShaftBearing {
        damping,
        faster,
        uneven,
        ..
    } = *what
    else {
        return false;
    };
    let more = faster.map(|at| at.damping).into_iter();
    let mut more = more.chain(uneven.map(|u| u.damping));
    damping > 0.0 || more.any(|d| d > 0.0)
}

/// Puts the bearings of the study behind the joints of `stands`. `seat`
/// finds the faces of one with their solids; `turns`: how fast the shaft
/// turned, 1/min.
pub(super) fn put<'s>(
    job: &Job,
    stands: &mut Standing,
    turns: f64,
    seat: impl Fn(&Item<Restraint>) -> Vec<(BodyFace, &'s Shape)>,
) -> Result<(), AnalysisError> {
    for r in &job.study.restraints {
        let Some(stiffness) = stiffness_at(&r.what, turns) else {
            continue;
        };
        let uneven = uneven(&r.what);
        let down = uneven.map_or(stiffness, |u| u.stiffness);
        if !(stiffness > 0.0 || down > 0.0) {
            continue;
        }
        let refused = |why: &str| AnalysisError::Condition(format!("{} {why}", r.name));
        let seat = seat(r);
        let (first, solid) = seat.first().ok_or_else(|| refused("stands on no face"))?;
        if seat.iter().any(|s| s.0.body != first.body) {
            return Err(refused("is on seats of several bodies: give each its own"));
        }
        let axis = axis_of(solid, first.face).ok_or_else(|| refused("is not on a round seat"))?;
        let mut motions = [Motion::Free; 6];
        // The second axis is the one that goes down.
        for (own, k) in motions[1..3].iter_mut().zip([down, stiffness]) {
            if k > 0.0 {
                *own = Motion::Elastic(k);
            }
        }
        stands.structure.joints.push(Joint {
            name: r.name.clone(),
            kind: JointKind::Connector(Connector {
                ends: [seat.iter().map(|s| s.0).collect(), Vec::new()],
                // Of a wheel that broke only a part of the seat is left, whose
                // own middle goes round: the bearing would feel that too.
                at: Some(beside_middle(axis, seat.iter().map(|s| (s.1, s.0.face)))),
                axis: axis.1,
                side: uneven.map(|u| DVec3::from(u.down.direction())),
                motions,
                rigid: false,
                within: None,
            }),
        });
        stands.bearings += 1;
        if uneven.is_some_and(|u| u.coupled_stiffness != [0.0; 2]) {
            stands.notes.push(format!(
                "{}: the force it gives sideways to a way does not act in a blow",
                r.name
            ));
        }
        if slows(&r.what) {
            stands.notes.push(format!(
                "{}: its damping does not act in a blow, so the shaft swings on for longer here \
                 than it would, and later pushes are rather too hard",
                r.name
            ));
        }
    }
    if let Some(before) = &mut stands.before {
        before.tensions.resize(stands.structure.joints.len(), None);
    }
    Ok(())
}

/// What the last `count` joints of `structure`, which are the bearings, carried.
pub(super) fn pushes(r: &ImpactResult, structure: &Structure, count: usize) -> Vec<BearingPush> {
    let first = structure.joints.len().saturating_sub(count);
    let each = r.links.iter().filter(|(joint, _)| *joint >= first);
    each.map(|(joint, most)| BearingPush {
        name: structure.joints[*joint].name.clone(),
        force: most.along.hypot(most.across),
        time: KILO * most.time,
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::BearingAt;

    #[test]
    fn a_bearing_gets_stiffer_up_to_its_speed() {
        let own = |faster| Restraint::ShaftBearing {
            stiffness: 100.0,
            damping: 0.0,
            faster,
            uneven: None,
        };
        assert_eq!(stiffness_at(&own(None), 5000.0), Some(100.0));
        let at = BearingAt {
            speed: 1000.0,
            stiffness: 300.0,
            damping: 0.0,
        };
        assert_eq!(stiffness_at(&own(Some(at)), -500.0), Some(200.0));
        assert_eq!(stiffness_at(&own(Some(at)), 9000.0), Some(300.0));
        assert_eq!(stiffness_at(&Restraint::Clamp, 1.0), None);
    }
}
