// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets between sheets that bound no solid.

use super::*;
use crate::bspline::{coons, BsplineCurve, Interpolation};
use crate::check::check_sheet;
use crate::fillet::general::foot;
use crate::fillet::LawKind;
use crate::gsd_ops::{support_normal, CutAlongError};
use crate::gsd_surface::grid_sheet;
use crate::measure::face_properties;
use glam::DVec2;
use std::f64::consts::PI;

/// The rectangle from `a` along `u` and `v`; it looks along `u × v`.
fn flat(a: [f64; 3], u: [f64; 3], v: [f64; 3]) -> Solid {
    let [a, u, v] = [a, u, v].map(DVec3::from_array);
    let line = |p: DVec3, q: DVec3| BsplineCurve::line_segment(p, q, 0.0, 1.0).unwrap();
    let sides = [
        line(a, a + u),
        line(a + v, a + u + v),
        line(a, a + v),
        line(a + u, a + u + v),
    ];
    let patch = coons(&sides[0], &sides[1], &sides[2], &sides[3]).unwrap();
    grid_sheet(&[vec![patch]], false, false).unwrap()
}

fn area(s: &Solid) -> f64 {
    (0..s.faces.len())
        .map(|f| face_properties(s, f).unwrap().area)
        .sum()
}

fn side(sheet: &Solid, behind: bool) -> SheetSide<'_> {
    SheetSide {
        sheet,
        face: 0,
        behind,
    }
}

fn spec(radius: f64) -> FaceFillet {
    FaceFillet {
        radius,
        shape: SectionShape::Circular,
    }
}

/// Along both contacts the round lies on the sheet and is tangent to it.
fn meets(f: &SheetFillet, sheets: [&Solid; 2]) {
    check_sheet(&f.round).unwrap();
    for (row, sheet) in f.contacts.iter().zip(sheets) {
        let c = &row.curves[0];
        let [a, b] = c.domain();
        for k in 0..=40 {
            let p = c.eval(a + (b - a) * k as f64 / 40.0);
            let (n, d, ..) = support_normal(sheet, p).unwrap();
            let (m, e, ..) = support_normal(&f.round, p).unwrap();
            assert!(d < 2.0 * tol::LINEAR && e < 2.0 * tol::LINEAR, "{d} {e}");
            assert!(n.cross(m).length() < 1e-4, "{}", n.cross(m).length());
        }
    }
}

/// Floor and wall cross: four corners, the wanted one by the sides.
#[test]
fn every_corner_of_two_crossing_planes_is_rounded() {
    let floor = flat([0.0; 3], [40.0, 0.0, 0.0], [0.0, 30.0, 0.0]);
    let wall = flat([0.0, 12.0, -10.0], [40.0, 0.0, 0.0], [0.0, 0.0, 25.0]);
    let r = 4.0;
    // The floor looks up, the wall towards -y.
    for (below, beyond) in [(false, false), (false, true), (true, false), (true, true)] {
        let sides = [side(&floor, below), side(&wall, beyond)];
        let f = fillet_surfaces(sides, &spec(r), true).unwrap();
        meets(&f, [&floor, &wall]);
        let round = 0.5 * PI * r * 40.0;
        assert!((area(&f.round) - round).abs() < 1e-4 * round);
        let joined = f.joined.as_ref().unwrap();
        assert_eq!(joined.faces.len(), 3);
        for from in [
            SheetFace::Round(0),
            SheetFace::Sheet { side: 0, face: 0 },
            SheetFace::Sheet { side: 1, face: 0 },
        ] {
            assert!(f.faces.contains(&from), "{:?}", f.faces);
        }
        let deep = if beyond { 30.0 - 12.0 } else { 12.0 } - r;
        let high = if below { 10.0 } else { 15.0 } - r;
        let whole = round + 40.0 * (deep + high);
        assert!((area(joined) - whole).abs() < 1e-4 * whole);
    }
}

/// Neither touches the other: the ball reaches over the gap.
#[test]
fn two_planes_apart_are_bridged() {
    let floor = flat([0.0, 3.0, 0.0], [40.0, 0.0, 0.0], [0.0, 30.0, 0.0]);
    // It looks towards +y.
    let wall = flat([0.0, 0.0, 3.0], [0.0, 0.0, 25.0], [40.0, 0.0, 0.0]);
    let sides = [side(&floor, false), side(&wall, false)];
    let f = fillet_surfaces(sides, &spec(5.0), true).unwrap();
    meets(&f, [&floor, &wall]);
    let whole = 0.5 * PI * 5.0 * 40.0 + 40.0 * (28.0 + 23.0);
    assert!((area(f.joined.as_ref().unwrap()) - whole).abs() < 1e-4 * whole);
    // Smaller than the gap: it cannot touch both.
    let refused = fillet_surfaces(sides, &spec(2.0), true);
    assert!(matches!(refused, Err(SheetFilletError::Ball(_))));
}

