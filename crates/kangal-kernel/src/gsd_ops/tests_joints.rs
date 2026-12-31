// SPDX-License-Identifier: AGPL-3.0-or-later
//! How faces meet, against values worked out by hand: sheets turned about a
//! common edge, a gap that opens like a wedge, a gap widest between two
//! readings, a ball on a tube, two rounds of different radius.

use super::joints::{connections, joints, Connection};
use crate::body::extrude_sheet;
use crate::brep::Solid;
use crate::geom::Plane;
use crate::profile::{Path, Seg};
use crate::transform::Transform;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// A sheet over one curve of the xy plane, 30 mm along `dir`.
fn wall(a: (f64, f64), b: (f64, f64), seg: Seg, dir: DVec3) -> Solid {
    let path = Path {
        points: vec![DVec2::new(a.0, a.1), DVec2::new(b.0, b.1)],
        segs: vec![seg],
        src: vec![0],
        closed: false,
    };
    extrude_sheet(&Plane::XY, &[path], dir, 0.0, 30.0)
        .unwrap()
        .0
}

fn up() -> Solid {
    wall((0.0, 0.0), (100.0, 0.0), Seg::Line, DVec3::Z)
}

/// The connection along the edge both sheets have in the xy plane.
fn at_the_foot(a: &Solid, b: &Solid, reach: f64) -> Connection {
    let mut found = connections(a, Some(b), reach, 24);
    let flat = |s: &Solid, e: usize| {
        let edge = &s.edges[e];
        edge.eval(edge.t0).z.abs() < 1e-9 && edge.eval(edge.t1).z.abs() < 1e-9
    };
    found.retain(|c| flat(a, c.edges[0]) && flat(b, c.edges[1]));
    assert_eq!(found.len(), 1);
    found.remove(0)
}

#[test]
fn a_sheet_turned_about_an_edge_reads_by_how_much() {
    let first = up();
    for degrees in [0.0, 1.0, 90.0, 180.0] {
        let turn = f64::to_radians(degrees);
        // 0: straight on downwards; half a turn: back up on the first one. It
        // is turned as a whole: a quarter turn could not be drawn out of the
        // plane of its foot.
        let about = Transform::rotation(DVec3::ZERO, DVec3::X, turn).unwrap();
        let down = wall((0.0, 0.0), (100.0, 0.0), Seg::Line, DVec3::NEG_Z);
        let mut second = down.transformed(&about);
        // Whichever side the sheet shows, it reads the same.
        for _ in 0..2 {
            let c = at_the_foot(&first, &second, 0.1);
            let (distance, angle, _) = c.worst();
            assert!(distance < 1e-9);
            assert!((angle - turn).abs() < 1e-9, "{degrees}: {angle}");
            assert_eq!(c.is_folded(), degrees == 180.0);
            assert!(c.open.is_empty());
            second.faces[0].invert();
        }
    }
}

#[test]
fn a_wedge_is_told_where_it_leaves_the_reach() {
    let first = up();
    let second = wall((0.0, 0.0), (100.0, 0.3), Seg::Line, DVec3::NEG_Z);
    let c = at_the_foot(&first, &second, 0.2);
    let sine = 0.3 / 100.0_f64.hypot(0.3);
    let (distance, angle, _) = c.worst();
    assert!((distance - 0.2).abs() < 1e-9, "{distance}");
    assert!(angle < 1e-9);
    // Its beginning is read, not only the middle of a piece.
    assert!(c.gaps().any(|g| g.at.length() < 1e-9));
    let [open] = c.open.as_slice() else {
        panic!("{:?}", c.open);
    };
    assert!((open.length - (100.0 - 0.2 / sine)).abs() < 1e-6);
    assert!((open.width() - 100.0 * sine).abs() < 1e-9);
    assert!((open.points[open.points.len() - 1].x - 100.0).abs() < 1e-9);
    // Wholly in reach nothing is open; the end is the widest place.
    let c = at_the_foot(&first, &second, 0.5);
    assert!(c.open.is_empty());
    assert!((c.worst().0 - 100.0 * sine).abs() < 1e-9);
}

