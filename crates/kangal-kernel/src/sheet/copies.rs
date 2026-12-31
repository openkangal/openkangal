// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copies of a cutout (docs/design/sheetmetal-steps.md, "Copies"): the
//! records of the cut again at other places, each on the wall it lies on in
//! the flat sheet.

use super::cut_over::{lay_out, map_region};
use super::cutout::{bend_reached, cuts_wall, map_to, target};
use super::flat::{map_cut, same_cut};
use super::{Cut, SheetError, SheetPart};
use crate::brep::Solid;
use crate::geom::Plane;
use crate::profile::{contains, Region};
use crate::tol::LINEAR;
use crate::transform::Transform;
use glam::DVec2;

/// Where a copy goes, and the tag of its cuts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutCopy {
    pub motion: Transform,
    pub tag: usize,
}

/// The cuts of tag `source`, each once with the wall it was found on.
fn sources(part: &SheetPart, source: usize) -> Vec<(usize, Cut)> {
    let isos = part.flat_maps();
    let mut flat: Vec<Cut> = Vec::new();
    let mut out = Vec::new();
    for (w, wall) in part.walls.iter().enumerate() {
        for c in wall.cuts.iter().filter(|c| c.tag == source) {
            let laid = map_cut(c, &isos[w]);
            if !flat.iter().any(|k| same_cut(k, &laid)) {
                flat.push(laid);
                out.push((w, c.clone()));
            }
        }
    }
    out
}

/// The middle of the cuts of tag `source`, on the sheet's middle: a wall and
/// the point in its plane coordinates.
pub fn cut_middle(part: &SheetPart, source: usize) -> Option<glam::DVec3> {
    let all = sources(part, source);
    let (w, _) = all.first()?;
    let own = all.iter().filter(|c| c.0 == *w);
    let points: Vec<DVec2> = own.flat_map(|c| c.1.region.outer.outline()).collect();
    let (lo, hi) = extent(&points);
    let height = part.offset + 0.5 * part.params.thickness;
    Some(part.walls[*w].plane.point(0.5 * (lo + hi), height))
}

fn extent(points: &[DVec2]) -> (DVec2, DVec2) {
    let start = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    let wider = |a: (DVec2, DVec2), p: &DVec2| (a.0.min(*p), a.1.max(*p));
    points.iter().fold(start, wider)
}

/// The cuts of tag `source` again at each of `copies`. With `over` they go on
/// over bends as the first one does; without it a copy that would reach a
/// bend is left out. The last list has the places in `copies` of those that
/// were left out, all or in part.
pub fn copy_cuts(
    part: &SheetPart,
    source: usize,
    copies: &[CutCopy],
    over: bool,
) -> Result<(SheetPart, Solid, Vec<usize>), SheetError> {
    part.validate()?;
    if over {
        part.flat_pattern()?;
    }
    let from = sources(part, source);
    if from.is_empty() {
        return Err(SheetError::Refused("the cutout to copy cuts nothing"));
    }
    let mut out = part.clone();
    let mut left = Vec::new();
    for (n, copy) in copies.iter().enumerate() {
        let mut whole = true;
        for (w, cut) in &from {
            whole &= laid(part, &mut out, *w, cut, copy, over);
        }
        if !whole {
            left.push(n);
        }
    }
    let solid = out.solid()?;
    if solid.lumps.len() > 1 {
        return Err(SheetError::Refused("the copies split the part in pieces"));
    }
    Ok((out, solid, left))
}

/// Puts one copy of `cut`, of wall `w` of `part`, into `out`; `false`: there
/// is no place for it.
fn laid(
    part: &SheetPart,
    out: &mut SheetPart,
    w: usize,
    cut: &Cut,
    copy: &CutCopy,
    over: bool,
) -> bool {
    let plane = part.walls[w].plane;
    let m = &copy.motion;
    let moved = Plane {
        origin: m.point(plane.origin),
        x: m.vector(plane.x),
        y: m.vector(plane.y),
    };
    let n = plane.normal();
    let in_plane = moved.normal().cross(n).length() < 1e-9
        && (moved.origin - plane.origin).dot(n).abs() < LINEAR;
    let home = match in_plane {
        true => w,
        false => {
            let own = std::slice::from_ref(&cut.region);
            let Ok(v) = target(part, &moved, own) else {
                return false;
            };
            // On that wall, not on one far above it.
            let to = &part.walls[v].plane;
            let slab = part.offset + 0.5 * part.params.thickness;
            let place = m.point(plane.point(DVec2::ZERO, slab));
            let off = (place - to.origin).dot(to.normal()) - slab;
            if off.abs() > LINEAR.max(1e-6) {
                return false;
            }
            v
        }
    };
    let to = &part.walls[home].plane;
    let region = Region {
        outer: map_to(&cut.region.outer, &moved, to),
        holes: (cut.region.holes.iter())
            .map(|h| map_to(h, &moved, to))
            .collect(),
    };
    if over {
        return lay_out(out, home, &region, copy.tag);
    }
    let isos = part.flat_maps();
    let (lo, hi) = extent(&region.outer.outline());
    let middle = isos[home].apply(0.5 * (lo + hi));
    let held = |v: &usize| {
        let outline = part.walls[*v].region.outer.outline();
        contains(&outline, isos[*v].invert(middle))
    };
    let Some(v) = (0..part.walls.len()).find(held) else {
        return false;
    };
    let region = map_region(&region, &isos[home].then(&isos[v].inverse()));
    let ring = region.outer.outline();
    if bend_reached(part, v, &ring) || !cuts_wall(&part.walls[v], &ring) {
        return false;
    }
    out.walls[v].cuts.push(Cut {
        tag: copy.tag,
        region,
    });
    true
}