#[test]
fn a_waved_floor_and_a_bent_wall_are_rounded() {
    let through = |at: &dyn Fn(f64) -> DVec3| {
        let points: Vec<DVec3> = (0..=8).map(|k| at(f64::from(k) / 8.0)).collect();
        BsplineCurve::interpolate(&points, &Interpolation::default()).unwrap()
    };
    let patch = |at: &dyn Fn(f64, f64) -> DVec3| {
        let sides = [
            through(&|t| at(t, 0.0)),
            through(&|t| at(t, 1.0)),
            through(&|t| at(0.0, t)),
            through(&|t| at(1.0, t)),
        ];
        let p = coons(&sides[0], &sides[1], &sides[2], &sides[3]).unwrap();
        grid_sheet(&[vec![p]], false, false).unwrap()
    };
    let floor = patch(&|u, v| {
        let (x, y) = (60.0 * u, 50.0 * v);
        DVec3::new(x, y, 1.5 * (0.1 * x).sin() + 1e-3 * (y - 25.0).powi(2))
    });
    // It stands inside the floor's ends and looks towards -y.
    let wall = patch(&|u, v| {
        let (x, z) = (70.0 * u - 5.0, 40.0 * v - 10.0);
        DVec3::new(x, 25.0 + 3.0 * (0.05 * x).sin() + 0.1 * z, z)
    });
    let sides = [side(&floor, false), side(&wall, false)];
    let f = fillet_surfaces(sides, &spec(5.0), false).unwrap();
    meets(&f, [&floor, &wall]);
    assert!(f.joined.is_none());
    // The wall goes on past the floor's ends: the round's edge ends in it.
    match fillet_surfaces(sides, &spec(5.0), true) {
        Err(SheetFilletError::Cut { side: 1, error }) => {
            assert_eq!(error, CutAlongError::EndsInside);
        }
        other => panic!("{other:?}"),
    }
}

/// A closed round: a tube standing on a plane.
#[test]
fn a_tube_on_a_plane_is_rounded_all_the_way() {
    let floor = flat([-30.0, -30.0, 0.0], [60.0, 0.0, 0.0], [0.0, 60.0, 0.0]);
    let rod = crate::testing::cyl([0.0, 0.0, -10.0], 10.0, 40.0);
    let round = (0..rod.faces.len()).find(|&f| rod.faces[f].plane().is_none());
    let tube = crate::body::extract_faces(&rod, &[round.unwrap()]).unwrap();
    let tube = tube.sheet;
    let f = fillet_surfaces([side(&floor, false), side(&tube, false)], &spec(3.0), true).unwrap();
    meets(&f, [&floor, &tube]);
    let round = 2.0 * PI * 3.0 * (0.5 * PI * 13.0 - 3.0);
    assert!((area(&f.round) - round).abs() < 1e-4 * round);
    let joined = f.joined.unwrap();
    let whole = round + 3600.0 - PI * 169.0 + 20.0 * PI * 27.0;
    assert!((area(&joined) - whole).abs() < 1e-4 * whole);
}

fn asked(radius: f64) -> SheetRound {
    SheetRound {
        spec: spec(radius),
        ball: SheetBall::Even,
        ends: RoundEnds::Short,
        stops: Vec::new(),
        trim: [true; 2],
    }
}

/// A wall 30 high over the line 50 straight, a quarter turn of radius 20,
/// 30 straight, on the floor z = 0.
fn bent_wall() -> Solid {
    use crate::profile::{Path, Seg};
    let path = Path {
        points: vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(50.0, 0.0),
            DVec2::new(70.0, 20.0),
            DVec2::new(70.0, 50.0),
        ],
        segs: vec![
            Seg::Line,
            Seg::Arc {
                center: DVec2::new(50.0, 20.0),
                radius: 20.0,
                ccw: true,
            },
            Seg::Line,
        ],
        src: vec![0, 1, 2],
        closed: false,
    };
    let plane = crate::geom::Plane::XY;
    let made = crate::body::extrude_sheet(&plane, &[path], DVec3::Z, 0.0, 30.0);
    made.unwrap().0
}

