// SPDX-License-Identifier: AGPL-3.0-or-later

use super::stepped;
use crate::body::surface_patch;
use crate::boolean::cells::{imprinted, inner_point};
use crate::brep::Solid;
use crate::bspline::{BsplineCurve, BsplineSurface};
use crate::check::check_solid_deep;
use crate::geom::{Frame, Plane};
use crate::measure::{sheet_properties, solid_properties};
use crate::surface::{Cylinder, Surface};
use crate::surface_solid::{thicken, ThickenError};
use glam::{DVec2, DVec3};
use std::sync::Arc;

fn plane(origin: DVec3, x: DVec3, y: DVec3, size: [f64; 2]) -> Solid {
    let own = Surface::Plane(Plane { origin, x, y });
    surface_patch(&own, [0.0, size[0]], [0.0, size[1]]).unwrap()
}

/// The heights of the cells by where they lie.
fn heights(cells: &Solid, by: impl Fn(DVec3) -> f64) -> Vec<f64> {
    let at = |f| by(inner_point(cells, f).unwrap());
    (0..cells.faces.len()).map(at).collect()
}

fn volume(s: &Solid) -> f64 {
    check_solid_deep(s).unwrap();
    solid_properties(s).unwrap().volume
}

/// Four cells round one corner, each of another height or without a wall.
#[test]
fn four_heights_meet_in_a_corner_on_a_tube() {
    let (r, high) = (50.0, 100.0);
    let tube = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: r,
    });
    let sheet = surface_patch(&tube, [0.2, 1.4], [0.0, high]).unwrap();
    let level = plane(
        DVec3::new(-10.0, -10.0, 40.0),
        DVec3::X,
        DVec3::Y,
        [90.0, 90.0],
    );
    // Through the axis at 0.8 of the angle.
    let out = DVec3::new(0.8f64.cos(), 0.8f64.sin(), 0.0);
    let upright = plane(-5.0 * DVec3::Z, out, DVec3::Z, [90.0, 110.0]);
    let cells = imprinted(&imprinted(&sheet, &level).unwrap(), &upright).unwrap();
    assert_eq!(cells.faces.len(), 4);
    let part = |t: f64, length: f64| 0.5 * 0.6 * ((r + t).powi(2) - r * r) * length;
    for own in [
        [1.0, 2.0, 3.0, 4.0],
        [1.0, 2.0, 2.0, 3.0],
        [0.0, 1.0, 1.0, 1.0],
        [2.0, 2.0, 2.0, 1.0],
    ] {
        let of = |p: DVec3| {
            let turn = usize::from(p.y.atan2(p.x) > 0.8);
            own[2 * usize::from(p.z > 40.0) + turn]
        };
        let made = stepped(&cells, &heights(&cells, of)).unwrap();
        let wanted =
            part(own[0], 40.0) + part(own[1], 40.0) + part(own[2], 60.0) + part(own[3], 60.0);
        let is = volume(&made);
        assert!(
            (is - wanted).abs() < 1e-5 * wanted,
            "{own:?}: {is}, {wanted}"
        );
    }
}

/// A shallow arch, wider at y = 0, of one free-form face.
fn arch() -> Solid {
    let at: Vec<f64> = (0..=12).map(|n| f64::from(n) / 12.0).collect();
    let row = |size: f64, y: f64| {
        let point = |t: &f64| DVec3::new(size * t, y, 0.24 * size * t * (1.0 - t));
        let points: Vec<DVec3> = at.iter().map(point).collect();
        BsplineCurve::interpolate_at(&points, &at, 3, false).unwrap()
    };
    let (low, high) = (row(100.0, 0.0), row(80.0, 120.0));
    let both = low.points().iter().zip(high.points());
    let own = BsplineSurface::new(
        [low.degree(), 1],
        [low.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
        [low.points().len(), 2],
        both.flat_map(|(a, b)| [*a, *b]).collect(),
        None,
    )
    .unwrap();
    surface_patch(&Surface::Bspline(Arc::new(own)), [0.0, 1.0], [0.0, 1.0]).unwrap()
}

/// A pad from end to end of a free-form sheet, on either side of it: a handful
/// of edges, not hundreds of pieces of walls that nearly coincide.
#[test]
fn a_step_across_a_free_form_sheet_stays_light() {
    for turned in [false, true] {
        let mut sheet = arch();
        if turned {
            sheet.invert_faces();
        }
        let fence = |x: f64| {
            let along = DVec3::new(-0.05, 1.0, 0.0).normalize();
            let from = DVec3::new(x, 0.0, -10.0) - 5.0 * along;
            plane(from, along, DVec3::Z, [140.0, 40.0])
        };
        let cells = imprinted(&imprinted(&sheet, &fence(35.0)).unwrap(), &fence(60.0)).unwrap();
        assert_eq!(cells.faces.len(), 3);
        let within = |p: DVec3| (35.0..60.0).contains(&(p.x + 0.05 * p.y));
        let of = |p: DVec3| if within(p) { 0.75 } else { 0.5 };
        let made = stepped(&cells, &heights(&cells, of)).unwrap();
        // Three tops, one foot, two steps, and the walls round them.
        assert!(made.faces.len() <= 16, "{} faces", made.faces.len());
        assert!(made.edges.len() <= 40, "{} edges", made.edges.len());
        // Half a wall everywhere, and a quarter more on the pad.
        let all = volume(&thicken(&sheet, 0.5, 0.0).unwrap().solid);
        let pad = (0..3).find(|f| within(inner_point(&cells, *f).unwrap()));
        let pad = crate::body::extract_faces(&cells, &[pad.unwrap()]).unwrap();
        let more = 0.25 * sheet_properties(&pad.sheet).unwrap().area;
        let is = volume(&made);
        assert!(
            (is - all - more).abs() < 0.01 * more,
            "{is}, {all} and {more}"
        );
    }
}

#[test]
fn what_has_no_wall_is_refused() {
    let sheet = arch();
    assert_eq!(stepped(&sheet, &[0.0]), Err(ThickenError::BadThickness));
    assert_eq!(stepped(&sheet, &[]), Err(ThickenError::NotSheet));
    let own = &sheet.faces[0].surface;
    assert!(own.eval(DVec2::splat(0.5)).z > 5.0);
}
