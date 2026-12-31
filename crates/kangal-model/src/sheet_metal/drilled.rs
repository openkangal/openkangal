// SPDX-License-Identifier: AGPL-3.0-or-later
//! What other tools did to a finished sheet (docs/design/sheetmetal-core.md,
//! "Holes of other tools"; sheetmetal-steps.md, "Read back"): whichever
//! feature after the last sheet feature made it, a hole or another opening
//! square through a wall is a cut of that wall, and a round or a bevel on a
//! corner is one of the outline, so the flat pattern, the check and the price
//! know it. What cannot be read so is named
//! by [`not_in_flat`](super::not_in_flat).

use super::{is_step, last_sheet, Sheet};
use crate::body::Body;
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::naming::FaceName;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::curve::Curve;
use kangal_kernel::profile::{circle_points, contains, Loop, LoopKind, Region};
use kangal_kernel::sheet::{self as ks, Cut, SheetPart};
use kangal_kernel::surface::Surface;
use std::f64::consts::TAU;

/// Lengths that agree so well are one, mm.
const SAME: f64 = 1e-6;

/// The solid features of `body` after its last sheet feature.
pub(super) fn later(doc: &Document, built: &Build, body: FeatureId) -> Vec<FeatureId> {
    let Some(last) = last_sheet(doc, built, body) else {
        return Vec::new();
    };
    let members = doc.members(body);
    let after = members.iter().skip_while(|id| **id != last).skip(1);
    let counts = |id: &&FeatureId| {
        let f = doc.feature(**id);
        f.is_some_and(|f| !f.deactivated && f.kind.is_solid_feature() && !is_step(doc, &f.kind))
    };
    after.filter(counts).copied().collect()
}

/// A hollow face about an axis square to a wall: how far it reaches along
/// the axis, and its round edges there.
struct Round {
    face: usize,
    center: DVec2,
    reach: [f64; 2],
    rims: Vec<Rim>,
    /// A cylinder, not a cone.
    straight: bool,
}

/// A round edge square to the axis.
struct Rim {
    height: f64,
    radius: f64,
    /// How much of the full turn, 0 to 1.
    turn: f64,
}

/// The hole a set of coaxial faces makes through a wall.
struct Through {
    center: DVec2,
    radius: f64,
    /// Its narrowest cylinder. A wider head is not in the flat pattern.
    faces: Vec<usize>,
    /// What the cut in the flat is named after.
    name: FaceName,
}

/// Face `k` of `body` as a hollow round about an axis square to wall `w`.
fn round(part: &SheetPart, body: &Body, w: usize, k: usize) -> Option<Round> {
    let plane = &part.walls[w].plane;
    let normal = plane.normal();
    let face = &body.solid.faces[k];
    let (frame, straight) = match &face.surface {
        Surface::Cylinder(c) => (&c.frame, true),
        Surface::Cone(c) => (&c.frame, false),
        _ => return None,
    };
    if !face.reversed || frame.z.cross(normal).length() > 1e-9 {
        return None;
    }
    let height = |p: DVec3| (p - plane.origin).dot(normal);
    let mut reach = [f64::INFINITY, f64::NEG_INFINITY];
    let mut rims = Vec::new();
    for ce in face.loops.iter().flatten() {
        let e = &body.solid.edges[ce.edge];
        for p in [e.t0, e.t1].map(|t| e.eval(t)) {
            reach = [reach[0].min(height(p)), reach[1].max(height(p))];
        }
        match &e.curve {
            Curve::Line(_) => {}
            Curve::Circle(c) if c.normal().cross(normal).length() < 1e-9 => {
                rims.push(Rim {
                    height: height(c.center),
                    radius: c.radius,
                    turn: (e.t1 - e.t0) / TAU,
                });
            }
            // It runs into something slanted or round, a bend perhaps.
            _ => return None,
        }
    }
    Some(Round {
        face: k,
        center: plane.project(frame.origin),
        reach,
        rims,
        straight,
    })
}

