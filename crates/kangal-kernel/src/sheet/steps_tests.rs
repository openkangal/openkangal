// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners, copies, outlines, mirrored halves and openings drawn in the flat
//! (docs/design/sheetmetal-steps.md), against answers worked out by hand.

use super::tests::{base, bend, valid};
use super::*;
use crate::transform::Transform;
use std::f64::consts::FRAC_PI_2;

const FLAT: f64 = 95.541440282;

/// Legs of 50 and 50 outside, 60 wide; the free ends lie at flat 0 and at
/// the end of the pattern.
fn angle(t: f64) -> SheetPart {
    let p = SheetParams::new(t, 4.0);
    let plate = base(50.0, 60.0, &p, MaterialSide::Positive);
    let edge = EdgeRef { wall: 0, edge: 1 };
    bend(&plate.part, edge, 50.0, FRAC_PI_2, BendSide::Positive).part
}

fn circle(x: f64, y: f64, radius: f64) -> Vec<Region> {
    let center = DVec2::new(x, y);
    regions(&find_loops(&[Curve2::Circle { center, radius }], 1e-9))
}

fn polygon(points: &[(f64, f64)]) -> Vec<Region> {
    let points: Vec<DVec2> = points.iter().map(|p| DVec2::new(p.0, p.1)).collect();
    let src = (0..points.len()).collect();
    vec![Region {
        outer: Loop::polygon(points, src),
        holes: Vec::new(),
    }]
}

/// The area of the flat pattern; the folded sheet is checked too.
fn flat_area(part: &SheetPart) -> f64 {
    valid(&part.solid().unwrap());
    let flat = part.flat_pattern().unwrap();
    let holes = flat.region.holes.iter().map(|h| h.exact_area().abs());
    flat.region.outer.exact_area() - holes.sum::<f64>()
}

fn numbered(corners: Vec<Corner>) -> Vec<(Corner, usize)> {
    let own = |(k, c)| (c, CORNER_SRC + k);
    corners.into_iter().enumerate().map(own).collect()
}

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() < by, "{a} is not {b}");
}

#[test]
fn rounded_corners_and_a_hole_in_an_angle_piece() {
    let part = angle(2.0);
    near(part.flat_pattern().unwrap().extent().x, FLAT, 1e-8);
    let (part, _, _) = cutout(&part, &Plane::XY, &circle(15.0, 30.0, 4.0), 0).unwrap();
    let corners = free_corners(&part);
    assert_eq!(corners.len(), 4, "{corners:?}");
    assert!(corners.iter().all(|c| !c.hollow && !c.on_opening()));
    let made = shape_corners(&part, &numbered(corners), CornerShape::Round(3.0), false).unwrap();
    assert_eq!(made.smaller, 0);
    near(flat_area(&made.part), 5674.4953, 1e-3);
    // Nothing is left to round, and the bend still stands on its edge.
    assert!(free_corners(&made.part).is_empty());
    near(made.part.bends[0].length(), 60.0, 1e-9);
}

#[test]
fn a_corner_takes_what_its_angle_says() {
    let takes = |deg: f64| CornerShape::Round(3.0).takes(deg.to_radians())[0];
    near(takes(60.0), 5.196152, 1e-6);
    near(takes(90.0), 3.0, 1e-12);
    near(takes(120.0), 1.732051, 1e-6);
}

#[test]
fn two_corners_share_an_edge() {
    let p = SheetParams::new(1.0, 2.0);
    let height = 300f64.sqrt();
    let shape = polygon(&[(0.0, 0.0), (12.0, 0.0), (2.0, height), (0.0, height)]);
    let plate = plate(&Plane::XY, shape[0].clone(), &p, MaterialSide::Positive).unwrap();
    let low: Vec<Corner> = free_corners(&plate.part)
        .into_iter()
        .filter(|c| c.point.y < 1.0)
        .collect();
    assert_eq!(low.len(), 2);
    let round = |r, fit| shape_corners(&plate.part, &numbered(low.clone()), r, fit);
    // The largest is 12 / (cot 45 + cot 30) = 4.392305.
    assert!(round(CornerShape::Round(4.392), false).is_ok());
    assert!(round(CornerShape::Round(4.393), false).is_err());
    let fitted = round(CornerShape::Round(6.0), true).unwrap();
    assert_eq!(fitted.smaller, 2);
    valid(&fitted.solid);
    // A cut of 2 and 3: half of 2 * 3 * sin, for 90 and 60 degrees.
    let cut = round(CornerShape::Cut(2.0, 3.0), false).unwrap();
    let whole = plate.part.walls[0].region.outer.exact_area();
    let lost = 3.0 + 3.0 * 60f64.to_radians().sin();
    near(flat_area(&cut.part), whole - lost, 1e-9);
}