/// The ball runs round the bend, outside and inside: rings of radius 25 and
/// 15 between straight rounds.
#[test]
fn a_round_follows_a_wall_of_three_faces() {
    let floor = flat([-20.0, -30.0, 0.0], [130.0, 0.0, 0.0], [0.0, 80.0, 0.0]);
    let wall = bent_wall();
    let inside = DVec3::new(50.0, 20.0, 5.0);
    let (p, n) = foot(&wall.faces[0], inside);
    let to_inside = n.dot(inside - p) > 0.0;
    for (hollow, whole) in [(false, 897.473760), (true, 852.643521)] {
        let sides = [side(&floor, false), side(&wall, hollow != to_inside)];
        let mut round = asked(5.0);
        round.trim = [false; 2];
        let f = fillet_surfaces_with(sides, &round).unwrap();
        assert_eq!(f.round.faces.len(), 3);
        meets(&f, [&floor, &wall]);
        let area = area(&f.round);
        assert!((area - whole).abs() < 1e-5 * whole, "{area} for {whole}");
    }
}

/// A corner of two planes, 100 long, the floor `more` longer at its end.
fn corner(more: f64) -> [Solid; 2] {
    [
        flat([0.0; 3], [100.0 + more, 0.0, 0.0], [0.0, 40.0, 0.0]),
        // It looks towards +y.
        flat([0.0; 3], [0.0, 0.0, 60.0], [100.0, 0.0, 0.0]),
    ]
}

#[test]
fn a_radius_grows_along_the_round() {
    let [floor, wall] = corner(0.0);
    let mut round = asked(5.0);
    round.ball = SheetBall::To(10.0, LawKind::Linear);
    let f = fillet_surfaces_with([side(&floor, false), side(&wall, false)], &round).unwrap();
    meets(&f, [&floor, &wall]);
    // The contacts part from the edge evenly, at one end 5 and at the other 10.
    let mut ends = f.contacts[0].curves[0].points().to_vec();
    ends.sort_by(|a, b| a.x.total_cmp(&b.x));
    let [a, b] = [ends[0].y, ends[ends.len() - 1].y];
    assert!((a.min(b) - 5.0).abs() < 1e-5 && (a.max(b) - 10.0).abs() < 1e-5);
    let row = &f.contacts[0].curves[0];
    let middle = row.closest(DVec3::new(50.0, 7.5, 0.0)).1;
    assert!((middle.y - 7.5).abs() < 1e-5);
}

#[test]
fn a_width_and_a_held_edge_give_the_radius() {
    let [floor, wall] = corner(0.0);
    let sides = [side(&floor, false), side(&wall, false)];
    let mut round = asked(1.0);
    round.ball = SheetBall::Width(8.0);
    let f = fillet_surfaces_with(sides, &round).unwrap();
    let r = 8.0 / 2f64.sqrt();
    let whole = 0.5 * PI * r * 100.0;
    assert!((area(&f.round) - whole).abs() < 1e-5 * whole);
    // The far edge of the floor, 40 from the corner; the wall is higher.
    let far = (0..floor.edges.len()).find(|&e| {
        let edge = &floor.edges[e];
        (edge.eval(edge.t0).y - 40.0).abs() + (edge.eval(edge.t1).y - 40.0).abs() < 1e-9
    });
    round.ball = SheetBall::Hold {
        side: 0,
        edges: vec![far.unwrap()],
    };
    round.trim = [false; 2];
    let f = fillet_surfaces_with(sides, &round).unwrap();
    let whole = 0.5 * PI * 40.0 * 100.0;
    assert!((area(&f.round) - whole).abs() < 1e-5 * whole);
}

#[test]
fn a_round_ends_short_long_or_at_a_stop() {
    let [floor, wall] = corner(20.0);
    let sides = [side(&floor, false), side(&wall, false)];
    let long = |round: &SheetRound| {
        let f = fillet_surfaces_with(sides, round).unwrap();
        area(&f.round) / (0.5 * PI * 5.0)
    };
    let mut round = asked(5.0);
    round.trim = [false, true];
    assert!((long(&round) - 100.0).abs() < 1e-3);
    round.ends = RoundEnds::Long;
    round.trim = [true, false];
    assert!((long(&round) - 120.0).abs() < 1e-3);
    round.trim = [false; 2];
    let stop = |x: f64| FilletLimit {
        at: LimitAt::Point(DVec3::new(x, 0.0, 0.0)),
        flip: false,
    };
    round.stops = vec![stop(30.0)];
    assert!((long(&round) - 90.0).abs() < 1e-3);
    round.stops[0].flip = true;
    assert!((long(&round) - 30.0).abs() < 1e-3);
    round.stops.push(stop(95.0));
    assert!((long(&round) - 65.0).abs() < 1e-3);
    round.stops = vec![stop(300.0)];
    let gone = fillet_surfaces_with(sides, &round);
    assert!(matches!(gone, Err(SheetFilletError::Stop(0))));
}
