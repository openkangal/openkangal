// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet metal (docs/design/manufacturability.md, "Sheet metal"), read from
//! the records of walls and bends a sheet part is made of.

pub mod bend_rows;
mod bending;
mod fold;
pub mod press;
pub mod search;
pub mod springback;
mod stamps;
mod through;

pub use bending::{air_force, bends, ratio_of_strain, Basis, Bent, Metal};

use crate::finding::{sorted, Change, Finding, Place, Rule, Weight};
use crate::shop::{Limit, Shop, Unit};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{FaceId, Solid};
use kangal_kernel::sheet::{BendRecord, SheetError, SheetFace, SheetPart, Wall};
use kangal_kernel::surface::Surface;

/// Lengths that agree so well are equal, mm.
const SAME: f64 = 1e-4;

/// What cutting and bending the sheet takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    /// The outline and all cuts, mm.
    pub cut: f64,
    /// Closed outlines: each is pierced once.
    pub outlines: usize,
    pub bends: usize,
    /// The box of the flat pattern; `None` when it overlaps itself.
    pub blank: Option<DVec2>,
}

#[derive(Clone, Debug)]
pub struct Sheeted {
    pub findings: Vec<Finding>,
    pub work: Work,
    pub bends: Vec<Bent>,
    /// The order the press can make them in.
    pub course: press::Course,
    /// What the least bend radius rests on.
    pub basis: Basis,
}

/// Faces of the folded part that another tool made and that the record of the
/// sheet does not know: the flat pattern, this check and the price are without
/// them.
pub fn left_out(solid: &Solid, faces: Vec<FaceId>) -> Finding {
    let at = faces.first().map_or(DVec3::ZERO, |f| on(solid, *f));
    let place = Place::faces(faces, at);
    Finding::new(
        Rule::NotInFlat,
        Weight::Costly,
        place,
        [1.0, 0.0],
        Unit::Count,
    )
}

/// `solid`: the folded part, whose faces the findings name.
pub fn check(sheet: &SheetPart, solid: &Solid, shop: &Shop, metal: &Metal) -> Sheeted {
    check_with(sheet, solid, shop, metal, None)
}

/// The same with the order of its strokes that somebody chose: it is the one
/// told when the press can make it.
pub fn check_with(
    sheet: &SheetPart,
    solid: &Solid,
    shop: &Shop,
    metal: &Metal,
    chosen: Option<&[usize]>,
) -> Sheeted {
    let (least, basis) = metal.least(shop);
    let mut found = Vec::new();
    for (i, b) in sheet.bends.iter().enumerate() {
        found.extend(radius(sheet, solid, least, b));
        found.extend(holes_at_bend(sheet, solid, shop, i));
        found.extend(flange(sheet, solid, shop, b));
        found.extend(relief(sheet, solid, b));
    }
    for (w, wall) in sheet.walls.iter().enumerate() {
        for (n, ring) in rings(wall).iter().enumerate() {
            found.extend(hole(sheet, solid, shop, [w, n], ring));
        }
    }
    found.extend(stamps::check(sheet, solid, shop));
    let mut work = Work {
        bends: sheet.bends.len(),
        ..Work::default()
    };
    // Without a flat pattern each bend is a stroke of its own.
    let mut strokes = bend_rows::Together::single(sheet);
    match sheet.flat_pattern() {
        Ok(flat) => {
            strokes = bend_rows::Strokes::of(&flat).all;
            let lines = std::iter::once(&flat.region.outer).chain(&flat.region.holes);
            for l in lines {
                work.cut += length(&l.outline());
                work.outlines += 1;
            }
            work.blank = Some(flat.extent());
            for slit in stamps::slits(sheet) {
                work.cut += slit[0].distance(slit[1]);
                work.outlines += 1;
            }
        }
        Err(SheetError::FlatOverlap) => {
            let faces = overlapping(sheet, solid);
            let at = faces.first().map_or(DVec3::ZERO, |f| on(solid, *f));
            found.push(Finding::new(
                Rule::FlatOverlap,
                Weight::Cannot,
                Place::faces(faces, at),
                [1.0, 0.0],
                Unit::Count,
            ));
        }
        // The sheet itself cannot be unfolded: its own tools say why.
        Err(_) => {}
    }
    if work.blank.is_none() {
        // Each wall by itself, so that a cost can still be given.
        for wall in &sheet.walls {
            work.cut += length(&wall.region.outer.outline());
            work.outlines += 1;
            for ring in rings(wall) {
                work.cut += length(&ring);
                work.outlines += 1;
            }
        }
    }
    let mut bends = bends(sheet, shop, metal);
    let over = over(&bends);
    let look = |order| press::course(sheet, &strokes, shop, &over, order);
    let chosen = chosen.map(|o| look(Some(o)));
    let course = chosen
        .filter(|c| !c.order.is_empty())
        .unwrap_or_else(|| look(None));
    for (step, (stroke, punch)) in course.order.iter().enumerate() {
        for bend in &strokes[*stroke].bends {
            (bends[*bend].step, bends[*bend].punch) = (Some(step + 1), Some(*punch));
        }
    }
    found.extend(press::findings(sheet, &course, |bend, wall| {
        let mut place = bend_place(sheet, solid, &sheet.bends[bend]);
        place.faces.extend(wall_faces(sheet, solid, wall));
        place
    }));
    Sheeted {
        findings: sorted(super::machining::together(found)),
        work,
        bends,
        course,
        basis,
    }
}

