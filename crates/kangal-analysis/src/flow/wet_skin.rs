// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of the skin of parts that move which the fluid touches, as it is drawn and not as
//! the cells have cut it (docs/design/flow-structure.md).
//!
//! In the corner between a piston and its bore the cells round the edge off, in every step in
//! another way. Read from the cells, what the piston sweeps would jump by some hundredths, and
//! the push by all that is needed to speed the fluid up by the jump. The triangles of the skin
//! only move.

use super::skins::{Rows, Skins};
use super::PER_MM;
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::{Mesh, Place, Walls};
use std::collections::HashMap;

/// So far before the skin it is looked whether fluid is there, over the size of a cell.
const BEFORE: f64 = 1e-3;
/// A piece of the same face in the mesh is no farther than so many cells.
const REACH: f64 = 2.0;

/// A triangle the fluid touches, in m.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wet {
    /// The cell at it.
    pub cell: u32,
    pub place: Place,
    pub at: DVec3,
    /// Out of the body, as long as the area.
    pub area: DVec3,
}

/// More of a skin than this has to be missing among the cells before its push counts as
/// wrong: bent faces are always cut a little shorter.
const MISSING: f64 = 0.1;

/// Which part of the skin the fluid touches the pieces of the cells lack, for the body that
/// lacks most. `whose`: the body of a place.
pub(super) fn missing(
    skin: &[Wet],
    mesh: &Mesh,
    whose: &dyn Fn(Place) -> Option<usize>,
    bodies: &[usize],
) -> f64 {
    // By the ways of the axes: a piece that rounds an edge off is shorter than the two sides it
    // stands for, but looks as far along each axis as both, and takes the same push.
    let size = |area: DVec3| area.abs().element_sum();
    let of = |body: usize| {
        let own = |p: Place| whose(p) == Some(body);
        let drawn: f64 = (skin.iter().filter(|w| own(w.place)))
            .map(|w| size(w.area))
            .sum();
        let cut: f64 = (mesh.bounds.iter().filter(|b| own(b.place)))
            .map(|b| size(b.area))
            .sum();
        if drawn > 0.0 {
            1.0 - cut / drawn
        } else {
            0.0
        }
    };
    bodies
        .iter()
        .map(|b| of(*b))
        .fold(0.0, kangal_field::larger)
}

/// Does a body lack too much of its skin for its push to be right?
pub(crate) fn lacks(part: f64) -> bool {
    part > MISSING
}

/// Why no motion that hangs on the push is computed then. `cell`: at the walls, m.
pub(crate) fn refused(part: f64, cell: f64) -> AnalysisError {
    AnalysisError::Condition(format!(
        "{:.0} % of the skin of a part that the flow moves is missing among the cells, so the push \
         on it, and with it the motion, would be wrong. This happens where a part slides along a \
         wall that stands or fills a passage, as a piston in its bore. Leave a gap of at least \
         three cells ({:.2} mm here) between the two, take smaller cells at the walls, or tell \
         the motion instead of letting the flow push",
        100.0 * part,
        3.0 * cell / PER_MM
    ))
}

/// What is told beside a motion that is known: the flow holds, the push does not.
pub(crate) fn doubt(part: f64) -> String {
    format!(
        "Do not use the push on a part that moves, nor its moment, its work and the force over \
         time: up to {:.0} % of its skin is missing among the cells where it runs along a wall \
         that stands. The flow elsewhere follows what it sweeps. Smaller cells at the walls \
         lessen it",
        100.0 * part
    )
}

/// Those of `bodies` on `skins`, which stand where `walls` and `mesh` have them; `cell`: the
/// size of the cells, m.
pub(super) fn wet_skin(
    (skins, rows): (&Skins, &Rows),
    walls: &dyn Walls,
    mesh: &Mesh,
    cell: f64,
    bodies: &[usize],
) -> Vec<Wet> {
    let reach = REACH * cell;
    let named = |p: DVec3| (p / reach).floor().to_array().map(|v| v as i64);
    let mut pieces: HashMap<(Place, [i64; 3]), Vec<usize>> = HashMap::new();
    for (i, b) in mesh.bounds.iter().enumerate() {
        if matches!(b.place, Place::Wall(_)) {
            let name = (b.place, named(mesh.bound_centre(b)));
            pieces.entry(name).or_default().push(i);
        }
    }
    // The cell of the nearest piece of the same face that looks the same way.
    let nearest = |place: Place, p: DVec3, area: DVec3| -> Option<u32> {
        let [x, y, z] = named(p);
        let mut best = (reach, None);
        for i in 0..27 {
            let name = [x + i % 3 - 1, y + i / 3 % 3 - 1, z + i / 9 - 1];
            for k in pieces.get(&(place, name)).into_iter().flatten() {
                let b = &mesh.bounds[*k];
                let away = mesh.bound_centre(b).distance(p);
                // The area of a piece leads out of the fluid.
                if b.area.dot(area) < 0.0 && away < best.0 {
                    best = (away, Some(b.cell));
                }
            }
        }
        best.1
    };
    let mut out = Vec::new();
    for body in bodies {
        let Some([_, [first, end]]) = skins.of_bodies.get(*body) else {
            continue;
        };
        let own = *first..*end;
        for (t, face) in (skins.triangles[own.clone()].iter()).zip(&skins.faces[own]) {
            let [a, b, c] = t.map(|n| skins.nodes[n as usize] * PER_MM);
            let area = 0.5 * (b - a).cross(c - a);
            let at = (a + b + c) / 3.0;
            let place = match rows.wall(*body, *face as usize) {
                Some(wall) if area != DVec3::ZERO => Place::Wall(wall),
                _ => continue,
            };
            let before = at + area.normalize() * (BEFORE * cell);
            if walls.nearest(before).distance <= 0.0 {
                continue;
            }
            if let Some(cell) = nearest(place, at, area) {
                out.push(Wet {
                    cell,
                    place,
                    at,
                    area,
                });
            }
        }
    }
    out
}
