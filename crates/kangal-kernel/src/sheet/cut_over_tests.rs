// SPDX-License-Identifier: AGPL-3.0-or-later
//! Openings across a bend (docs/design/sheetmetal-flanges.md).

use super::tests::{base, bend, valid};
use super::*;
use crate::bspline::BsplineCurve2;
use crate::geom::Plane;
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

const T: f64 = 2.0;
const R: f64 = 3.0;

/// 60 x 40, 2 thick, a wall 25 high at x = 60 with a bend of 3.
fn angle(turn: f64, side: BendSide) -> WallOnEdge {
    let p = SheetParams::new(T, R);
    let plate = base(60.0, 40.0, &p, MaterialSide::Positive);
    bend(&plate.part, EdgeRef { wall: 0, edge: 1 }, 25.0, turn, side)
}

fn circle(x: f64, y: f64, radius: f64) -> Vec<Region> {
    let center = DVec2::new(x, y);
    regions(&find_loops(&[Curve2::Circle { center, radius }], 1e-9))
}

fn polygon(points: &[(f64, f64)]) -> Vec<Region> {
    let points = points.iter().map(|p| DVec2::new(p.0, p.1)).collect();
    vec![Region {
        outer: Loop::polygon(points, (0..4).collect()),
        holes: Vec::new(),
    }]
}

/// The volume an opening takes: its area times the thickness in the walls;
/// in a bend its turn and length between the two radii.
fn taken(part: &SheetPart, whole: f64) -> f64 {
    let strip = |b: &BendRecord| b.allowance() * b.length();
    let mut lost_in_bends = 0.0;
    let mut volume = 0.0;
    for (i, b) in part.bends.iter().enumerate() {
        let left: f64 = (part.bend_regions(i).unwrap().iter())
            .map(|r| r.outer.exact_area() - r.holes.iter().map(hole_area).sum::<f64>())
            .sum();
        let lost = strip(b) - left;
        lost_in_bends += lost;
        let (r0, r1) = (b.radius, b.radius + b.thickness);
        volume += lost / b.neutral_radius() * (r1 * r1 - r0 * r0) / 2.0;
    }
    volume + (whole - lost_in_bends) * T
}

fn hole_area(l: &Loop) -> f64 {
    l.exact_area().abs()
}

/// Cuts and checks: folded volume, flat area, and every corner of the folded
/// cut faces back on the outline drawn.
fn check(sheet: &WallOnEdge, cut: &[Region], area: f64) -> SheetPart {
    let before = valid(&sheet.solid);
    let flat_before = valid(&sheet.part.flat_pattern().unwrap().solid);
    let (part, solid, w) = cutout_over_bends(&sheet.part, &Plane::XY, cut, 7).unwrap();
    assert_eq!(w, 0);
    assert_eq!(solid.lumps.len(), 1);
    let gone = before - valid(&solid);
    let due = taken(&part, area);
    assert!((gone - due).abs() < 1e-4, "folded: {gone}, {due}");
    let flat = part.flat_pattern().unwrap();
    let gone = flat_before - valid(&flat.solid);
    assert!((gone - area * T).abs() < 1e-5, "flat: {gone}, {}", area * T);
    let own = flat.region.outer.exact_area() - flat.region.holes.iter().map(hole_area).sum::<f64>();
    assert!((flat_before - own * T - area * T).abs() < 1e-5);
    // The faces of the cut, in the walls and in the bend.
    // Held against the curves drawn, not against chords of them: those of the
    // free opening lie 0.024 off it.
    let near = |q: DVec2| cut_over::nearest_edge(&cut[0].outer, q).0;
    let mut faces = 0;
    for f in 0..solid.faces.len() {
        let known = part.planar_face_record(&solid, f);
        let round = matches!(&solid.faces[f].surface, Surface::Cylinder(c) if c.frame.z.x.abs() < 0.5
            && c.frame.z.z.abs() < 0.5);
        if round || matches!(known, Some(SheetFace::Cap { .. } | SheetFace::Side { .. })) {
            continue;
        }
        if !matches!(part.cut_face_record(&solid, f), Some(SheetFace::Cut { .. })) {
            continue;
        }
        faces += 1;
        for ce in solid.faces[f].loops.iter().flatten() {
            let e = &solid.edges[ce.edge];
            for t in [e.t0, 0.5 * (e.t0 + e.t1), e.t1] {
                let laid = flat.to_flat(e.eval(t)).expect("in the sheet");
                let off = near(laid.truncate());
                assert!(off < 1e-5, "face {f}: {laid} is {off} off");
                let back = flat.to_folded(laid).expect("and back");
                assert!(back.distance(e.eval(t)) < 1e-6);
            }
        }
    }
    // A circle wholly in the bend has two, one for each half.
    assert!(faces >= 2, "{faces} faces of the cut");
    part
}

