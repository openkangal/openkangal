// SPDX-License-Identifier: AGPL-3.0-or-later
//! The places of the skin at the points of a cage, and the cage whose skin
//! goes through given places (docs/design/cage.md §5).

use crate::cage::{Cage, CageError, ENDLESS, MOST_FACES};
use crate::mesh::{Mesh, Names};
use glam::DVec3;

/// Rounds, how much of what is missing each adds, and how near the places are
/// met, as a part of the size.
const ROUNDS: usize = 200;
const SHARE: f64 = 1.5;
const NEAR: f64 = 1e-10;

/// Where the skin is at each point of the cage. A point no face uses stays.
pub fn on_skin(cage: &Cage) -> Result<Vec<DVec3>, CageError> {
    cage.check()?;
    places(cage)
}

/// The same of a cage whose rules were looked at.
fn places(cage: &Cage) -> Result<Vec<DVec3>, CageError> {
    let mut names = Names::default();
    let mut mesh = Mesh::of(cage, &mut names);
    while mesh.faces.iter().any(|f| f.at.len() != 4) || mesh.sharp.values().any(|s| *s < ENDLESS) {
        if mesh.faces.len() > MOST_FACES {
            return Err(CageError::TooFine);
        }
        mesh = mesh.refined(&mut names);
    }
    let around = mesh.around(&mesh.ways());
    Ok((0..cage.points.len())
        .map(|k| mesh.limit(&around, k))
        .collect())
}

/// How far the point has to go for the skin at it to go by one: 1 at a corner,
/// more the more the points beside it hold it back.
pub fn pull(cage: &Cage, point: usize) -> Result<f64, CageError> {
    let mut moved = cage.clone();
    let place = moved.points.get_mut(point).ok_or(CageError::BadValue)?;
    // Every rule is linear: a step of any length tells it.
    *place += DVec3::X;
    let by = on_skin(&moved)?[point].x - on_skin(cage)?[point].x;
    if by > 1e-6 {
        Ok(1.0 / by)
    } else {
        Err(CageError::NotThrough)
    }
}

/// The cage whose skin goes through the points of `cage`. Not every cage has
/// one: a box of six faces whose eight points move by turns in and out keeps
/// the same skin, so it cannot follow such a change.
pub fn through_points(cage: &Cage) -> Result<Cage, CageError> {
    cage.check()?;
    let mut out = cage.clone();
    let size = (cage.points.iter())
        .map(|p| p.distance(cage.points[0]))
        .fold(0.0, f64::max);
    for _ in 0..ROUNDS {
        let mut worst: f64 = 0.0;
        let skin = places(&out)?;
        for ((p, is), wanted) in out.points.iter_mut().zip(skin).zip(&cage.points) {
            let off = *wanted - is;
            *p += off * SHARE;
            worst = worst.max(off.length());
        }
        if !worst.is_finite() {
            break;
        }
        if worst <= NEAR * size {
            return Ok(out);
        }
    }
    Err(CageError::NotThrough)
}
