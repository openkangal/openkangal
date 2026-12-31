// SPDX-License-Identifier: AGPL-3.0-or-later
//! An angle whose corner closes while it cools, and the tool that answers it.

use super::*;
use crate::body::extrude_sheet;
use crate::measure::sheet_properties;
use crate::profile::{find_paths, Curve2};
use glam::DVec2;

/// Growth of a carbon laminate along and through it, cooled by 160 K.
const HEAT: [f64; 2] = [2.72e-6 * -160.0, 60.1e-6 * -160.0];
/// The resin shrinks through the thickness.
const RESIN: [f64; 2] = [0.0, -0.005];

fn close(is: f64, wanted: f64, off: f64) {
    assert!((is - wanted).abs() <= off, "{is} is not {wanted}");
}

/// Two legs of 100 with a bend of radius 10 between them, 50 wide.
fn angle_part() -> Solid {
    let p = DVec2::new;
    let curves = [
        Curve2::Line {
            a: p(100.0, 0.0),
            b: p(0.0, 0.0),
        },
        // Around (0, 10), from its left to its foot.
        Curve2::Arc {
            center: p(0.0, 10.0),
            start: p(-10.0, 10.0),
            end: p(0.0, 0.0),
        },
        Curve2::Line {
            a: p(-10.0, 10.0),
            b: p(-10.0, 110.0),
        },
    ];
    let paths = find_paths(&curves, 1e-9).unwrap();
    extrude_sheet(&Plane::XY, &paths, DVec3::Z, 0.0, 50.0)
        .unwrap()
        .0
}

fn flat_faces(s: &Solid) -> Vec<FaceId> {
    let flat = |f: &FaceId| matches!(s.faces[*f].surface, Surface::Plane(_));
    (0..s.faces.len()).filter(flat).collect()
}

/// The angle between the normals of the two legs, degrees.
fn turn(s: &Solid) -> f64 {
    let [a, b] = flat_faces(s)[..] else {
        panic!("two legs");
    };
    let at = |f: FaceId| normal(s, f, s.edges[s.faces[f].loops[0][0].edge].eval(0.0));
    at(a).angle_between(at(b)).to_degrees()
}

fn radius(s: &Solid) -> f64 {
    let of = |f: &crate::brep::Face| match &f.surface {
        Surface::Cylinder(c) => Some(c.radius),
        _ => None,
    };
    s.faces.iter().find_map(of).unwrap()
}

#[test]
fn a_right_angle_closes_while_it_cools() {
    let s = angle_part();
    let held = flat_faces(&s)[0];
    let cooled = changed(&s, &Change::of(&[HEAT]), held).unwrap();
    close(turn(&cooled), 90.834295, 1e-6);
    let both = changed(&s, &Change::of(&[HEAT, RESIN]), held).unwrap();
    close(turn(&both), 91.290748, 1e-6);
}

#[test]
fn the_tool_gives_the_part_back() {
    let s = angle_part();
    let held = flat_faces(&s)[0];
    let change = Change::of(&[HEAT, RESIN]);
    let tool = changed(&s, &change.inverse(), held).unwrap();
    close(turn(&tool), 88.727501, 1e-6);
    close(radius(&tool), 10.147833, 1e-6);
    let own = sheet_properties(&tool).unwrap().area;
    let (leg, wide) = (100.043539, 50.0 * 1.00043539);
    let bend = 88.727501f64.to_radians() * 10.147833;
    close(own, (2.0 * leg + bend) * wide, 1e-2);
    let back = changed(&tool, &change, held).unwrap();
    close(turn(&back), 90.0, 1e-9);
    for (a, b) in back.vertices.iter().zip(&s.vertices) {
        close(a.distance(*b), 0.0, 1e-9);
    }
}

#[test]
fn a_leg_left_as_it_is_ends_beside() {
    let s = angle_part();
    let held = flat_faces(&s)[0];
    // The turn alone.
    let change = Change::of(&[HEAT, RESIN]);
    let alone = Change {
        along: 1.0,
        through: 1.0,
        ..change
    };
    let made = changed(&s, &alone, held).unwrap();
    // From where the free leg begins to its end, seen against the right one.
    let by = (turn(&made) - 90.0).to_radians();
    close(200.0 * (0.5 * by).sin(), 2.2527, 1e-4);
}

#[test]
fn a_measured_closing_takes_the_place_of_the_computed_one() {
    let s = angle_part();
    let held = flat_faces(&s)[0];
    let change = Change::of(&[HEAT]).measured(1.5f64.to_radians());
    close(turn(&changed(&s, &change, held).unwrap()), 91.5, 1e-9);
}

#[test]
fn sharp_corners_close_as_well_and_boxes_do_not() {
    let p = DVec2::new;
    let line = |a, b| Curve2::Line { a, b };
    let angle = [
        line(p(50.0, 0.0), p(0.0, 0.0)),
        line(p(0.0, 0.0), p(0.0, 50.0)),
    ];
    let sheet = |c: &[Curve2]| {
        let paths = find_paths(c, 1e-9).unwrap();
        extrude_sheet(&Plane::XY, &paths, DVec3::Z, 0.0, 20.0)
            .unwrap()
            .0
    };
    let change = Change::of(&[HEAT]);
    let made = changed(&sheet(&angle), &change, 0).unwrap();
    close(turn(&made), 90.834295, 1e-6);
    // Closed round: the last corner would have to open.
    let frame = [
        line(p(0.0, 0.0), p(50.0, 0.0)),
        line(p(50.0, 0.0), p(50.0, 50.0)),
        line(p(50.0, 50.0), p(0.0, 50.0)),
        line(p(0.0, 50.0), p(0.0, 0.0)),
    ];
    let made = changed(&sheet(&frame), &change, 0);
    assert!(
        matches!(made, Err(ClosingError::NotFree { .. })),
        "{made:?}"
    );
}
