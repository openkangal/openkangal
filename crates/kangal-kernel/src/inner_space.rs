// SPDX-License-Identifier: AGPL-3.0-or-later
//! The space inside a solid as a solid of its own: what a tank, a housing or
//! a pipe holds (docs/design/sound.md, "The space inside a part").
//!
//! Without openings it is every void of the solid. With them it is the space
//! behind the holes of the picked faces: from the edges of those holes the
//! inner faces are walked over, and the holes are closed by the caps of
//! [`crate::surface_solid::close`].

use crate::body::{extract_faces, BodyError};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::surface_solid::{close, CloseError};
use std::fmt;

/// Where a face of the space comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpaceFace {
    /// The other side of this face of the solid.
    Wall(FaceId),
    /// It closes a hole of this face.
    Opening(FaceId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct InnerSpace {
    pub solid: Solid,
    /// For every face of the space.
    pub faces: Vec<SpaceFace>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum InnerSpaceError {
    /// The solid is full: it has no void, and no opening was named.
    Full,
    /// This face is not there or has no hole.
    NoHole(FaceId),
    /// The space goes on to the outside: a hole is not named. The outer face
    /// that was reached.
    Leaks(FaceId),
    /// The walls do not make a sheet.
    Walls(BodyError),
    Closing(CloseError),
}

impl fmt::Display for InnerSpaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InnerSpaceError::Full => write!(f, "the part has no closed space inside"),
            InnerSpaceError::NoHole(face) => write!(f, "face {face} has no hole"),
            InnerSpaceError::Leaks(_) => {
                write!(
                    f,
                    "the space inside goes on to the outside through a hole that is not closed"
                )
            }
            InnerSpaceError::Walls(e) => write!(f, "the walls of the space: {e}"),
            InnerSpaceError::Closing(e) => write!(f, "the space cannot be closed: {e}"),
        }
    }
}

impl std::error::Error for InnerSpaceError {}

/// The space inside `solid`. `openings`: the outer faces whose holes lead into
/// it, such as the rim of a pot or the end of a pipe.
pub fn inner_space(solid: &Solid, openings: &[FaceId]) -> Result<InnerSpace, InnerSpaceError> {
    let walls = if openings.is_empty() {
        voids(solid)
    } else {
        behind(solid, openings)?
    };
    if walls.is_empty() {
        return Err(InnerSpaceError::Full);
    }
    let sheet = extract_faces(solid, &walls).map_err(InnerSpaceError::Walls)?;
    let closed = close(&sheet.sheet).map_err(InnerSpaceError::Closing)?.solid;
    // The caps come after the walls and use their edges.
    let mut faces: Vec<SpaceFace> = walls.iter().map(|f| SpaceFace::Wall(*f)).collect();
    for cap in &closed.faces[walls.len()..] {
        let first = cap.loops[0][0].edge;
        let edge = sheet.edges.get(first).copied();
        let own = |f: &&FaceId| edge.is_some_and(|e| hole_edges(solid, **f).any(|h| h == e));
        let from = openings.iter().find(own);
        faces.push(SpaceFace::Opening(
            *from.ok_or(InnerSpaceError::Leaks(walls[0]))?,
        ));
    }
    Ok(InnerSpace {
        solid: closed,
        faces,
    })
}

fn voids(solid: &Solid) -> Vec<FaceId> {
    let shells = solid.lumps.iter().flat_map(|l| l.shells.iter().skip(1));
    shells
        .flat_map(|s| solid.shells[*s].faces.iter().copied())
        .collect()
}

fn hole_edges(solid: &Solid, face: FaceId) -> impl Iterator<Item = EdgeId> + '_ {
    let holes = solid.faces[face].loops.iter().skip(1);
    holes.flatten().map(|c| c.edge)
}

/// The faces reached from the holes of `openings` without going over these.
fn behind(solid: &Solid, openings: &[FaceId]) -> Result<Vec<FaceId>, InnerSpaceError> {
    let mut of_edge: Vec<Vec<FaceId>> = vec![Vec::new(); solid.edges.len()];
    for (f, face) in solid.faces.iter().enumerate() {
        for c in face.loops.iter().flatten() {
            of_edge[c.edge].push(f);
        }
    }
    let is_opening = |f: FaceId| openings.contains(&f);
    let mut outer = vec![false; solid.edges.len()];
    let mut open = Vec::new();
    for &f in openings {
        if solid.faces.get(f).is_none_or(|face| face.loops.len() < 2) {
            return Err(InnerSpaceError::NoHole(f));
        }
        for c in &solid.faces[f].loops[0] {
            outer[c.edge] = true;
        }
        open.extend(hole_edges(solid, f).flat_map(|e| of_edge[e].iter().copied()));
    }
    let mut taken = vec![false; solid.faces.len()];
    let mut out = Vec::new();
    while let Some(f) = open.pop() {
        if is_opening(f) || std::mem::replace(&mut taken[f], true) {
            continue;
        }
        out.push(f);
        for c in solid.faces[f].loops.iter().flatten() {
            if outer[c.edge] {
                return Err(InnerSpaceError::Leaks(f));
            }
            open.extend(of_edge[c.edge].iter().copied().filter(|g| !taken[*g]));
        }
    }
    out.sort_unstable();
    Ok(out)
}

#[cfg(test)]
#[path = "inner_space_tests.rs"]
mod tests;