/// The hole that `faces`, all about one axis, make through the thickness.
fn through(part: &SheetPart, body: &Body, faces: &[&Round]) -> Option<Through> {
    let (h0, h1) = (part.offset, part.offset + part.params.thickness);
    // One after the other from the bottom of the sheet to its top.
    let mut spans: Vec<[f64; 2]> = faces.iter().map(|r| r.reach).collect();
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut upto = spans[0][0];
    for [lo, hi] in &spans {
        if *lo > upto + SAME {
            return None;
        }
        upto = upto.max(*hi);
    }
    if spans[0][0] > h0 + SAME || upto < h1 - SAME {
        return None;
    }
    // What the sheet is cut to is the narrowest of them, a cylinder that goes
    // all the way round at both its ends.
    let all = faces.iter().flat_map(|r| &r.rims);
    let radius = all.map(|r| r.radius).fold(f64::INFINITY, f64::min);
    let narrow: Vec<&&Round> = faces
        .iter()
        .filter(|r| r.straight && r.rims.iter().all(|m| m.radius < radius + SAME))
        .collect();
    let first = narrow.first()?;
    let reach = narrow.iter().fold(first.reach, |a, r| {
        [a[0].min(r.reach[0]), a[1].max(r.reach[1])]
    });
    let round = |height: f64| {
        let rims = narrow.iter().flat_map(|r| &r.rims);
        let at = rims.filter(|m| (m.height - height).abs() < SAME);
        (at.map(|m| m.turn).sum::<f64>() - 1.0).abs() < 1e-6
    };
    if !reach.iter().all(|h| round(*h)) {
        return None;
    }
    Some(Through {
        center: first.center,
        radius,
        faces: narrow.iter().map(|r| r.face).collect(),
        name: FaceName {
            piece: 0,
            ..body.faces[first.face]
        },
    })
}

/// Does the hole lie in the wall, clear of its outline and its openings?
fn inside(part: &SheetPart, w: usize, hole: &Through) -> bool {
    let wall = &part.walls[w];
    let own = std::iter::once(&wall.region.outer).chain(&wall.region.holes);
    let rings: Vec<Vec<DVec2>> = own
        .chain(wall.cuts.iter().map(|c| &c.region.outer))
        .map(Loop::outline)
        .collect();
    let clear = |ring: &Vec<DVec2>| {
        let sides = ring.iter().zip(ring.iter().cycle().skip(1));
        sides.into_iter().all(|(a, b)| {
            let d = *b - *a;
            let t = (hole.center - *a).dot(d) / d.length_squared().max(f64::MIN_POSITIVE);
            hole.center.distance(*a + d * t.clamp(0.0, 1.0)) > hole.radius
        })
    };
    contains(&rings[0], hole.center)
        && rings[1..].iter().all(|r| !contains(r, hole.center))
        && rings.iter().all(clear)
}

/// Every hole the later features drilled square through a wall, with the
/// wall it goes through.
fn holes(part: &SheetPart, body: &Body, later: &[FeatureId]) -> Vec<(usize, Through)> {
    let own = |k: &usize| later.contains(&body.faces[*k].feature);
    let faces: Vec<usize> = (0..body.solid.faces.len()).filter(own).collect();
    let mut out = Vec::new();
    for w in 0..part.walls.len() {
        let mut left: Vec<Round> = faces
            .iter()
            .filter_map(|k| round(part, body, w, *k))
            .collect();
        let (h0, h1) = (part.offset, part.offset + part.params.thickness);
        left.retain(|r| r.reach[0] < h1 - SAME && r.reach[1] > h0 + SAME);
        while let Some(first) = left.first() {
            let center = first.center;
            let (same, rest): (Vec<Round>, Vec<Round>) = left
                .into_iter()
                .partition(|r| r.center.distance(center) < SAME);
            left = rest;
            let all: Vec<&Round> = same.iter().collect();
            let found = through(part, body, &all).filter(|h| inside(part, w, h));
            out.extend(found.map(|h| (w, h)));
        }
    }
    out
}

