// SPDX-License-Identifier: AGPL-3.0-or-later
//! Split against reference values measured for the same cuts
//! (docs/design/cutting-tools.md).

use crate::body::planar_sheet;
use crate::boolean::split::*;
use crate::boolean::Operand;
use crate::brep::BodyKind;
use crate::brep::Solid;
use crate::check::check_solid;
use crate::curve::Curve;
use crate::curve::Line;
use crate::geom::Frame;
use crate::geom::Plane;
use crate::measure::sheet_properties;
use crate::primitive::make_box;
use crate::profile::Loop;
use crate::profile::Region;
use crate::tess::tessellate;
use crate::DVec2;
use crate::DVec3;

fn pad() -> Solid {
    make_box(&Frame::WORLD, 40.0, 20.0, 10.0).unwrap()
}

fn volume(s: &Solid) -> f64 {
    tessellate(s).volume()
}

fn plate() -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let rect = vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(40.0, 0.0),
        DVec2::new(40.0, 20.0),
        DVec2::new(0.0, 20.0),
    ];
    let region = Region {
        outer: Loop::polygon(rect, vec![0, 1, 2, 3]),
        holes: Vec::new(),
    };
    planar_sheet(&plane, &[region]).unwrap()
}

#[test]
fn a_pad_split_by_a_plane_keeps_either_side() {
    let body = pad();
    let cutter = plane_cutter(DVec3::new(15.0, 0.0, 0.0), DVec3::X, &body).unwrap();
    let front = split(&body, &cutter, Keep::Front).unwrap();
    let back = split(&body, &cutter, Keep::Back).unwrap();
    // Reference: 5000 and 3000 (positive side and the other).
    assert!((volume(&front.body) - 5000.0).abs() < 1e-6);
    assert!((volume(&back.body) - 3000.0).abs() < 1e-6);
    check_solid(&front.body).unwrap();
    // The closing face comes from the cutter.
    assert!(front
        .history
        .faces
        .iter()
        .any(|o| o.source.operand == Operand::B));
}

#[test]
fn a_second_split_by_another_plane_cuts_the_first() {
    let body = pad();
    let x = plane_cutter(DVec3::new(15.0, 0.0, 0.0), DVec3::X, &body).unwrap();
    let first = split(&body, &x, Keep::Front).unwrap().body;
    let y = plane_cutter(DVec3::new(0.0, 5.0, 0.0), -DVec3::Y, &first).unwrap();
    let second = split(&first, &y, Keep::Front).unwrap().body;
    // Reference: 1250 (x > 15, y < 5).
    assert!((volume(&second) - 1250.0).abs() < 1e-6);
}

#[test]
fn a_cutter_that_misses_the_body_is_refused() {
    let body = pad();
    let cutter = plane_cutter(DVec3::new(100.0, 0.0, 0.0), DVec3::X, &body).unwrap();
    assert_eq!(
        split(&body, &cutter, Keep::Front).unwrap_err(),
        SplitError::NoIntersection
    );
}

#[test]
fn a_sheet_split_by_a_plane_keeps_the_area_of_its_side() {
    let sheet = plate();
    let cutter = plane_cutter(DVec3::new(15.0, 0.0, 0.0), DVec3::X, &sheet).unwrap();
    let front = split(&sheet, &cutter, Keep::Front).unwrap().body;
    let back = split(&sheet, &cutter, Keep::Back).unwrap().body;
    assert_eq!(front.kind(), Some(BodyKind::Sheet));
    assert!((sheet_properties(&front).unwrap().area - 500.0).abs() < 1e-6);
    assert!((sheet_properties(&back).unwrap().area - 300.0).abs() < 1e-6);
}

#[test]
fn the_side_of_a_point_follows_the_cutter_normal() {
    let body = pad();
    let cutter = plane_cutter(DVec3::new(15.0, 0.0, 0.0), DVec3::X, &body).unwrap();
    assert_eq!(
        side_of(&cutter, DVec3::new(20.0, 3.0, 3.0)),
        Some(Keep::Front)
    );
    assert_eq!(
        side_of(&cutter, DVec3::new(10.0, 3.0, 3.0)),
        Some(Keep::Back)
    );
    assert_eq!(side_of(&cutter, DVec3::new(15.0, 3.0, 3.0)), None);
}

#[test]
fn a_wire_split_by_a_plane_keeps_the_piece_on_its_side() {
    let line = Curve::Line(Line {
        origin: DVec3::new(0.0, 30.0, 0.0),
        dir: DVec3::X,
    });
    let wire = crate::body::wire(&[(line, [0.0, 40.0])]).unwrap();
    let cutter = plane_cutter(DVec3::new(10.0, 0.0, 0.0), DVec3::X, &wire).unwrap();
    let back = split_wire(&wire, &cutter, Keep::Back).unwrap();
    assert_eq!(back.len(), 1);
    // The cut lies on a sample of `wireframe::runs`, which then ends the
    // piece on the band round the cutter: within the linear tolerance.
    let near = |a: f64, b: f64| (a - b).abs() <= 2.0 * crate::tol::LINEAR;
    assert!(near(back[0].1[1] - back[0].1[0], 10.0), "{back:?}");
    let front = split_wire(&wire, &cutter, Keep::Front).unwrap();
    assert!(near(front[0].1[1] - front[0].1[0], 30.0), "{front:?}");
}

/// A bottle of one sheet (bottom disc, wall R30 up to y = 80, cone to the apex
/// at y = 110) cut by a neck tube R10 from y = 90 up: the cut is the circle R10
/// at y = 100. The bottom lies far from the cut, where the neck's cylinder
/// carried on would put its middle inside the neck: it takes the side of the
/// wall it hangs on.
#[test]
fn a_face_far_from_the_cut_takes_the_side_of_what_it_hangs_on() {
    use crate::profile::{find_paths, Curve2};
    use crate::revolve::revolve_sheet;
    use std::f64::consts::{PI, TAU};
    let v = DVec2::new;
    let line = |a, b| Curve2::Line { a, b };
    let turn = |curves: &[Curve2]| {
        let paths = find_paths(curves, 1e-9).unwrap();
        revolve_sheet(&Plane::XY, &paths, DVec2::ZERO, DVec2::Y, TAU)
            .unwrap()
            .0
    };
    let bottle = turn(&[
        line(v(0.0, 0.0), v(30.0, 0.0)),
        line(v(30.0, 0.0), v(30.0, 80.0)),
        line(v(30.0, 80.0), v(0.0, 110.0)),
    ]);
    let neck = turn(&[line(v(10.0, 90.0), v(10.0, 130.0))]);
    let area = |k| {
        let cut = split(&bottle, &neck, k).unwrap().body;
        sheet_properties(&cut).unwrap().area
    };
    let mut got = [area(Keep::Front), area(Keep::Back)];
    got.sort_by(f64::total_cmp);
    let s2 = 2f64.sqrt();
    let tip = PI * 10.0 * 10.0 * s2;
    let rest = 900.0 * PI + 2.0 * PI * 30.0 * 80.0 + PI * 40.0 * 20.0 * s2;
    assert!((got[0] - tip).abs() < 1e-6 * tip, "{} != {tip}", got[0]);
    assert!((got[1] - rest).abs() < 1e-6 * rest, "{} != {rest}", got[1]);
}

#[test]
fn a_refused_input_is_said_in_words() {
    let said = SplitError::InvalidInput {
        operand: crate::boolean::Operand::A,
        defects: vec![crate::check::Defect::Empty],
    }
    .to_string();
    assert_eq!(
        said,
        "the first body cannot be used: there is nothing in it"
    );
}
