// SPDX-License-Identifier: AGPL-3.0-or-later
//! Do the restraints hold the part? Checked on the geometry before any
//! meshing, so a part that would float is refused at once with a reason
//! instead of a singular matrix minutes later
//! (docs/design/analysis-document.md, "Compute").
//!
//! Each blocked direction `n` at a point `p` resists the rigid motion
//! `(t, w)` by `n . (t + w x p)`. The Gram matrix of all of them has one
//! zero eigenvalue for each independent motion left free.

use crate::narrow::stops;
use crate::symmetric::eigenvalues;
use crate::{Hold, Restraint};
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::geom::Mesh as Triangles;

/// An eigenvalue below this part of the largest one is a free motion.
const FREE: f64 = 1e-7;

/// The number of independent rigid motions `restraints` leave to `solid`:
/// 0 when it is held, 6 without any restraint.
pub fn free_motions(solid: &Solid, restraints: &[Restraint]) -> usize {
    gram(solid, restraints).map_or(6, |g| nullity(g))
}

/// Which motions `restraints` leave to `solid`: along x, y and z, and turning
/// about an axis along each of them, wherever it lies.
pub fn free_ways(solid: &Solid, restraints: &[Restraint]) -> [bool; 6] {
    let Some(gram) = gram(solid, restraints) else {
        return [true; 6];
    };
    // The chosen motions alone; the others count as held.
    let only = |kept: &[usize]| {
        let mut own = [[0.0; 6]; 6];
        for i in 0..6 {
            for j in 0..6 {
                own[i][j] = match (kept.contains(&i), kept.contains(&j)) {
                    (true, true) => gram[i][j],
                    _ if i == j => gram.iter().enumerate().map(|(k, g)| g[k]).sum(),
                    _ => 0.0,
                };
            }
        }
        nullity(own)
    };
    let shifts = only(&[0, 1, 2]);
    [0, 1, 2, 3, 4, 5].map(|k| match k {
        0..=2 => only(&[k]) > 0,
        // A turn about an axis off the centre is one with a shift.
        _ => only(&[0, 1, 2, k]) > shifts,
    })
}

fn nullity(gram: [[f64; 6]; 6]) -> usize {
    let values = eigenvalues(gram);
    let largest = values.iter().copied().fold(0.0, kangal_field::larger);
    values.iter().filter(|v| !(**v > FREE * largest)).count()
}

/// What the blocked directions make of the six motions; `None`: none is blocked.
fn gram(solid: &Solid, restraints: &[Restraint]) -> Option<[[f64; 6]; 6]> {
    let tess = kangal_geom::tess::tessellate(solid);
    let blocked: Vec<(DVec3, DVec3)> = (restraints.iter())
        .flat_map(|r| blocked_by(solid, &tess, r))
        .collect();
    if blocked.is_empty() {
        return None;
    }
    let centre = blocked.iter().map(|b| b.0).sum::<DVec3>() / blocked.len() as f64;
    let reach = blocked
        .iter()
        .map(|b| b.0.distance(centre))
        .fold(0.0, f64::max)
        .max(1e-9);
    let mut gram = [[0.0; 6]; 6];
    for (p, n) in blocked {
        let m = ((p - centre) / reach).cross(n);
        let row = [n.x, n.y, n.z, m.x, m.y, m.z];
        for (g, a) in gram.iter_mut().zip(row) {
            for (x, b) in g.iter_mut().zip(row) {
                *x += a * b;
            }
        }
    }
    Some(gram)
}

/// The points of what `r` stands on with the directions it blocks there.
pub(crate) fn blocked_by(solid: &Solid, tess: &Triangles, r: &Restraint) -> Vec<(DVec3, DVec3)> {
    let mut out = blocked(solid, tess, r.hold, &r.faces);
    for p in r.narrow.iter().flat_map(|n| n.places(solid)) {
        out.extend(stops(r.hold, p).into_iter().map(|n| (p, n)));
    }
    out
}

/// The points of `faces` with the directions `hold` blocks there.
pub(crate) fn blocked(
    solid: &Solid,
    tess: &Triangles,
    hold: Hold,
    faces: &[FaceId],
) -> Vec<(DVec3, DVec3)> {
    let mut out = Vec::new();
    for (p, normal) in points(solid, tess, faces) {
        match hold {
            Hold::Clamp | Hold::Carried => out.extend(DVec3::AXES.map(|n| (p, n))),
            Hold::Slide => out.push((p, normal)),
            Hold::Directions { axes, .. } => {
                let held = axes.held_at(p, hold.held());
                out.extend(held.into_iter().map(|n| (p, n)));
            }
            Hold::Elastic { .. } | Hold::Resting { .. } => {
                let (across, along) = match hold {
                    Hold::Elastic { across, along } => (across, along),
                    Hold::Resting { across, along } => (across.unwrap_or(1.0), along),
                    _ => (0.0, 0.0),
                };
                let u = normal.any_orthonormal_vector();
                if across > 0.0 {
                    out.push((p, normal));
                }
                if along > 0.0 {
                    out.extend([(p, u), (p, normal.cross(u))]);
                }
            }
        }
    }
    out
}

/// The corners of the display triangles of `faces` with the outward normals
/// of their surfaces.
pub(crate) fn points(solid: &Solid, tess: &Triangles, faces: &[FaceId]) -> Vec<(DVec3, DVec3)> {
    let own = tess
        .tris
        .iter()
        .filter(|t| faces.contains(&(t.face as usize)));
    own.flat_map(|t| {
        let face = &solid.faces[t.face as usize];
        t.p.map(|p| (p, face.normal(face.surface.project(p))))
    })
    .collect()
}
