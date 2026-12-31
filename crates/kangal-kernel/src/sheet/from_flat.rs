// SPDX-License-Identifier: AGPL-3.0-or-later
//! Openings drawn in the flat sheet (docs/design/sheetmetal-steps.md, "Drawn
//! in the flat"). A profile on the plane of the first wall is read as lying
//! on the flat pattern. Its place is turned once into a home, a wall or a
//! place across a bend, and from there on it goes with that wall or bend when
//! the sheet before it changes.

use super::cut_over::{lay_out, map_region};
use super::cutout::map_to;
use super::flat::is_simple;
use super::{outward, FlatRecord, Iso2, SheetError, SheetPart};
use crate::brep::Solid;
use crate::geom::Plane;
use crate::profile::Region;
use crate::tol::ANGULAR;
use glam::DVec2;

/// Where something drawn in the flat belongs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatHome {
    /// The wall, or the support of the bend.
    pub wall: usize,
    /// The bend its middle lies in, and how far across: 0 at the support, 1
    /// at the other wall.
    pub bend: Option<(usize, f64)>,
    /// From flat coordinates to the plane coordinates of `wall`.
    pub map: Iso2,
}

fn drawn(part: &SheetPart, plane: &Plane, regions: &[Region]) -> Result<Vec<Region>, SheetError> {
    let flat = &part.wall(0)?.plane;
    if plane.normal().cross(flat.normal()).length() > ANGULAR.max(1e-7) {
        return Err(SheetError::Refused(
            "a profile in the flat sheet is drawn on the first wall or a plane parallel to it",
        ));
    }
    if regions.is_empty() {
        return Err(SheetError::NoProfile);
    }
    let laid = |r: &Region| Region {
        outer: map_to(&r.outer, plane, flat),
        holes: r.holes.iter().map(|h| map_to(h, plane, flat)).collect(),
    };
    let all: Vec<Region> = regions.iter().map(laid).collect();
    if !all.iter().all(|r| is_simple(&r.outer.outline())) {
        return Err(SheetError::Refused("the cutout profile crosses itself"));
    }
    Ok(all)
}

/// The middle of the first area.
fn middle(regions: &[Region]) -> DVec2 {
    let ring = regions.first().map(|r| r.outer.outline());
    let ring = ring.unwrap_or_default();
    let start = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    let (lo, hi) = (ring.iter()).fold(start, |a, p| (a.0.min(*p), a.1.max(*p)));
    0.5 * (lo + hi)
}

/// The home of a profile on `plane` that is drawn on the flat pattern of
/// `part`: what its middle lies in, else what a corner of it lies in.
pub fn flat_home(
    part: &SheetPart,
    plane: &Plane,
    regions: &[Region],
) -> Result<FlatHome, SheetError> {
    let flat = part.flat_pattern()?;
    let regions = drawn(part, plane, regions)?;
    let mid = middle(&regions);
    let corners = regions.iter().flat_map(|r| r.outer.outline());
    let found = std::iter::once(mid)
        .chain(corners)
        .find_map(|p| flat.record_at(p));
    let record = found.ok_or(SheetError::Refused(
        "the profile does not lie on the flat sheet",
    ))?;
    Ok(match record {
        FlatRecord::Wall(w) => FlatHome {
            wall: w,
            bend: None,
            map: flat.walls[w].inverse(),
        },
        FlatRecord::Bend(i) => {
            let map = flat.walls[part.bends[i].parent].inverse();
            FlatHome {
                wall: part.bends[i].parent,
                bend: Some((
                    i,
                    across(part, i, map.apply(mid)) / part.bends[i].allowance(),
                )),
                map,
            }
        }
    })
}

/// How far a point of the support lies past the start of bend `i`.
fn across(part: &SheetPart, i: usize, p: DVec2) -> f64 {
    let [pa, pb] = part.bends[i].edge_points;
    (p - pa).dot(outward(pa, pb))
}

/// Cuts `regions`, drawn on `plane` in the flat sheet, out of the walls and
/// bends they lie on, placed by their home.
pub fn cutout_in_flat(
    part: &SheetPart,
    plane: &Plane,
    regions: &[Region],
    tag: usize,
    home: &FlatHome,
) -> Result<(SheetPart, Solid), SheetError> {
    // Only a sheet that lies flat without overlap has one place for it.
    part.flat_pattern()?;
    let regions = drawn(part, plane, regions)?;
    part.wall(home.wall)?;
    let mut map = home.map;
    if let Some((i, share)) = home.bend {
        let b = part.bends.get(i).ok_or(SheetError::Refused(
            "the bend the profile was drawn on is gone",
        ))?;
        let [pa, pb] = b.edge_points;
        let at = across(part, i, map.apply(middle(&regions)));
        map.origin += outward(pa, pb) * (share * b.allowance() - at);
    }
    let mut out = part.clone();
    for region in &regions {
        if !lay_out(&mut out, home.wall, &map_region(region, &map), tag) {
            return Err(SheetError::Refused(
                "a part of the profile does not cut the sheet",
            ));
        }
    }
    let solid = out.solid()?;
    if solid.lumps.len() > 1 {
        return Err(SheetError::Refused("the cutout splits the part in pieces"));
    }
    Ok((out, solid))
}
