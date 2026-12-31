// SPDX-License-Identifier: AGPL-3.0-or-later
//! Extrapolation up to curved surfaces, against closed forms.

use super::*;
use crate::body::extrude_sheet;
use crate::check::{check_sheet, check_wire};
use crate::curve::{Curve, Line};
use crate::geom::Plane;
use crate::measure::sheet_properties;
use crate::profile::{Path, Seg};
use glam::{DVec2, DVec3};

fn sheet_of(plane: &Plane, points: [[f64; 2]; 2], seg: Seg, from: f64, to: f64) -> Solid {
    let path = Path {
        points: points.map(DVec2::from).to_vec(),
        segs: vec![seg],
        src: vec![0],
        closed: false,
    };
    let dir = plane.normal();
    extrude_sheet(plane, &[path], dir, from, to).unwrap().0
}

/// The upper half of a tube of radius 50 about the y axis, from y = -20 to
/// 20: over x at the height sqrt(2500 - x²).
fn vault() -> Solid {
    let zx = Plane {
        origin: DVec3::ZERO,
        x: DVec3::Z,
        y: DVec3::X,
    };
    let arc = Seg::Arc {
        center: DVec2::ZERO,
        radius: 50.0,
        ccw: true,
    };
    sheet_of(&zx, [[0.0, -50.0], [0.0, 50.0]], arc, -20.0, 20.0)
}

/// A wall on the xz plane, 60 long about the middle and 20 high.
fn low_wall() -> Solid {
    sheet_of(
        &Plane::XY,
        [[-30.0, 0.0], [30.0, 0.0]],
        Seg::Line,
        0.0,
        20.0,
    )
}

fn upper(sheet: &Solid) -> crate::brep::EdgeId {
    let height = |e: usize| {
        let edge = &sheet.edges[e];
        edge.eval(0.5 * (edge.t0 + edge.t1)).z
    };
    let free = sheet.free_edges();
    free.into_iter()
        .max_by(|&a, &b| height(a).total_cmp(&height(b)))
        .unwrap()
}

fn up_to(limit: &Solid) -> ExtrapolateSpec<'_> {
    ExtrapolateSpec {
        limit: Limit::UpToSheet(limit),
        continuity: Continuity::Tangent,
        bending: Bending::Even,
        extremities: Extremities::Tangent,
        assemble: true,
    }
}

#[test]
fn a_wall_goes_up_to_a_vault() {
    let (wall, vault) = (low_wall(), vault());
    let made = extrapolate_sheet(&wall, &[upper(&wall)], &up_to(&vault)).unwrap();
    check_sheet(&made.body).unwrap();
    assert_eq!(made.origins, [ExtOrigin::Input(0), ExtOrigin::Extension(0)]);
    // Under the arch from -30 to 30: x·h/2 + r²·asin(x/r)/2 on each side.
    let area = 2.0 * (0.5 * 30.0 * 40.0 + 0.5 * 2500.0 * (30.0f64 / 50.0).asin());
    let got = sheet_properties(&made.body).unwrap().area;
    assert!((got - area).abs() < 1e-5, "{got} for {area}");
}

#[test]
fn a_surface_that_ends_beside_the_wall_is_no_limit() {
    let wall = sheet_of(
        &Plane::XY,
        [[-60.0, 0.0], [60.0, 0.0]],
        Seg::Line,
        0.0,
        20.0,
    );
    let made = extrapolate_sheet(&wall, &[upper(&wall)], &up_to(&vault()));
    assert!(matches!(made, Err(ExtrapolateError::Unreached)), "{made:?}");
}

#[test]
fn a_line_goes_up_to_the_first_side_of_a_vault() {
    let line = Line {
        origin: DVec3::new(-90.0, 0.0, 30.0),
        dir: DVec3::X,
    };
    let wire = crate::body::wire(&[(Curve::Line(line), [0.0, 10.0])]).unwrap();
    let limit = vault();
    let made = extrapolate_curve(&wire, DVec3::new(-80.0, 0.0, 30.0), &up_to(&limit)).unwrap();
    check_wire(&made.body).unwrap();
    // At the height 30 the vault stands at x = -40 and 40.
    let far = (made.body.vertices.iter())
        .map(|v| v.x)
        .fold(f64::MIN, f64::max);
    assert!((far + 40.0).abs() < 1e-9, "{far}");
}
