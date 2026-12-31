// SPDX-License-Identifier: AGPL-3.0-or-later
//! A boss or a pocket that is an outline drawn on a flat face and carried on
//! square to it (docs/design/found-features.md, "Pads and pockets").

use super::Odd;
use crate::brep::{EdgeId, FaceId, Solid};
use crate::surface::Surface;
use glam::DVec3;

const SAME: f64 = 1e-5;

/// An outline on a flat face and how far it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Prism {
    /// The flat face it stands on.
    pub host: FaceId,
    /// The outline: a loop of the host.
    pub edges: Vec<EdgeId>,
    /// Out of the material.
    pub normal: DVec3,
    /// Is it a boss, not a pocket?
    pub is_raised: bool,
    /// How high or how deep; `None`: an opening through the solid.
    pub height: Option<f64>,
}

/// Which boss or pocket the faces `faces` of `solid` are.
pub fn read_prism(solid: &Solid, faces: &[FaceId]) -> Result<Prism, Odd> {
    // The loops of other faces it stands in.
    let mut is_own = vec![false; solid.edges.len()];
    for c in faces
        .iter()
        .flat_map(|f| solid.faces[*f].loops.iter().flatten())
    {
        is_own[c.edge] = true;
    }
    let mut rims: Vec<(FaceId, usize)> = Vec::new();
    for (f, face) in solid
        .faces
        .iter()
        .enumerate()
        .filter(|f| !faces.contains(&f.0))
    {
        for (k, l) in face.loops.iter().enumerate() {
            if l.iter().any(|c| is_own[c.edge]) {
                rims.push((f, k));
            }
        }
    }
    let &(host, ring) = rims.first().ok_or(Odd::Shape)?;
    let flat = solid.faces[host].plane().ok_or(Odd::RoundFace)?;
    let n = flat.normal();
    let height = |p: DVec3| (p - flat.origin).dot(n);
    // Its floor or top, and its walls.
    let mut caps: Vec<f64> = Vec::new();
    let mut walls: Vec<FaceId> = Vec::new();
    for &f in faces {
        let upright = match &solid.faces[f].surface {
            Surface::Plane(p) if p.normal().cross(n).length() < SAME => {
                caps.push(height(p.origin));
                continue;
            }
            Surface::Plane(p) => p.normal().dot(n).abs() < SAME,
            Surface::Cylinder(c) => c.frame.z.cross(n).length() < SAME,
            Surface::Cone(_) => return Err(Odd::Drafted),
            _ => false,
        };
        if !upright {
            return Err(Odd::Shape);
        }
        walls.push(f);
    }
    let touches = |f: &FaceId, e: EdgeId| {
        let mut edges = solid.faces[*f].loops.iter().flatten();
        edges.any(|c| c.edge == e)
    };
    let edges: Vec<EdgeId> = (solid.faces[host].loops[ring].iter())
        .map(|c| c.edge)
        .collect();
    // A wall that does not start on the outline belongs to something else.
    let starts = |f: &FaceId| edges.iter().any(|e| touches(f, *e));
    if walls.is_empty() || !walls.iter().all(starts) {
        return Err(Odd::Steps);
    }
    let level = caps.first().copied();
    if caps.iter().any(|h| (h - level.unwrap_or(0.0)).abs() > SAME) {
        return Err(Odd::Steps);
    }
    let through = match (&rims[..], level) {
        (&[_], Some(_)) => false,
        (&[_, (other, _)], None) => {
            let far = solid.faces[other].plane().ok_or(Odd::RoundFace)?;
            if far.normal().dot(n) > SAME - 1.0 {
                return Err(Odd::Shape);
            }
            true
        }
        _ => return Err(Odd::Steps),
    };
    Ok(Prism {
        host,
        edges,
        normal: n,
        is_raised: level.is_some_and(|h| h > 0.0),
        height: level.filter(|_| !through).map(f64::abs),
    })
}
