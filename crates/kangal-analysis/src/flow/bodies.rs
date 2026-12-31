// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies beside a flow for the solver: which cell of solid is of which body, and what
//! holds the heat up where two of them touch.

use super::case::InBodies;
use super::compute::SEGMENTS;
use super::{skin, RoomError};
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::{Bodies, Body, Mesh, Solid as Conducts, Triangles, Walls};
use kangal_geom::brep::Solid;

/// A face that lies nearly along the contact counts for at least this part of it.
const SLANTED: f64 = 0.1;

pub(super) fn bodies(
    solids: &[&Solid],
    own: &InBodies,
    mesh: &Mesh,
) -> Result<Bodies, AnalysisError> {
    if own.bodies.len() != solids.len() {
        return Err(AnalysisError::BadInput("the matter of the bodies"));
    }
    let several = solids.len() > 1;
    let (whose, skins) = belongs(solids, mesh)?;
    let mut volume = vec![0.0; solids.len()];
    for (i, v) in mesh.volume[mesh.fluid..].iter().enumerate() {
        volume[whose.get(i).map_or(0, |b| *b as usize)] += v;
    }
    let mut source = vec![0.0; solids.len()];
    for (on, watt) in &own.made {
        let every: Vec<usize> = (0..solids.len()).collect();
        let on = if on.is_empty() { &every } else { on };
        let room: f64 = on.iter().filter_map(|b| volume.get(*b)).sum();
        for b in on.iter().filter(|b| **b < solids.len() && room > 0.0) {
            source[*b] += watt / room;
        }
    }
    let all = (own.bodies.iter().zip(&source))
        .map(|(b, source)| Body {
            solid: Conducts {
                source: *source,
                ..b.solid
            },
            warms: b.warms.clone(),
        })
        .collect();
    let between = match several && own.between.iter().any(|b| b.resists > 0.0) {
        true => between(own, mesh, &whose, &skins),
        false => Vec::new(),
    };
    Ok(Bodies {
        all,
        whose,
        between,
    })
}

/// The body of each cell of solid, and the skins it was told by; both empty for a single body.
fn belongs(solids: &[&Solid], mesh: &Mesh) -> Result<(Vec<u32>, Vec<Triangles>), AnalysisError> {
    if solids.len() < 2 {
        return Ok(Default::default());
    }
    let skins: Vec<Triangles> = (solids.iter())
        .map(|s| skin(s, SEGMENTS, 0, |_| true, false))
        .collect::<Result<_, RoomError>>()
        .map_err(super::compute::told)?;
    let solid = mesh.centre[mesh.fluid..].iter();
    Ok((solid.map(|p| whose(&skins, *p)).collect(), skins))
}

/// The body of each cell of solid; empty for a single body.
pub(super) fn whose_all(solids: &[&Solid], mesh: &Mesh) -> Result<Vec<u32>, AnalysisError> {
    Ok(belongs(solids, mesh)?.0)
}

/// The body a place lies in, or nearest to.
fn whose(skins: &[Triangles], p: DVec3) -> u32 {
    let mut best = (0, f64::INFINITY);
    for (b, s) in skins.iter().enumerate() {
        // Outside of the box around it there is no need to look closely.
        let (low, high) = s.bounds();
        let outside = p.distance(p.clamp(low, high));
        if outside >= best.1.max(0.0) && outside > 0.0 {
            continue;
        }
        let deep = s.nearest(p).distance;
        if deep < best.1 {
            best = (b as u32, deep);
        }
    }
    best.0
}

/// m² K/W at each face between two cells of solid. The faces of the cells stand for the
/// contact as steps do for a ramp: together they are larger than it, by as much as they
/// are slanted.
fn between(own: &InBodies, mesh: &Mesh, whose: &[u32], skins: &[Triangles]) -> Vec<f64> {
    let of = |c: u32| whose[c as usize - mesh.fluid] as usize;
    (mesh.solid_faces.iter())
        .map(|f| {
            let (a, b) = (of(f.from), of(f.to));
            if a == b {
                return 0.0;
            }
            let pair = |p: &&super::Between| p.bodies == [a, b] || p.bodies == [b, a];
            let Some(held) = own.between.iter().find(pair).filter(|p| p.resists > 0.0) else {
                return 0.0;
            };
            let from = mesh.centre[f.from as usize];
            let square = (skins[a].nearest(from).point - from).try_normalize();
            let along = square.map_or(1.0, |s| s.dot(f.area.normalize()).abs());
            held.resists / along.max(SLANTED)
        })
        .collect()
}
