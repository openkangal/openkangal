// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin of the bodies as triangles that send out sound, and how far the
//! patterns of a swinging structure move each of them. The triangles need the
//! size of the waves in the fluid, not that of the elements of the part.

use super::sound_error;
use crate::{AnalysisError, Meshed};
use kangal_field::vec3::dot;
use kangal_field::ElementSearch;
use kangal_geom::brep::{FaceId, Solid};
use kangal_sound::radiation::{Skin, Surface};
use kangal_sound::SoundError;
use kangal_volmesh::{surface_mesh_of, MeshError, MeshOptions};

/// Round faces keep so many triangles around a circle.
const AROUND: u32 = 8;

/// The `wanted` faces of `solid` as triangles of about `size` with the face of
/// each; the faces of its voids are never among them.
pub fn skin_mesh(
    solid: &Solid,
    size: f64,
    wanted: &dyn Fn(FaceId) -> bool,
    stopped: fn() -> bool,
) -> Result<(Surface, Vec<FaceId>), AnalysisError> {
    let mut outer = vec![false; solid.faces.len()];
    for l in &solid.lumps {
        for f in l
            .shells
            .first()
            .iter()
            .flat_map(|s| &solid.shells[**s].faces)
        {
            outer[*f] = true;
        }
    }
    let mut options = MeshOptions::new(size);
    options.per_circle = Some(AROUND);
    options.min_size = Some(size / 4.0);
    options.sag = Some(size / 3.0);
    options.stop = Some(stopped);
    let made = surface_mesh_of(solid, &options, &|f| outer[f] && wanted(f));
    let made = made.map_err(|e| match e {
        MeshError::Stopped => AnalysisError::Stopped,
        e => AnalysisError::Mesh(e),
    })?;
    let surface = Surface {
        points: made.points.iter().map(|p| p.to_array()).collect(),
        triangles: made.triangles,
    };
    Ok((surface, made.faces))
}

/// How far each of `patterns` (three numbers for every node of all `meshed`,
/// one after the other; empty: no motion) moves each piece of `skin` out along
/// its normal.
pub fn moved_out(
    meshed: &[&Meshed],
    patterns: &[&[f64]],
    skin: &Skin,
) -> Result<Vec<Vec<f64>>, AnalysisError> {
    let bad = |_| AnalysisError::BadInput("the mesh of a body");
    let mut first = 0;
    let mut bodies = Vec::with_capacity(meshed.len());
    for m in meshed {
        bodies.push((ElementSearch::new(&m.mesh).map_err(bad)?, first));
        first += m.mesh.nodes.len();
    }
    if (patterns.iter()).any(|p| !p.is_empty() && p.len() != 3 * first) {
        return Err(AnalysisError::BadInput("the patterns of the motion"));
    }
    let mut out = vec![Vec::with_capacity(skin.pieces.len()); patterns.len()];
    for piece in &skin.pieces {
        // Of the body that holds the middle of the piece or is nearest to it.
        let places = (bodies.iter()).filter_map(|(s, n)| Some((s, n, s.locate(piece.centre)?)));
        let near = places.min_by(|a, b| a.2.distance.total_cmp(&b.2.distance));
        let (search, first, place) =
            near.ok_or_else(|| sound_error(SoundError::BadSkin("is not a number")))?;
        let weights: Vec<(usize, f64)> = (search.weights(&place))
            .map(|(n, w)| (3 * (first + n as usize), w))
            .collect();
        for (p, out) in patterns.iter().zip(&mut out) {
            let own = |(n, w): &(usize, f64)| w * dot([p[*n], p[n + 1], p[n + 2]], piece.normal);
            out.push(match p.is_empty() {
                true => 0.0,
                false => weights.iter().map(own).sum(),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "sending_tests.rs"]
mod tests;