/// Of each bend, how far the press turns it over its angle.
fn over(bends: &[Bent]) -> Vec<f64> {
    let one = |b: &Bent| b.press.map_or(1.0, |to| to / b.angle);
    bends.iter().map(one).collect()
}

/// The holes and cutouts of a wall in its own plane.
fn rings(wall: &Wall) -> Vec<Vec<DVec2>> {
    let holes = wall.region.holes.iter().map(|h| h.outline());
    holes
        .chain(wall.cuts.iter().map(|c| c.region.outer.outline()))
        .collect()
}

fn length(ring: &[DVec2]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(|(a, b)| a.distance(*b)).sum()
}

/// The distance of `p` from the piece `a`-`b`.
fn from_line(p: DVec2, [a, b]: [DVec2; 2]) -> f64 {
    let d = b - a;
    let t = (p - a).dot(d) / d.length_squared().max(f64::MIN_POSITIVE);
    p.distance(a + d * t.clamp(0.0, 1.0))
}

/// The least distance of two outlines.
fn between(ring: &[DVec2], line: [DVec2; 2]) -> f64 {
    let mut least = ring
        .iter()
        .map(|p| from_line(*p, line))
        .fold(f64::INFINITY, f64::min);
    for end in line {
        least = least.min(outline_distance(ring, end));
    }
    least
}

/// The extent of a ring across its narrowest direction met.
fn across(ring: &[DVec2]) -> f64 {
    let width = |k: usize| {
        let d = DVec2::from_angle(std::f64::consts::PI * k as f64 / 36.0);
        let ends = ring.iter().map(|p| p.dot(d));
        let [lo, hi] = ends.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], x| {
            [lo.min(x), hi.max(x)]
        });
        hi - lo
    };
    (0..36).map(width).fold(f64::INFINITY, f64::min)
}

/// A point of a face, near its first edge's middle.
fn on(solid: &Solid, face: FaceId) -> DVec3 {
    let first = solid.faces[face].loops.first().and_then(|l| l.first());
    first.map_or(DVec3::ZERO, |c| {
        let e = &solid.edges[c.edge];
        e.eval(0.5 * (e.t0 + e.t1))
    })
}

/// The round faces of a bend.
fn bend_faces(solid: &Solid, b: &BendRecord) -> Vec<FaceId> {
    let radii = [b.radius, b.radius + b.thickness];
    let own = |s: &Surface| match s {
        Surface::Cylinder(c) => {
            let off = (c.frame.origin - b.axis_origin).cross(b.axis_dir).length();
            off < SAME
                && c.frame.z.cross(b.axis_dir).length() < 1e-6
                && radii.iter().any(|r| (r - c.radius).abs() < SAME)
        }
        _ => false,
    };
    let faces = solid.faces.iter().enumerate();
    faces
        .filter(|(_, f)| own(&f.surface))
        .map(|(i, _)| i)
        .collect()
}

fn bend_place(sheet: &SheetPart, solid: &Solid, b: &BendRecord) -> Place {
    let plane = &sheet.walls[b.parent].plane;
    let middle = 0.5 * (b.edge_points[0] + b.edge_points[1]);
    Place::faces(bend_faces(solid, b), plane.point(middle, sheet.offset))
}

