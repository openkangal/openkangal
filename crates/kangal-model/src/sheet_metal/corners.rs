// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet Corners in the core (docs/design/sheetmetal-steps.md): which free
//! corners a feature means, and what their faces are called.

use super::{kernel_failure, sheet_of, Sheet, SmCornerShape, SmCorners};
use crate::body::{Detail, Failure, Word};
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::sheet::{self as ks, Corner, CornerShape, SheetPart};
use std::collections::HashSet;

/// A corner of the sheet is this near to the edge that was picked for it, mm.
const NEAR: f64 = 1e-5;

/// One corner: an opening over bends has it in every wall that keeps the
/// opening.
struct Free {
    shares: Vec<Corner>,
    /// On the folded sheet, in the middle of the thickness.
    place: Option<DVec3>,
}

fn free(part: &SheetPart) -> Vec<Free> {
    let found = ks::free_corners(part);
    // Only a corner in a bend needs the flat pattern to be found.
    let flat = match found.iter().any(|c| c.cut.is_some()) {
        true => part.flat_pattern().ok(),
        false => None,
    };
    let mid = part.offset + 0.5 * part.params.thickness;
    let mut out: Vec<Free> = Vec::new();
    let mut known: Vec<(usize, glam::DVec2)> = Vec::new();
    for c in found {
        let own = part.walls[c.wall].plane.point(c.point, mid);
        let (Some(k), Some(flat)) = (c.cut, &flat) else {
            known.push((usize::MAX, c.point));
            out.push(Free {
                shares: vec![c],
                place: Some(own),
            });
            continue;
        };
        let tag = part.walls[c.wall].cuts[k].tag;
        let at = flat.walls[c.wall].apply(c.point);
        let same = |o: &(usize, glam::DVec2)| o.0 == tag && o.1.distance(at) < NEAR;
        if let Some(k) = known.iter().position(same) {
            out[k].shares.push(c);
            continue;
        }
        known.push((tag, at));
        out.push(Free {
            place: flat.to_folded(flat.plane.point(at, mid)),
            shares: vec![c],
        });
    }
    out
}

/// The place of the free corner that a picked edge runs through.
fn picked(before: &Sheet, all: &[Free], meet: &crate::naming::Meet) -> Option<usize> {
    let pieces = before.body.resolve_edge_pieces(meet).ok()?;
    let edges = pieces.iter().map(|e| &before.body.solid.edges[*e]);
    let middles: Vec<DVec3> = edges.map(|e| e.eval(0.5 * (e.t0 + e.t1))).collect();
    all.iter().position(|f| {
        let near = |p: DVec3| middles.iter().any(|m| m.distance(p) < NEAR);
        f.place.is_some_and(near)
    })
}

/// A number for the face of a corner that stays when other corners come or
/// go: of its wall or opening and of the edge before it.
fn element(part: &SheetPart, c: &Corner) -> ElementId {
    let place = match c.cut {
        Some(k) => 0x4000 + part.walls[c.wall].cuts[k].tag,
        None => c.wall,
    };
    let edge = match ks::corner_of(c.before) {
        Some(k) => 0x8000 + k,
        None => c.before,
    };
    ElementId((((place & 0x7fff) << 16) | (edge & 0xffff)) as u32)
}

pub(super) fn corners(before: &Sheet, id: FeatureId, x: &SmCorners) -> Result<Sheet, Failure> {
    let part = &before.part;
    let all = free(part);
    let mut held = Vec::new();
    for meet in &x.corners {
        match picked(before, &all, meet) {
            Some(k) => held.push(k),
            // An exception that is gone excepts nothing.
            None if x.all => {}
            None => return Err("err_sm_corner_lost".into()),
        }
    }
    let wanted = |(k, f): (usize, &Free)| {
        let c = &f.shares[0];
        let by_rule = match c.on_opening() {
            true => x.openings,
            false => x.hollow || !c.hollow,
        };
        match x.all {
            true => {
                let short = f
                    .shares
                    .iter()
                    .any(|c| c.room[0].min(c.room[1]) < x.skip_below);
                by_rule && !short && !held.contains(&k)
            }
            false => held.contains(&k),
        }
    };
    let chosen: Vec<&Free> = (all.iter().enumerate())
        .filter(|(k, f)| wanted((*k, *f)))
        .map(|(_, f)| f)
        .collect();
    if chosen.is_empty() {
        return Err(match !x.all && x.corners.is_empty() {
            true => "err_sm_corners_none".into(),
            false => "err_sm_corners_not_found".into(),
        });
    }
    let shape = match x.shape {
        SmCornerShape::Round => CornerShape::Round(x.size),
        SmCornerShape::Cut => CornerShape::Cut(x.size, x.second.unwrap_or(x.size)),
    };
    let mut names = before.names.clone();
    let mut list = Vec::new();
    let mut used: HashSet<ElementId> = HashSet::new();
    for f in chosen {
        let c = &f.shares[0];
        let mut number = element(part, c);
        while !used.insert(number) {
            number.0 = number.0.wrapping_add(1);
        }
        let name = FaceName::new(id, Role::Side, number, 0);
        let src = match c.cut {
            Some(k) => {
                let own = &mut names.cuts[part.walls[c.wall].cuts[k].tag];
                own.push(name);
                own.len() - 1
            }
            None => {
                names.edges.push(name);
                ks::CORNER_SRC + names.edges.len() - 1
            }
        };
        list.extend(f.shares.iter().map(|c| (*c, src)));
    }
    let made = ks::shape_corners(part, &list, shape, x.fit).map_err(kernel_failure)?;
    let mut sheet = sheet_of(made.part, names, id, made.solid);
    if made.smaller > 0 {
        let count = Word::Raw(made.smaller.to_string());
        sheet.note = Some(Failure {
            key: "warn_sm_corners_smaller",
            detail: Some(Detail(vec![count])),
        });
    }
    Ok(sheet)
}
