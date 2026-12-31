// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat exchange with a flow computed on its own: its film coefficients come
//! in as a condition, the temperature of the walls goes back
//! (docs/design/heat.md, "With a flow").

use crate::structure::BodyFace;
use crate::supports::set;
use crate::{AnalysisError, Meshed};
use glam::DVec3;
use kangal_field::{WallMap, WallPiece, WallState};
use kangal_heat::{FaceAction, FilmField};

/// The convection `state` has on `faces`, for a condition on just these faces
/// in this order. A face the state does not know is refused when the heat is
/// computed.
pub fn film_by_place(state: &WallState, faces: &[BodyFace]) -> Result<FaceAction, AnalysisError> {
    if !state.is_sound() {
        return Err(AnalysisError::BadInput("the values at the walls"));
    }
    if state.film.is_empty() || state.around.is_empty() {
        return Err(AnalysisError::Condition(
            "the flow was computed without heat and has no film coefficients".into(),
        ));
    }
    let map = WallMap::new(state);
    let keys: Vec<(u32, u32)> = faces.iter().map(key).collect();
    Ok(FaceAction::ConvectionBy(FilmField::new(move |i, place| {
        let (body, face) = *keys.get(i)?;
        let found = map.at(body, face, place)?;
        Some([found.film, found.around])
    })))
}

/// Temperature (K) and heat into the solid on `faces`, for a flow. Both are
/// read from the values at the nodes of the bodies, laid one after the other
/// as in a [`super::HeatResult`]. The flux at nodes is a mean of elements, so
/// its sum is only near the heat of the condition; that one is exact.
pub fn wall_state(
    meshed: &[&Meshed],
    temperature: &[f64],
    flux: &[DVec3],
    faces: &[BodyFace],
) -> Result<WallState, AnalysisError> {
    let mut first = vec![0];
    for m in meshed {
        first.push(first[first.len() - 1] + m.mesh.nodes.len());
    }
    let nodes = first[meshed.len()];
    if temperature.len() != nodes || flux.len() != nodes {
        return Err(AnalysisError::BadInput("not every node has its value"));
    }
    let mut out = WallState::default();
    for f in faces {
        let sides = meshed
            .get(f.body)
            .and_then(|m| Some((&m.mesh, m.mesh.side_sets.get(&set(f.face))?)));
        let Some((mesh, sides)) = sides else {
            return Err(AnalysisError::BadInput("a face that is not on its body"));
        };
        let (body, face) = key(f);
        for &(e, side) in sides {
            for t in mesh.face_triangles(e as usize, side as usize) {
                let own = t.map(|n| n as usize);
                let [a, b, c] = own.map(|n| DVec3::from(mesh.nodes[n]));
                let area = 0.5 * (b - a).cross(c - a);
                let at = own.map(|n| n + first[f.body]);
                let through = at.iter().map(|n| flux[*n]).sum::<DVec3>() / 3.0;
                out.pieces.push(WallPiece {
                    body,
                    face,
                    centre: ((a + b + c) / 3.0).into(),
                    area: area.into(),
                });
                out.temperature
                    .push(at.iter().map(|n| temperature[*n]).sum::<f64>() / 3.0);
                out.flux.push(-through.dot(area.normalize_or_zero()));
            }
        }
    }
    Ok(out)
}

fn key(f: &BodyFace) -> (u32, u32) {
    (f.body as u32, f.face as u32)
}