/// Takes what the later features of `body` did square through its walls into
/// its sheet: round holes, other openings, and corners they rounded or cut.
/// Returns the faces of the body that are in the sheet now.
pub(super) fn take_in(
    doc: &Document,
    built: &Build,
    body: FeatureId,
    sheet: &mut Sheet,
) -> Vec<usize> {
    let later = later(doc, built, body);
    let Some(solid) = built.body(body).filter(|_| !later.is_empty()) else {
        return Vec::new();
    };
    // The wall of a cone is its flat sheet, not a place where a hole can be.
    if sheet.part.formed.is_some() {
        return Vec::new();
    }
    let mut taken = Vec::new();
    for (w, hole) in holes(&sheet.part, &solid, &later) {
        let Through { center, radius, .. } = hole;
        let outer = Loop {
            points: circle_points(center, radius),
            kind: LoopKind::Circle { center, radius },
            src: vec![0],
            segs: Vec::new(),
        };
        sheet.part.walls[w].cuts.push(Cut {
            tag: sheet.names.cuts.len(),
            region: Region {
                outer,
                holes: Vec::new(),
            },
        });
        sheet.names.cuts.push(vec![hole.name]);
        taken.extend(hole.faces);
    }
    let own = |k: &usize| later.contains(&solid.faces[*k].feature);
    let mut left: Vec<usize> = (0..solid.solid.faces.len()).filter(own).collect();
    left.retain(|k| !taken.contains(k));
    let name = |k: usize| FaceName {
        piece: 0,
        ..solid.faces[k]
    };
    for w in 0..sheet.part.walls.len() {
        for (region, faces) in ks::square_openings(&sheet.part, w, &solid.solid, &left) {
            sheet.part.walls[w].cuts.push(Cut {
                tag: sheet.names.cuts.len(),
                region,
            });
            let names = faces.iter().map(|k| name(*k)).collect();
            sheet.names.cuts.push(names);
            left.retain(|k| !faces.contains(k));
            taken.extend(faces);
        }
    }
    for k in left {
        if corner(sheet, &solid.solid, k, name(k)).is_some() {
            taken.push(k);
        }
    }
    taken
}

/// Takes face `k` into the sheet if it is a rounded or cut corner.
fn corner(sheet: &mut Sheet, solid: &Solid, k: usize, name: FaceName) -> Option<()> {
    let part = &sheet.part;
    let (corner, shape) = ks::read_corner(part, solid, k)?;
    let tag = corner.cut.map(|c| part.walls[corner.wall].cuts[c].tag);
    // An opening over bends is kept by several walls: not read back.
    if tag.is_some_and(|t| part.bends.iter().any(|b| b.cuts.contains(&t))) {
        return None;
    }
    let src = match tag {
        Some(t) => sheet.names.cuts.get(t)?.len(),
        None => ks::CORNER_SRC + sheet.names.edges.len(),
    };
    let made = ks::shape_corners(part, &[(corner, src)], shape, false).ok()?;
    sheet.part = made.part;
    match tag {
        Some(t) => sheet.names.cuts[t].push(name),
        None => sheet.names.edges.push(name),
    }
    Some(())
}

/// The later features whose work is not all in the sheet: something of
/// theirs is neither an opening square through a wall nor a corner (a head of
/// a screw hole is none either), or leaves no face.
pub(super) fn left_out(
    doc: &Document,
    built: &Build,
    body: FeatureId,
    mut sheet: Sheet,
) -> Vec<FeatureId> {
    let later = later(doc, built, body);
    let Some(solid) = built.body(body).filter(|_| !later.is_empty()) else {
        return later;
    };
    let taken = take_in(doc, built, body, &mut sheet);
    let whole = |id: &FeatureId| {
        let mut own = (0..solid.faces.len()).filter(|k| solid.faces[*k].feature == *id);
        let any = own.clone().next().is_some();
        any && own.all(|k| taken.contains(&k))
    };
    later.into_iter().filter(|id| !whole(id)).collect()
}