/// A gap whose widest place lies between the readings, over a chord of 100
/// with a rise of 0.1.
#[test]
fn the_widest_place_is_closed_in_on() {
    let radius = (50.0 * 50.0 + 0.1 * 0.1) / 0.2;
    let bow = Seg::Arc {
        center: DVec2::new(50.0, 0.1 - radius),
        radius,
        ccw: true,
    };
    let second = wall((100.0, 0.0), (0.0, 0.0), bow, DVec3::NEG_Z);
    let c = at_the_foot(&up(), &second, 0.5);
    assert!((c.worst().0 - 0.1).abs() < 1e-9, "{}", c.worst().0);
}

/// A long edge with a shorter sheet at it: what lies past the end of the
/// shorter one is no open gap.
#[test]
fn a_shorter_neighbour_ends_without_a_gap() {
    let short = wall((0.0, 0.0), (30.0, 0.0), Seg::Line, DVec3::NEG_Z);
    let c = at_the_foot(&up(), &short, 0.1);
    assert!(c.open.is_empty(), "{:?}", c.open);
    let far = c.gaps().map(|g| g.at.x).fold(0.0, f64::max);
    assert!((far - 30.1).abs() < 1e-6, "{far}");
}

#[test]
fn a_ball_on_a_tube_and_two_rounds_jump_by_known_parts() {
    // The profile of a tube of radius 10 closed by half a ball, turned about
    // the y axis: 0.1 against 0 along it.
    let path = Path {
        points: vec![
            DVec2::new(10.0, -20.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(0.0, 10.0),
        ],
        segs: vec![
            Seg::Line,
            Seg::Arc {
                center: DVec2::ZERO,
                radius: 10.0,
                ccw: true,
            },
        ],
        src: vec![0, 1],
        closed: false,
    };
    let dome = crate::revolve::revolve_sheet(
        &Plane::XY,
        &[path],
        DVec2::ZERO,
        DVec2::Y,
        std::f64::consts::TAU,
    );
    let dome = dome.unwrap().0;
    let found = joints(&dome, 24);
    assert!(!found.is_empty());
    for c in &found {
        let (distance, angle, jump) = c.worst();
        assert!(distance < 1e-9 && angle < 1e-7, "{angle}");
        // Half a turn of the tube against another half has no jump.
        assert!(jump < 1e-6 || (jump - 1.0).abs() < 1e-6, "{jump}");
    }
    assert!(found.iter().any(|c| (c.worst().2 - 1.0).abs() < 1e-6));

    // Radius 10 runs on tangent into radius 20: half the bend.
    let path = Path {
        points: vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(-10.0, 30.0),
        ],
        segs: vec![
            Seg::Arc {
                center: DVec2::new(0.0, 10.0),
                radius: 10.0,
                ccw: true,
            },
            Seg::Arc {
                center: DVec2::new(-10.0, 10.0),
                radius: 20.0,
                ccw: true,
            },
        ],
        src: vec![0, 1],
        closed: false,
    };
    let mut skin = extrude_sheet(&Plane::XY, &[path], DVec3::Z, 0.0, 30.0)
        .unwrap()
        .0;
    for _ in 0..2 {
        let found = joints(&skin, 8);
        assert_eq!(found.len(), 1);
        let (_, angle, jump) = found[0].worst();
        assert!(angle < 1e-9 && (jump - 0.5).abs() < 1e-9, "{angle} {jump}");
        skin.faces[1].invert();
    }
}

/// The edges of a box turn by a right angle, none is folded.
#[test]
fn a_corner_is_no_fold() {
    let path = Path {
        points: vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(40.0, 0.0),
            DVec2::new(40.0, 40.0),
        ],
        segs: vec![Seg::Line, Seg::Line],
        src: vec![0, 1],
        closed: false,
    };
    let sheet = extrude_sheet(&Plane::XY, &[path], DVec3::Z, 0.0, 30.0)
        .unwrap()
        .0;
    let found = joints(&sheet, 8);
    assert_eq!(found.len(), 1);
    assert!((found[0].worst().1 - 0.5 * PI).abs() < 1e-9);
    assert!(!found[0].is_folded());
}