#[test]
fn the_corners_of_an_opening_are_told_apart() {
    let part = angle(2.0);
    let square = polygon(&[(10.0, 10.0), (20.0, 10.0), (20.0, 20.0), (10.0, 20.0)]);
    let (part, _, _) = cutout(&part, &Plane::XY, &square, 0).unwrap();
    let corners = free_corners(&part);
    let (opening, own): (Vec<Corner>, Vec<Corner>) =
        corners.into_iter().partition(|c| c.on_opening());
    assert_eq!((opening.len(), own.len()), (4, 4));
    assert!(opening.iter().all(|c| c.hollow));
    let made = shape_corners(&part, &numbered(opening), CornerShape::Round(1.0), false).unwrap();
    let left = 4.0 - std::f64::consts::PI;
    near(flat_area(&made.part), FLAT * 60.0 - 100.0 + left, 1e-6);
}

#[test]
fn an_opening_over_a_bend_keeps_one_outline_when_it_is_rounded() {
    let part = angle(2.0);
    let long = polygon(&[(30.0, 20.0), (60.0, 20.0), (60.0, 40.0), (30.0, 40.0)]);
    let (part, _, _) = cutout_over_bends(&part, &Plane::XY, &long, 0).unwrap();
    let mut corners = numbered(free_corners(&part));
    corners.retain(|c| c.0.cut.is_some());
    // Four corners, each kept by both walls.
    assert_eq!(corners.len(), 8);
    let made = shape_corners(&part, &corners, CornerShape::Round(2.0), false).unwrap();
    let left = 4.0 * (4.0 - std::f64::consts::PI);
    near(flat_area(&made.part), FLAT * 60.0 - 600.0 + left, 1e-6);
}

#[test]
fn copies_of_a_hole_find_their_wall_or_are_left_out() {
    let part = angle(2.0);
    let (part, _, _) = cutout(&part, &Plane::XY, &circle(10.0, 30.0, 3.0), 0).unwrap();
    let along = |x: f64, tag| CutCopy {
        motion: Transform::translation(DVec3::new(x, 0.0, 0.0)),
        tag,
    };
    // At 25, at the bend (its support ends at 44), at 80 on the other wall,
    // and past the end of the sheet.
    let copies = [
        along(15.0, 1),
        along(33.0, 2),
        along(70.0, 3),
        along(100.0, 4),
    ];
    let (part, _, left) = copy_cuts(&part, 0, &copies, false).unwrap();
    assert_eq!(left, [1, 3]);
    assert_eq!((part.walls[0].cuts.len(), part.walls[1].cuts.len()), (2, 1));
    let holes = 3.0 * 9.0 * std::f64::consts::PI;
    near(flat_area(&part), FLAT * 60.0 - holes, 1e-6);
}

