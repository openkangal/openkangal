// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces held at a point as joints of a structure to the ground, and what
//! those carry as reactions (docs/design/analysis-options.md, "From a
//! point"). The joints stand behind those of the connections.

use crate::analysis::{self, Item, ItemId, PointHold, ReactionValue, Restraint, Study, Support};
use crate::analysis_axes::directions_on;
use crate::analysis_case::MM;
use crate::analysis_structure::condition;
use crate::build::Shape;
use glam::DVec3;
use kangal_analysis::structure::{BodyFace, Connector, Joint, JointKind, JointResult, Motion};
use kangal_analysis::{AnalysisError, StaticResult};

/// The restraints of `study` that hold at a point.
fn held(study: &Study) -> impl Iterator<Item = (&Item<Restraint>, PointHold)> {
    study.restraints.iter().filter_map(|r| match r.what {
        Restraint::Point(hold) => Some((r, hold)),
        _ => None,
    })
}

/// Those that hold their faces themselves, in their order.
pub(crate) fn on_faces(study: &Study) -> impl Iterator<Item = &Item<Restraint>> {
    study.restraints.iter().filter(|r| !r.what.is_of_point())
}

/// Does `study` need joints for its restraints?
pub(crate) fn any(study: &Study) -> bool {
    held(study).next().is_some()
}

/// The joints of `study`. `on` finds the faces a restraint stands on, and
/// the solid of the first one, with what it stands on.
pub(crate) fn joints<'s>(
    study: &Study,
    on: impl Fn(&Item<Restraint>) -> (Option<&'s Shape>, Vec<Support>, Vec<BodyFace>),
) -> Result<Vec<Joint>, AnalysisError> {
    held(study)
        .map(|(item, hold)| {
            let refused = |why: &str| condition(format!("{} {why}", item.name));
            let (solid, supports, faces) = on(item);
            let solid = solid.ok_or_else(|| refused("is on no face"))?;
            if supports.iter().any(|s| s.edge.is_some()) {
                return Err(refused(
                    "is held from a point and stands on an edge or a corner: take faces",
                ));
            }
            if faces.iter().any(|f| f.body != faces[0].body) {
                return Err(refused(
                    "holds faces of several bodies from one point: give each body its own",
                ));
            }
            let axes = directions_on(solid, hold.axes, &supports).ok_or_else(|| {
                refused("takes the directions of its first face, which is neither flat nor round")
            })?;
            Ok(Joint {
                name: item.name.clone(),
                kind: JointKind::Connector(connector(&hold, axes, faces)),
            })
        })
        .collect()
}

fn connector(hold: &PointHold, axes: [DVec3; 3], faces: Vec<BodyFace>) -> Connector {
    let mut motions = [Motion::Free; 6];
    for (k, (to, from)) in motions.iter_mut().zip(hold.motions).enumerate() {
        // About a direction the document has N·m, the engine N·mm.
        let turning = if k < 3 { 1.0 } else { MM };
        *to = match from {
            analysis::Motion::Free => Motion::Free,
            analysis::Motion::Held => Motion::Held,
            // The joint counts how the ground moves against the faces.
            analysis::Motion::Driven(by) => Motion::Driven(-by),
            analysis::Motion::Elastic(k) => Motion::Elastic(k * turning),
        };
    }
    Connector {
        ends: [faces, Vec::new()],
        at: hold.at.map(DVec3::from),
        axis: axes[0],
        side: Some(axes[1]),
        motions,
        rigid: hold.stiff,
        within: hold.within,
    }
}

/// What every restraint of `study` does to the part, in their order, and all
/// of them together. `joints` are those of the whole structure.
pub(crate) fn reactions(
    study: &Study,
    field: &StaticResult,
    joints: &[JointResult],
) -> (Vec<ReactionValue>, DVec3) {
    let first = joints.len().saturating_sub(held(study).count());
    let mut at_points = joints[first..].iter();
    let mut on_faces = field.reactions.iter();
    let mut whole = field.reaction;
    let mut out = Vec::with_capacity(study.restraints.len());
    for r in &study.restraints {
        let found = if r.what.is_of_point() {
            let own = at_points.next().map(|j| (j.at, j.force, j.moment));
            whole += own.map_or(DVec3::ZERO, |o| o.1);
            own
        } else {
            on_faces.next().map(|r| (r.at, r.force, r.moment))
        };
        out.extend(found.map(|(at, force, moment)| ReactionValue {
            item: r.id,
            at: at.into(),
            force: force.into(),
            // N.mm to N.m.
            moment: (moment / MM).into(),
        }));
    }
    (out, whole)
}

/// The place of restraint `id` among those of the engine; `None`: it is not
/// there, or holds at a point.
pub(crate) fn place_on_faces(study: &Study, id: ItemId) -> Option<usize> {
    on_faces(study).position(|r| r.id == id)
}
