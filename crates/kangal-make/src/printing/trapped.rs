// SPDX-License-Identifier: AGPL-3.0-or-later
//! Powder and resin that stays inside: closed voids, rooms whose opening is
//! too small, cups.

use super::grid::{Grid, Room};
use crate::finding::{Finding, Place, Rule, Weight};
use crate::part::Part;
use crate::shop::{PrintLimits, Unit};
use glam::DVec3;
use kangal_kernel::brep::FaceId;

pub fn check(part: &Part, limits: &PrintLimits, up: DVec3) -> Vec<Finding> {
    let mut found = Vec::new();
    // Filament leaves nothing in a void.
    if limits.escape <= 0.0 {
        return found;
    }
    let voids = voids(part);
    for (faces, volume) in &voids {
        let place = Place::faces(faces.clone(), part.middle(faces[0]));
        found.push(Finding::new(
            Rule::ClosedVoid,
            Weight::Cannot,
            place,
            [*volume, 0.0],
            Unit::Volume,
        ));
    }
    let Some(grid) = Grid::new(part, up, limits.escape) else {
        return found;
    };
    let in_void = |faces: &[FaceId]| voids.iter().any(|v| faces.iter().any(|f| v.0.contains(f)));
    for room in grid.shut_in(limits.escape) {
        let faces = around(part, &room);
        if in_void(&faces) {
            continue;
        }
        // In a part too large for a fine grid the opening may be there.
        let weight = match grid.tells(limits.escape) {
            true => Weight::Cannot,
            false => Weight::Note,
        };
        found.push(Finding::new(
            Rule::Trapped,
            weight,
            Place::faces(faces, room.at),
            [room.volume, 0.0],
            Unit::Volume,
        ));
    }
    if limits.cup > 0.0 {
        // Open upwards it lifts resin out of the bath as the part hangs;
        // open downwards it sucks on the floor of the bath.
        for room in [true, false]
            .into_iter()
            .flat_map(|w| grid.cups(w, limits.cup))
        {
            let faces = around(part, &room);
            if in_void(&faces) {
                continue;
            }
            found.push(Finding::new(
                Rule::Cup,
                Weight::Costly,
                Place::faces(faces, room.at),
                [room.volume, limits.cup],
                Unit::Volume,
            ));
        }
    }
    found
}

/// The closed voids: their faces and volume.
fn voids(part: &Part) -> Vec<(Vec<FaceId>, f64)> {
    let inner = part
        .solid
        .lumps
        .iter()
        .flat_map(|l| l.shells.iter().skip(1));
    inner
        .map(|s| {
            let faces = part.solid.shells[*s].faces.clone();
            let mesh = part.mesh.tris.iter();
            let own = mesh.filter(|t| faces.contains(&(t.face as usize)));
            let volume: f64 = own.map(|t| t.p[0].dot(t.p[1].cross(t.p[2])) / 6.0).sum();
            (faces, volume.abs())
        })
        .filter(|v| !v.0.is_empty())
        .collect()
}

/// The faces seen from inside a room.
fn around(part: &Part, room: &Room) -> Vec<FaceId> {
    let mut faces: Vec<FaceId> = Vec::new();
    for p in room.points.iter().chain([&room.at]) {
        for d in [DVec3::X, DVec3::Y, DVec3::Z] {
            let hits = [part.hit(*p, d), part.hit(*p, -d)];
            faces.extend(hits.into_iter().flatten().map(|h| h.1));
        }
    }
    faces.sort_unstable();
    faces.dedup();
    faces
}