/// The faces of hole `n` of [`rings`] in wall `w`: square to the wall, with
/// a side on the outline of the hole.
fn hole_faces(sheet: &SheetPart, solid: &Solid, [w, n]: [usize; 2]) -> Vec<FaceId> {
    let plane = &sheet.walls[w].plane;
    let ring = &rings(&sheet.walls[w])[n];
    let band = sheet.offset - SAME..=sheet.offset + sheet.params.thickness + SAME;
    // How far the outline of a round hole cuts its corners.
    let near = SAME + 2e-3 * across(ring);
    let own = |f: &FaceId| {
        let face = &solid.faces[*f];
        let p = on(solid, *f);
        let square = face.normal(face.surface.project(p)).dot(plane.normal());
        let height = (p - plane.origin).dot(plane.normal());
        square.abs() < 1e-6
            && band.contains(&height)
            && outline_distance(ring, plane.project(p)) < near
    };
    (0..solid.faces.len()).filter(own).collect()
}

fn outline_distance(ring: &[DVec2], p: DVec2) -> f64 {
    let sides = ring.iter().zip(ring.iter().cycle().skip(1));
    sides
        .map(|(a, b)| from_line(p, [*a, *b]))
        .fold(f64::INFINITY, f64::min)
}

/// The faces of a wall seen from above and below.
fn wall_faces(sheet: &SheetPart, solid: &Solid, w: usize) -> Vec<FaceId> {
    let cap = |f: &FaceId| {
        let record = sheet.planar_face_record(solid, *f);
        matches!(record, Some(SheetFace::Cap { wall, .. }) if wall == w)
    };
    (0..solid.faces.len()).filter(cap).collect()
}

/// `ratio`: the least radius over the thickness.
fn radius(sheet: &SheetPart, solid: &Solid, ratio: f64, b: &BendRecord) -> Option<Finding> {
    let least = ratio * b.thickness;
    (b.radius < least - SAME).then(|| {
        let place = bend_place(sheet, solid, b);
        let tight = Finding::new(
            Rule::BendRadius,
            Weight::Cannot,
            place,
            [b.radius, least],
            Unit::Length,
        );
        tight.with(Change::Bend { radius: least })
    })
}

/// Holes in the two walls of a bend that it pulls out of shape.
fn holes_at_bend(sheet: &SheetPart, solid: &Solid, shop: &Shop, i: usize) -> Vec<Finding> {
    let b = &sheet.bends[i];
    let t = b.thickness;
    let least = shop.get(Limit::SheetHoleBend) * t + b.radius;
    let child = &sheet.walls[b.child];
    let ends = child.region.outer.points.len();
    let far = [b.child_edge, (b.child_edge + 1) % ends].map(|k| child.region.outer.points[k]);
    let mut found = Vec::new();
    for (w, line) in [(b.parent, b.edge_points), (b.child, far)] {
        let wall = &sheet.walls[w];
        for (n, ring) in rings(wall).iter().enumerate() {
            // An opening over the bend is meant to be there.
            let cut = n.checked_sub(wall.region.holes.len());
            if cut.is_some_and(|c| b.cuts.contains(&wall.cuts[c].tag)) {
                continue;
            }
            // From the start of the bend, where the wall ends, a hole is by
            // so much nearer than from the inside of the other wall.
            let away = between(ring, line) + b.radius;
            if away < least - SAME {
                let place = Place::faces(
                    hole_faces(sheet, solid, [w, n]),
                    wall.plane.point(ring[0], sheet.offset),
                );
                found.push(Finding::new(
                    Rule::HoleAtBend,
                    Weight::Cannot,
                    place,
                    [away, least],
                    Unit::Length,
                ));
            }
        }
    }
    found
}