#[test]
fn a_square_opening_goes_on_over_the_bend() {
    for side in [BendSide::Positive, BendSide::Negative] {
        let sheet = angle(FRAC_PI_2, side);
        let cut = polygon(&[(48.0, 10.0), (66.0, 10.0), (66.0, 25.0), (48.0, 25.0)]);
        check(&sheet, &cut, 18.0 * 15.0);
    }
}

#[test]
fn a_round_a_slanting_and_a_free_opening_go_on_over_the_bend() {
    let sheet = angle(1.2, BendSide::Positive);
    check(&sheet, &circle(58.0, 20.0, 9.0), PI * 81.0);
    // Wholly in the bend: smaller than its strip.
    let inside = sheet.part.bends[0].edge_points[0].x + 0.5 * sheet.bend.allowance();
    check(&sheet, &circle(inside, 20.0, 1.5), PI * 2.25);
    let slant = polygon(&[(46.0, 8.0), (72.0, 18.0), (70.0, 28.0), (50.0, 30.0)]);
    let area = slant[0].outer.exact_area();
    check(&sheet, &slant, area);
    let points: Vec<DVec2> = [
        (48.0, 12.0),
        (60.0, 9.0),
        (71.0, 21.0),
        (59.0, 30.0),
        (47.0, 24.0),
    ]
    .iter()
    .map(|p| DVec2::new(p.0, p.1))
    .collect();
    let ts: Vec<f64> = (0..=points.len()).map(|k| k as f64).collect();
    let curve = BsplineCurve2::interpolate_at(&points, &ts, 3, true).unwrap();
    let free = Region {
        outer: Loop {
            points: vec![curve.eval(0.0)],
            kind: LoopKind::Chain,
            src: vec![0],
            segs: vec![Seg::Spline {
                curve: Arc::new(curve),
                reversed: false,
            }],
        },
        holes: Vec::new(),
    };
    let area = free.outer.exact_area();
    check(&sheet, &[free], area);
}

#[test]
fn a_notch_open_at_the_side_and_a_wall_added_later() {
    let sheet = angle(FRAC_PI_2, BendSide::Positive);
    let notch = polygon(&[(50.0, -5.0), (64.0, -5.0), (64.0, 12.0), (50.0, 12.0)]);
    let part = check(&sheet, &notch, 14.0 * 12.0);
    // A wall on the far edge of the base finds the opening where it was.
    let more = bend(
        &part,
        EdgeRef { wall: 0, edge: 3 },
        15.0,
        FRAC_PI_2,
        BendSide::Positive,
    );
    valid(&more.solid);
    let flat = more.part.flat_pattern().unwrap();
    assert!(flat.record_at(DVec2::new(57.0, 6.0)).is_none());
    // The bend line stops at the opening.
    let lines = flat.fold_lines();
    let own: Vec<_> = lines.iter().filter(|l| l.0 == 0).collect();
    assert_eq!(own.len(), 1);
    assert!((own[0].1[0].distance(own[0].1[1]) - 28.0).abs() < 1e-9);
}

#[test]
fn an_opening_that_parts_the_sheet_is_refused() {
    let sheet = angle(FRAC_PI_2, BendSide::Positive);
    let through = polygon(&[(50.0, -5.0), (64.0, -5.0), (64.0, 45.0), (50.0, 45.0)]);
    let made = cutout_over_bends(&sheet.part, &Plane::XY, &through, 0);
    assert!(matches!(made, Err(SheetError::Refused(_))));
    let off = circle(200.0, 15.0, 4.0);
    assert!(cutout_over_bends(&sheet.part, &Plane::XY, &off, 0).is_err());
}
