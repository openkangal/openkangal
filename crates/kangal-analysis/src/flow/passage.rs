// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a passage ends at a face the user points at: a flat face stands for
//! all of its holes, the wall of a passage for its one end in a flat face.

use super::{opening, RoomError};
use kangal_flow::Opening;
use kangal_geom::brep::{CoEdge, EdgeId, FaceId, Solid};

/// The hole `edge` runs around, when it is the rim of one in a flat face.
fn hole_at(solid: &Solid, edge: EdgeId) -> Option<Vec<EdgeId>> {
    let flat = |f: &FaceId| solid.faces[*f].plane().is_some();
    let holes = |f: FaceId| solid.faces[f].loops.iter().skip(1);
    let rim = |l: &Vec<CoEdge>| l.iter().map(|c| c.edge).collect::<Vec<_>>();
    let all = solid.edge_faces(edge).into_iter().filter(flat);
    all.flat_map(holes).map(rim).find(|l| l.contains(&edge))
}

/// The rims of the passages `face` stands for, each as its edges.
fn rims(solid: &Solid, face: FaceId) -> Result<Vec<Vec<EdgeId>>, RoomError> {
    let own = solid.faces.get(face).ok_or(RoomError::NoOpening(face))?;
    if own.plane().is_some() && own.loops.len() > 1 {
        return super::holes(solid, face);
    }
    let edges = own.loops.iter().flatten().map(|c| c.edge);
    let mut found: Vec<Vec<EdgeId>> = edges.filter_map(|e| hole_at(solid, e)).collect();
    for rim in &mut found {
        rim.sort_unstable();
    }
    found.sort();
    found.dedup();
    match found.len() {
        0 => Err(RoomError::NoOpening(face)),
        1 => Ok(found),
        _ => Err(RoomError::TwoEnds(face)),
    }
}

/// The plane that closes the passages `face` stands for, under number `id`.
pub fn passage(
    solid: &Solid,
    face: FaceId,
    id: u32,
    segments: usize,
) -> Result<Opening, RoomError> {
    let mut all = (rims(solid, face)?.iter())
        .map(|rim| opening(solid, rim, id, segments))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter();
    let mut first = all.next().ok_or(RoomError::NoOpening(face))?;
    first.rim.extend(all.flat_map(|o| o.rim));
    Ok(first)
}

/// The open area of `o`, m². One ring inside another is material.
pub(super) fn area(o: &Opening) -> f64 {
    let own = |ring: &Vec<glam::DVec3>| -> f64 {
        let turned = |i: usize| {
            let next = ring[(i + 1) % ring.len()];
            (ring[i] - o.through).cross(next - o.through)
        };
        0.5 * (0..ring.len())
            .map(turned)
            .sum::<glam::DVec3>()
            .dot(o.outward)
    };
    // A ring counts by how many others are around it.
    let around = |ring: &Vec<glam::DVec3>| {
        let others = o.rim.iter().filter(|r| !std::ptr::eq(*r, ring));
        others.filter(|r| holds(r, ring[0], o)).count()
    };
    (o.rim.iter())
        .map(|r| own(r).abs() * if around(r) % 2 == 0 { 1.0 } else { -1.0 })
        .sum()
}

/// Does `ring` go round `p`, both in the plane of `o`?
fn holds(ring: &[glam::DVec3], p: glam::DVec3, o: &Opening) -> bool {
    let (u, v) = o.outward.any_orthonormal_pair();
    let flat = |q: glam::DVec3| ((q - p).dot(u), (q - p).dot(v));
    let crossings = (0..ring.len()).filter(|i| {
        let (a, b) = (flat(ring[*i]), flat(ring[(i + 1) % ring.len()]));
        (a.1 > 0.0) != (b.1 > 0.0) && a.0 - a.1 * (b.0 - a.0) / (b.1 - a.1) > 0.0
    });
    crossings.count() % 2 == 1
}