/// Size of a hole and its distance from the free edges of its wall.
fn hole(
    sheet: &SheetPart,
    solid: &Solid,
    shop: &Shop,
    [w, n]: [usize; 2],
    ring: &[DVec2],
) -> Vec<Finding> {
    let t = sheet.params.thickness;
    let wall = &sheet.walls[w];
    let place = || {
        let faces = hole_faces(sheet, solid, [w, n]);
        Place::faces(faces, wall.plane.point(ring[0], sheet.offset))
    };
    let mut found = Vec::new();
    let least = shop.get(Limit::SheetHole) * t;
    let width = across(ring);
    if width < least - SAME {
        let small = [width, least];
        let small = Finding::new(
            Rule::SmallHole,
            Weight::Cannot,
            place(),
            small,
            Unit::Length,
        );
        let faces = small.place.faces.clone();
        found.push(small.with(Change::Diameter {
            faces,
            diameter: least,
        }));
    }
    let least = shop.get(Limit::SheetHoleEdge) * t;
    let bent = |e: usize| {
        let parent = |b: &BendRecord| b.parent == w && b.edge == e;
        let child = |b: &BendRecord| b.child == w && b.child_edge == e;
        sheet.bends.iter().any(|b| parent(b) || child(b))
    };
    let outer = wall.region.outer.outline();
    let edges = wall.region.outer.points.len();
    // An outline with rounds has more points than edges; the bends stand on
    // straight ones, whose ends are points of both.
    let points = &wall.region.outer.points;
    let on_bend = |a: DVec2, b: DVec2| {
        (0..edges).filter(|e| bent(*e)).any(|e| {
            let line = [points[e], points[(e + 1) % edges]];
            from_line(a, line) < SAME && from_line(b, line) < SAME
        })
    };
    let sides = outer.iter().zip(outer.iter().cycle().skip(1));
    let free = sides.filter(|(a, b)| !on_bend(**a, **b));
    let away = free
        .map(|(a, b)| between(ring, [*a, *b]))
        .fold(f64::INFINITY, f64::min);
    if away < least - SAME {
        found.push(Finding::new(
            Rule::HoleAtEdge,
            Weight::Costly,
            place(),
            [away, least],
            Unit::Length,
        ));
    }
    found
}

/// A wall too short to lie on the die.
fn flange(sheet: &SheetPart, solid: &Solid, shop: &Shop, b: &BendRecord) -> Option<Finding> {
    // Nothing straight follows a rolled one.
    if sheet.is_bare(b.child) || sheet.is_bare(b.parent) {
        return None;
    }
    let child = &sheet.walls[b.child];
    let points = &child.region.outer.points;
    let count = points.len();
    let line = [points[b.child_edge], points[(b.child_edge + 1) % count]];
    let along = (line[1] - line[0]).normalize_or_zero();
    let off = |p: &DVec2| (*p - line[0]).perp_dot(along).abs();
    let outline = child.region.outer.outline();
    let straight = outline.iter().map(off).fold(0.0, f64::max);
    // A guide's flange is measured from the outside of the other wall.
    let height = straight + b.setback();
    let least = shop.get(Limit::SheetFlange) * b.thickness;
    (height < least - SAME).then(|| {
        let faces = wall_faces(sheet, solid, b.child);
        let at = child.plane.point(0.5 * (line[0] + line[1]), sheet.offset);
        Finding::new(
            Rule::ShortFlange,
            Weight::Cannot,
            Place::faces(faces, at),
            [height, least],
            Unit::Length,
        )
    })
}

/// A bend that ends within the edge of its wall, with the sheet going on
/// beside it: it tears there without a relief.
fn relief(sheet: &SheetPart, solid: &Solid, b: &BendRecord) -> Option<Finding> {
    let wall = &sheet.walls[b.parent];
    let outline = wall.region.outer.outline();
    let along = (b.edge_points[1] - b.edge_points[0]).normalize_or_zero();
    // The bend turns out of the wall on the right of its edge.
    let out = DVec2::new(along.y, -along.x);
    let step = 0.25 * b.thickness;
    let torn = [(b.edge_points[0], -along), (b.edge_points[1], along)]
        .into_iter()
        .find(|(p, d)| {
            // Just past the end and just outside the edge there is sheet.
            kangal_kernel::profile::contains(&outline, *p + (*d + out) * step)
        })?;
    let place = Place {
        at: wall.plane.point(torn.0, sheet.offset),
        ..bend_place(sheet, solid, b)
    };
    let values = [0.0, b.thickness];
    let rule = Rule::NoRelief;
    Some(Finding::new(
        rule,
        Weight::Cannot,
        place,
        values,
        Unit::Length,
    ))
}

/// The refusal of the flat pattern does not say which walls lie on each other:
/// all that are bent up are shown.
fn overlapping(sheet: &SheetPart, solid: &Solid) -> Vec<FaceId> {
    let bent = sheet.bends.iter().map(|b| b.child);
    let mut walls: Vec<usize> = bent.collect();
    walls.sort_unstable();
    walls.dedup();
    let faces = walls.into_iter().flat_map(|w| wall_faces(sheet, solid, w));
    faces.collect()
}
