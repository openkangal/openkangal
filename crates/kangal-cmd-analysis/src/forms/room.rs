// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the kinds with a field in the space around the bodies share: the
//! room, the meshes of the bodies and the faces the loads stand on
//! (docs/design/electro.md).

use crate::analysis::{FormCell, Settings, Support};
use crate::analysis_bodies::{face_among, is_structure, mesh_of_body, mesh_with_groups, taking};
use crate::analysis_case::{faces, mesh_spec};
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::electro::{Cut, RoundEdge, SpaceRoom, WallEdge};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::MeshSpec;

/// N·m in a N·mm.
const METRE: f64 = 1e-3;

fn cut(s: &Settings, id: &str) -> Cut {
    match s.chosen(id) {
        "low" => Cut::Low,
        "high" => Cut::High,
        "both" => Cut::Both,
        _ => Cut::Not,
    }
}

/// Where the room ends flat.
pub(super) fn space_cuts(s: &Settings) -> [Cut; 3] {
    ["cut_x", "cut_y", "cut_z"].map(|id| cut(s, id))
}

pub(super) fn space_room(s: &Settings) -> SpaceRoom {
    SpaceRoom {
        times: s.get("room"),
        cuts: space_cuts(s),
        flat: match s.chosen("flat") {
            "across" => WallEdge::Across,
            _ => WallEdge::Along,
        },
        round: match s.chosen("outside") {
            "along" => RoundEdge::Along,
            "across" => RoundEdge::Across,
            _ => RoundEdge::Open,
        },
    }
}

/// The mesh settings of each of `bodies`.
pub(super) fn meshes(job: &Job, bodies: &[BodyOf]) -> Vec<MeshSpec> {
    if is_structure(job.a) {
        let own = taking(job.a, job.source).into_iter();
        return own
            .map(|t| {
                mesh_spec(
                    &mesh_of_body(job.a, job.study, t.entry),
                    t.solid,
                    job.source,
                )
            })
            .collect();
    }
    let shared = mesh_with_groups(job.a, job.a.mesh_of(job.study));
    bodies
        .iter()
        .map(|b| mesh_spec(&shared, b.solid, job.source))
        .collect()
}

/// The faces `supports` stand on, with their bodies.
pub(super) fn on_bodies(job: &Job, bodies: &[BodyOf], supports: &[Support]) -> Vec<BodyFace> {
    if is_structure(job.a) {
        let on = taking(job.a, job.source);
        let found = supports.iter().filter_map(|s| face_among(&on, s));
        return found.map(|(body, face)| BodyFace { body, face }).collect();
    }
    let own = |(body, b): (usize, &BodyOf)| {
        let own = faces(b.solid, supports).into_iter();
        own.map(move |face| BodyFace { body, face })
            .collect::<Vec<_>>()
    };
    bodies.iter().enumerate().flat_map(own).collect()
}

pub(super) fn text(s: &str) -> FormCell {
    s.to_owned().into()
}

/// A number, or `-` where there is none.
pub(super) fn cell(v: Option<f64>) -> FormCell {
    v.map_or_else(|| text("-"), FormCell::from)
}

/// The row of a body in the table of forces; `torque` in N·mm.
pub(super) fn force_row(name: &str, force: DVec3, torque: DVec3) -> Vec<FormCell> {
    let all = [force, METRE * torque].map(|v| v.to_array()).concat();
    let numbers = all.into_iter().map(FormCell::from);
    std::iter::once(text(name)).chain(numbers).collect()
}
