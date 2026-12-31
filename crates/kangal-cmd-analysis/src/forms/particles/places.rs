// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces a load stands on, among the bodies of a study.

use super::{refuse, M};
use crate::analysis::{Item, Load};
use crate::analysis_state::face_of;
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::AnalysisError;

/// A face: the number of its body among those of the study, and its own.
pub(in crate::forms) type Face = (usize, usize);

/// The faces `load` stands on; none is refused by the name of the load.
pub(in crate::forms) fn faces_of(
    job: &Job,
    bodies: &[BodyOf],
    load: &Item<Load>,
) -> Result<Vec<Face>, AnalysisError> {
    let on = job.a.with_groups(&load.supports, &load.groups);
    let among = |s| {
        let mut all = bodies.iter().enumerate();
        all.find_map(|(i, b)| Some((i, face_of(b.solid, s)?)))
    };
    let mut out: Vec<Face> = on.iter().filter_map(among).collect();
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        return refuse(format!("{}: it stands on no face", load.name));
    }
    Ok(out)
}

/// The triangles of `faces`, m, out of their solids.
pub(in crate::forms) fn area_of(bodies: &[BodyOf], faces: &[Face]) -> Vec<[DVec3; 3]> {
    let of = |(body, face): &Face| {
        let tris = bodies[*body].solid.mesh.tris.iter();
        let own = tris.filter(|t| t.face as usize == *face);
        own.map(|t| t.p.map(|p| p * M)).collect::<Vec<_>>()
    };
    faces.iter().flat_map(of).collect()
}

/// Out of the solids, as long as the area seen from there, m².
pub(in crate::forms) fn outwards(area: &[[DVec3; 3]]) -> DVec3 {
    let of = |[a, b, c]: &[DVec3; 3]| 0.5 * (*b - *a).cross(*c - *a);
    area.iter().map(of).sum()
}

/// The middle of the area, m.
pub(in crate::forms) fn middle(area: &[[DVec3; 3]]) -> DVec3 {
    let (mut sum, mut all) = (DVec3::ZERO, 0.0);
    for t in area {
        let own = outwards(std::slice::from_ref(t)).length();
        sum += (t[0] + t[1] + t[2]) / 3.0 * own;
        all += own;
    }
    if all > 0.0 {
        sum / all
    } else {
        DVec3::ZERO
    }
}