#[test]
fn a_copy_turned_about_the_bend_lands_on_the_other_wall() {
    let part = angle(2.0);
    let (part, _, _) = cutout(&part, &Plane::XY, &circle(20.0, 30.0, 3.0), 0).unwrap();
    // The two legs are images in the plane through the edge of the angle.
    let half = DVec3::new(1.0, 0.0, 1.0).normalize();
    let plane = Plane {
        origin: DVec3::new(50.0, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::new(-half.x, 0.0, half.z),
    };
    let motion = Transform::mirror(&plane);
    let copy = CutCopy { motion, tag: 1 };
    let (part, _, left) = copy_cuts(&part, 0, &[copy], false).unwrap();
    assert!(left.is_empty());
    // 20 from its free end as the first one is.
    let flat = part.flat_pattern().unwrap();
    let mut at: Vec<f64> = (flat.region.holes.iter())
        .filter_map(|h| match h.kind {
            LoopKind::Circle { center, .. } => Some(center.x),
            LoopKind::Chain => None,
        })
        .collect();
    at.sort_by(f64::total_cmp);
    near(at[0], 20.0, 1e-9);
    near(at[1], FLAT - 20.0, 1e-8);
}

#[test]
fn a_wall_takes_the_outline_of_a_profile() {
    let part = angle(2.0);
    let plane = part.walls[1].plane;
    let taper = polygon(&[(0.0, 0.0), (44.0, 20.0), (44.0, 40.0), (0.0, 60.0)]);
    let (made, solid, w) = wall_outline(&part, &plane, &taper).unwrap();
    assert_eq!(w, 1);
    valid(&solid);
    near(flat_area(&made), (FLAT - 44.0) * 60.0 + 1760.0, 1e-6);
    // An outline that leaves the bend in the air is refused.
    let short = polygon(&[(0.0, 10.0), (44.0, 20.0), (44.0, 40.0), (0.0, 60.0)]);
    assert!(wall_outline(&part, &plane, &short).is_err());
}

#[test]
fn both_halves_of_a_mirrored_sheet() {
    let part = angle(2.0);
    let (part, _, _) = cutout(&part, &Plane::XY, &circle(15.0, 20.0, 4.0), 0).unwrap();
    let whole = valid(&part.solid().unwrap());
    let area = flat_area(&part);
    // Along the bend: one bend of 120.
    let side = Plane {
        origin: DVec3::new(0.0, 60.0, 0.0),
        x: DVec3::Z,
        y: DVec3::X,
    };
    let made = mirror_sheet(&part, &side, [1, 0, 0], 0).unwrap();
    assert_eq!((made.part.walls.len(), made.part.bends.len()), (2, 1));
    near(made.part.bends[0].length(), 120.0, 1e-9);
    near(valid(&made.solid), 2.0 * whole, 1e-6);
    near(flat_area(&made.part), 2.0 * area, 1e-6);
    // Across it: a channel with a bend on each side.
    let end = Plane {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
    };
    let made = mirror_sheet(&part, &end, [1, 0, 0], 0).unwrap();
    assert_eq!(
        (made.walls.as_slice(), made.bends.as_slice()),
        (&[1][..], &[0][..])
    );
    near(valid(&made.solid), 2.0 * whole, 1e-6);
    near(flat_area(&made.part), 2.0 * area, 1e-6);
    near(
        made.part.flat_pattern().unwrap().extent().x,
        2.0 * FLAT,
        1e-8,
    );
    // At a slant to the bend there is no such sheet.
    let slant = Plane {
        origin: DVec3::new(50.0, 60.0, 0.0),
        x: DVec3::new(1.0, 1.0, 0.0).normalize(),
        y: DVec3::Z,
    };
    assert!(mirror_sheet(&part, &slant, [1, 0, 0], 0).is_err());
}

#[test]
fn an_opening_drawn_in_the_flat_goes_with_its_wall_or_bend() {
    let (thin, thick) = (angle(2.0), angle(3.0));
    let cuts_at = |part: &SheetPart, home: &FlatHome, drawn: &[Region]| {
        let (part, solid) = cutout_in_flat(part, &Plane::XY, drawn, 0, home).unwrap();
        valid(&solid);
        let flat = part.flat_pattern().unwrap();
        match flat.region.holes[0].kind {
            LoopKind::Circle { center, .. } => center.x,
            LoopKind::Chain => f64::NAN,
        }
    };
    // 29 past the bend on the second wall.
    let drawn = circle(FLAT - 15.0, 30.0, 4.0);
    let home = flat_home(&thin, &Plane::XY, &drawn).unwrap();
    assert_eq!((home.wall, home.bend), (1, None));
    near(cuts_at(&thin, &home, &drawn), 80.541440282, 1e-8);
    let end = thick.flat_pattern().unwrap().extent().x;
    near(end, 93.963115, 1e-6);
    near(cuts_at(&thick, &home, &drawn), end - 43.0 + 29.0, 1e-8);
    // The middle of a bend stays its middle.
    let drawn = circle(44.0 + 0.5 * thin.bends[0].allowance(), 30.0, 2.0);
    let home = flat_home(&thin, &Plane::XY, &drawn).unwrap();
    near(home.bend.unwrap().1, 0.5, 1e-9);
    let middle = 43.0 + 0.5 * thick.bends[0].allowance();
    near(cuts_at(&thick, &home, &drawn), middle, 1e-8);
}
