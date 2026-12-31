// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves projected onto the border of a face, and beside it.

use super::*;
use crate::body::surface_patch;
use crate::geom::Frame;
use crate::surface::Cylinder;

fn wall() -> Solid {
    let c = Cylinder {
        frame: Frame::WORLD,
        radius: 50.0,
    };
    surface_patch(&Surface::Cylinder(c), [0.0, 1.5], [0.0, 80.0]).unwrap()
}

/// A straight line at the height `z` over the wall.
fn line(z: f64) -> Piece {
    let at = |a: f64| DVec3::new(60.0 * a.cos(), 60.0 * a.sin(), z);
    let (a, b) = (at(0.3), at(1.2));
    (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
}

#[test]
fn a_curve_on_the_border_falls_on_the_border() {
    let own = wall();
    let faces = faces_of(&own);
    for z in [0.0, -1e-5, -1.5e-4, 80.0, 80.0 + 1e-4] {
        let made = project_curve(&line(z), &faces, None).unwrap();
        assert_eq!(made.len(), 1, "at {z}");
        let (c, [a, b]) = &made[0];
        for k in 0..=8 {
            let p = c.eval(a + (b - a) * f64::from(k) / 8.0);
            assert!((p.truncate().length() - 50.0).abs() < 2e-4);
            assert!((p.z - z.clamp(0.0, 80.0)).abs() < 1e-6);
        }
        assert!((c.eval(*a).distance(c.eval(*b)) - 100.0 * 0.45f64.sin()).abs() < 1e-3);
        let from = DVec3::new(60.0, 1.0, z);
        assert!(project_point(from, &faces, None).unwrap().is_some());
    }
}

#[test]
fn a_curve_beside_a_face_says_how_far() {
    let own = wall();
    let made = project_curve(&line(-1.5), &faces_of(&own), None);
    assert!(
        matches!(made, Err(WireError::Beside { by }) if (by - 1.5).abs() < 1e-6),
        "{made:?}"
    );
    // Past the surface altogether, along a direction: there is no foot at all.
    let away = project_curve(&line(90.0), &faces_of(&own), Some(DVec3::Z));
    assert_eq!(away, Err(WireError::NoResult));
}
