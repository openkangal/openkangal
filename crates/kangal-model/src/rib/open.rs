// SPDX-License-Identifier: AGPL-3.0-or-later
//! A hollow that stays open where the tube meets the body
//! (docs/design/tubes.md §4). The tube goes in as a full bar, then its hollow
//! is taken away, run on through the wall ahead of each end. So no face of the
//! hollow lies on another one while it is cut.

use super::{made, Part};
use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Hollow, Rib};
use crate::operations::BodyOf;
use glam::DVec3;
use kangal_kernel::boolean::{intersect, BooleanResult, Operation};
use kangal_kernel::brep::Solid;
use kangal_kernel::extents::faces_along;
use kangal_kernel::rib::extrude_placed;

/// A wall begins at the end when it is nearer than this (mm).
const TOUCHES: f64 = 1e-3;

/// The body `input` with the tube of `data` in it and its hollow open. `None`:
/// the hollow stays closed, or there is none; the tool goes in as it is.
pub fn joined(
    doc: &Document,
    built: &Build,
    data: &Rib,
    editing: Option<FeatureId>,
    input: &Body,
    body_of: BodyOf,
) -> Result<Option<Body>, Failure> {
    if data.more.hollow == Hollow::Closed {
        return Ok(None);
    }
    let make = |part, on| {
        made(
            doc,
            built,
            data,
            true,
            editing,
            Some(input),
            body_of,
            part,
            on,
        )
    };
    let Some(hollow) = make(Part::Hollow, [0.0; 2])? else {
        return Ok(None);
    };
    let full = make(Part::Filled, [0.0; 2])?.ok_or("err_rib_empty")?;
    let mut on = [0.0; 2];
    if !hollow.closed {
        let regions = &hollow.regions;
        for (k, place, way) in [
            (0, &hollow.swept.start, -hollow.swept.ends[0].1),
            (1, &hollow.swept.end, hollow.swept.ends[1].1),
        ] {
            let at = hollow.swept.ends[k].0;
            let (lo, hi) = body::room(&input.solid).ok_or("err_bool_result")?;
            let far = 2.0 * lo.distance(hi) + at.distance((lo + hi) / 2.0) + 10.0;
            let regions = &regions[k];
            let ahead =
                extrude_placed(&hollow.plane, regions, place, way, far).map_err(super::failure)?;
            let walls = walls(&ahead.solid, &input.solid, at, way)?;
            on[k] = reach(&walls, data.more.hollow, data.merge_ends)?;
        }
    }
    let cut = make(Part::Hollow, on)?.ok_or("err_rib_empty")?;
    let body = body::combine(doc, Operation::Unite, input, &full.body)?;
    let body = body.ok_or("err_bool_result")?;
    let open = body::combine(doc, Operation::Subtract, &body, &cut.body)?;
    Ok(Some(open.ok_or("err_bool_result")?))
}

/// From where to where along `way` from `at` the hollow `ahead` is in the
/// material of `body`, in their order.
fn walls(ahead: &Solid, body: &Solid, at: DVec3, way: DVec3) -> Result<Vec<[f64; 2]>, Failure> {
    let inside = match intersect(ahead, body).map_err(|_| "err_tube_open")? {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => return Ok(Vec::new()),
    };
    let from = at.dot(way);
    let mut out = Vec::new();
    for lump in &inside.lumps {
        let shells = lump.shells.iter();
        let faces: Vec<usize> = shells
            .flat_map(|&s| inside.shells[s].faces.iter().copied())
            .collect();
        let (spans, _) = faces_along(&inside, &faces, &[way]).ok_or("err_tube_open")?;
        out.push([spans[0][0] - from, spans[0][1] - from]);
    }
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    Ok(out)
}

/// How far the hollow runs on past the end of the tube: behind the walls it
/// opens, half way to the next one; into the air a little, so that no two ends
/// lie in one plane. `merged`: the tube itself was carried on to the first wall.
fn reach(walls: &[[f64; 2]], hollow: Hollow, merged: bool) -> Result<f64, Failure> {
    let opened = match hollow {
        Hollow::Through => walls.len(),
        _ => walls
            .iter()
            .take(1)
            .filter(|w| merged || w[0] <= TOUCHES)
            .count(),
    };
    let from = walls[..opened].iter().map(|w| w[1]).fold(0.0, f64::max);
    let next = walls.get(opened).map_or(f64::INFINITY, |w| w[0]);
    if next - from <= 2.0 * TOUCHES {
        // The next wall begins before this one ends, or right at it.
        return match opened {
            0 => Ok(0.0),
            _ => Err("err_tube_open".into()),
        };
    }
    Ok(from + (0.5 * (next - from)).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hollow_goes_through_the_first_wall_only() {
        let tank = [[10.0, 15.0], [95.0, 100.0]];
        assert_eq!(reach(&tank, Hollow::FirstWall, true).unwrap(), 16.0);
        assert_eq!(reach(&tank, Hollow::Through, true).unwrap(), 101.0);
        // Not carried on to the wall: it ends in the air before it.
        assert_eq!(reach(&tank, Hollow::FirstWall, false).unwrap(), 1.0);
        assert_eq!(reach(&[], Hollow::FirstWall, true).unwrap(), 1.0);
        let near = [[0.0, 5.0], [5.0, 9.0]];
        assert!(reach(&near, Hollow::FirstWall, true).is_err());
    }
}
