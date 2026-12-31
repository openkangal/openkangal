// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::area::{Area, Loop, Side};
use crate::curves::{contours, curve};
use crate::error::LayupError;
use crate::skin::Skin;
use crate::test_blade::{arch, band, side_of};
use crate::test_skins::{area, channel_row, channel_skin, close, cylinder, plate, skin, v};
use glam::DVec3;
use kangal_kernel::body::surface_patch;
use kangal_kernel::curve::{Circle, Curve, Line};
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::sheet_properties;
use kangal_kernel::surface::{Cylinder, Surface};
use kangal_kernel::wireframe::Piece;
use std::f64::consts::{FRAC_PI_2, TAU};

#[test]
fn a_plate_with_a_hole() {
    let s = skin(&plate(200.0, 100.0));
    let ring = Circle {
        center: v(60.0, 50.0, 0.0),
        x: DVec3::X,
        y: DVec3::Y,
        radius: 20.0,
    };
    let line = |a: DVec3, b: DVec3| (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)]);
    let c = [
        v(0.0, 0.0, 0.0),
        v(200.0, 0.0, 0.0),
        v(200.0, 100.0, 0.0),
        v(0.0, 100.0, 0.0),
    ];
    // In any order, one of them against the others.
    let lines = [
        line(c[0], c[1]),
        line(c[3], c[2]),
        line(c[1], c[2]),
        line(c[3], c[0]),
    ];
    let outer = contours(&s, &lines, 0.01).unwrap().remove(0);
    assert_eq!(outer.sides.len(), 4);
    let hole = contours(&s, &[(Curve::Circle(ring), [0.0, TAU])], 0.01)
        .unwrap()
        .remove(0);
    // The chords stay within the tolerance.
    for w in hole.sides[0].points.windows(2) {
        let middle = 0.5 * (w[0] + w[1]);
        assert!(20.0 - middle.distance(ring.center) < 0.011);
    }
    let a = Area::new(&s, vec![outer.clone(), hole]).unwrap();
    let inside = |x: f64, y: f64| a.contains(v(x, y, 0.0), DVec3::Z);
    assert!(inside(10.0, 50.0) && inside(150.0, 90.0) && inside(81.0, 50.0));
    assert!(!inside(60.0, 50.0) && !inside(79.0, 50.0) && !inside(201.0, 50.0));
    assert!(!inside(-5.0, -5.0) && inside(200.0, 100.0));
    // Back as curves: four lines and a closed spline.
    let curves = a.curves().unwrap();
    assert!(curves[0].iter().all(|c| matches!(c.0, Curve::Line(_))));
    let (Curve::Bspline(b), [t0, t1]) = &curves[1][0] else {
        panic!("a spline");
    };
    let r = b.eval(0.3 * t0 + 0.7 * t1).distance(ring.center);
    close(r, 20.0, 2e-3);
    let gap = contours(&s, &lines[..3], 0.01).unwrap_err();
    assert!(matches!(gap, LayupError::Open { .. }), "{gap}");
}

#[test]
fn corners_that_go_in_and_out() {
    let s = skin(&plate(200.0, 200.0));
    let l = [
        v(0.0, 0.0, 0.0),
        v(100.0, 0.0, 0.0),
        v(100.0, 50.0, 0.0),
        v(40.0, 50.0, 0.0),
        v(40.0, 120.0, 0.0),
        v(0.0, 120.0, 0.0),
    ];
    // Given the wrong way round as well.
    let mut back = l;
    back.reverse();
    for corners in [&l, &back] {
        let a = area(&s, corners);
        for (x, y, is) in [
            (39.0, 51.0, true),
            (41.0, 51.0, false),
            (41.0, 49.0, true),
            (101.0, 51.0, false),
            (99.0, 49.0, true),
            (101.0, -1.0, false),
            (150.0, 150.0, false),
        ] {
            assert_eq!(a.contains(v(x, y, 0.0), DVec3::Z), is, "{x} {y}");
        }
    }
}

#[test]
fn a_narrow_channel_is_not_mixed_up() {
    let (s, all) = channel_skin(100.0);
    // Low on a flange: the edge of the other flange is no farther in space.
    for (x, z) in [(-10.0, 8.0), (10.0, 8.0), (10.0, 29.0), (0.0, 0.0)] {
        for y in [0.5, 50.0, 99.5] {
            let spot = s.on(v(x, y, z)).unwrap();
            assert!(all.contains(spot.point, spot.normal), "{x} {y} {z}");
        }
    }
    // A ply on one flange and half of the web.
    let half = [
        v(0.0, 0.0, 0.0),
        v(5.0, 0.0, 0.0),
        v(8.5355339, 0.0, 1.4644661),
    ];
    let mut corners = half.to_vec();
    corners.extend([v(10.0, 0.0, 5.0), v(10.0, 0.0, 30.0), v(10.0, 100.0, 30.0)]);
    corners.extend([v(10.0, 100.0, 5.0), v(8.5355339, 100.0, 1.4644661)]);
    corners.extend([v(5.0, 100.0, 0.0), v(0.0, 100.0, 0.0)]);
    // Three of its sides lie on the edge of the skin; drawn both ways round.
    for _ in 0..2 {
        let ply = area(&s, &corners);
        let there = |x: f64, z: f64| {
            let spot = s.on(v(x, 50.0, z)).unwrap();
            ply.contains(spot.point, spot.normal)
        };
        assert!(there(10.0, 20.0) && there(2.0, 0.0) && there(10.0, 28.0));
        assert!(!there(-2.0, 0.0) && !there(-10.0, 8.0) && !there(-10.0, 28.0));
        corners.reverse();
    }
}

#[test]
fn straight_ahead_on_a_cylinder_is_a_helix() {
    let s = skin(&cylinder(50.0, 3.0, 200.0));
    let from = s.on(v(50.0, 0.0, 20.0)).unwrap();
    let (reached, along) = s.walk(from, v(0.0, 1.0, 1.0), 60.0);
    let part = 60.0 / 2f64.sqrt();
    // Eight steps of 0.1 each: a little short of the arc.
    let angle = reached.point.y.atan2(reached.point.x);
    close(angle, part / 50.0, 4e-3);
    close(reached.point.z, 20.0 + part, 1e-6 + 0.2);
    assert!(along.dot(reached.normal).abs() < 1e-12);
    // Over a rounded corner it goes on as on the flat sheet.
    let (channel, _) = channel_skin(100.0);
    let from = channel.on(v(0.0, 50.0, 0.0)).unwrap();
    let mut spot = from;
    let mut along = DVec3::X;
    for _ in 0..40 {
        (spot, along) = channel.walk(spot, along, 0.5);
    }
    let length = 5.0 + 5.0 * FRAC_PI_2;
    close(spot.point.z, 5.0 + 20.0 - length, 1e-2);
    close(spot.point.y, 50.0, 1e-9);
}

/// Whichever way round it is given, also when most of its normals look away
/// from the middle.
#[test]
fn a_contour_far_round_a_tube_keeps_its_inside() {
    let s = skin(&cylinder(50.0, 6.0, 100.0));
    let at = |u: f64, z: f64| v(50.0 * u.cos(), 50.0 * u.sin(), z);
    let steps = |z: f64| (0..=27).map(move |n| at(0.3 + 0.2 * f64::from(n), z));
    let mut around: Vec<DVec3> = steps(10.0).collect();
    around.extend(steps(90.0).rev());
    let back: Vec<DVec3> = around.iter().rev().copied().collect();
    for corners in [around, back] {
        let a = area(&s, &corners);
        let inside = |p: DVec3| a.contains(p, s.at(p, None).normal);
        assert!(inside(at(3.0, 50.0)) && inside(at(0.5, 50.0)));
        assert!(!inside(at(3.0, 5.0)) && !inside(at(0.1, 50.0)));
    }
}

#[test]
fn refusals() {
    let sheet = plate(100.0, 100.0);
    let s = skin(&sheet);
    let off = s.on(v(10.0, 10.0, 1.0)).unwrap_err();
    assert!(matches!(off, LayupError::OffSkin { .. }));
    assert!(s.on(v(-10.0, 10.0, 0.0)).is_err());
    let line = [v(0.0, 0.0, 0.0), v(50.0, 0.0, 0.0), v(100.0, 0.0, 0.0)];
    let l = Loop::through(&s, &line, 5.0).unwrap();
    assert_eq!(Area::new(&s, vec![l]), Err(LayupError::NoArea));
    let solid = kangal_kernel::surface_solid::thicken(&sheet, 2.0, 0.0).unwrap();
    assert!(Skin::new(&solid.solid, false).is_err());
}

/// A contour is read with a tolerance: corners a little beside the edge of the
/// skin, or a little apart, are on it. What is refused says by how much.
#[test]
fn a_contour_drawn_to_the_edge_is_on_it() {
    let s = side_of(&arch(), true);
    let own = band(&s, 0.4, 0.15);
    let beyond = |p: DVec3, by: f64| v(p.x, p.y + by * (p.y / 60.0 - 1.0), p.z);
    let moved = |by: f64| -> Vec<Piece> {
        let sides = own.loops[0].sides.iter();
        let each = sides.map(|s| Side {
            points: s.points.iter().map(|p| beyond(*p, by)).collect(),
        });
        each.map(|s| curve(&s).unwrap()).collect()
    };
    let size = |a: &Area| {
        let sheet = crate::solid::sheet(&s, a).unwrap();
        sheet_properties(&sheet).unwrap().area
    };
    let wanted = size(&own);
    for by in [0.0, 1e-4, 5e-3] {
        let read = Area::within(&s, &moved(by), 0.01).unwrap();
        close(size(&read), wanted, 2e-3 * wanted);
    }
    let said = Area::within(&s, &moved(0.03), 0.01)
        .unwrap_err()
        .to_string();
    assert!(said.contains("0.03 mm outside of the edge"), "{said}");
    assert!(said.contains("0.01 mm it may"), "{said}");
    let said = s.on(v(50.0, 60.0, 90.0)).unwrap_err().to_string();
    assert!(
        said.contains("off the surface, more than the 0.0001 mm"),
        "{said}"
    );
}

/// Curves of a sketch with a hole, all in one list; and the edges of a sheet.
#[test]
fn an_area_from_all_curves_at_once() {
    let sheet = plate(200.0, 100.0);
    let s = skin(&sheet);
    let whole = Area::whole(&s, 0.01).unwrap();
    assert_eq!(whole.loops.len(), 1);
    assert!(whole.contains(v(199.0, 1.0, 0.0), DVec3::Z));
    let ring = Circle {
        center: v(60.0, 50.0, 0.0),
        x: DVec3::X,
        y: DVec3::Y,
        radius: 20.0,
    };
    let mut pieces = whole.curves().unwrap().concat();
    pieces.insert(2, (Curve::Circle(ring), [0.0, TAU]));
    let holed = Area::within(&s, &pieces, 0.01).unwrap();
    assert_eq!(holed.loops.len(), 2);
    assert!(!holed.contains(ring.center, DVec3::Z));
    assert!(holed.contains(v(10.0, 50.0, 0.0), DVec3::Z));

    // All around a tube there is an edge at each end.
    let around = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 50.0,
    });
    let tube = surface_patch(&around, [0.0, TAU], [0.0, 80.0]).unwrap();
    let s = skin(&tube);
    let whole = Area::whole(&s, 0.01).unwrap();
    assert_eq!(whole.loops.len(), 2);
    let outside = |x: f64, z: f64| whole.contains(v(x, 0.0, z), v(x, 0.0, 0.0).normalize());
    assert!(outside(-50.0, 40.0) && outside(50.0, 1.0) && outside(-50.0, 79.0));
    assert!(!outside(-50.0, -1.0) && !outside(50.0, 81.0));
}

/// A contour over both flanges and the web of a channel goes more than halfway
/// round it: the mean normal says nothing there.
#[test]
fn the_inside_of_a_contour_lies_away_from_the_edge() {
    let (s, _) = channel_skin(60.0);
    let row = |y: f64| -> Vec<DVec3> {
        let own = channel_row(y).into_iter();
        own.map(|p| v(p.x, y, p.z.min(25.0))).collect()
    };
    let mut corners = row(10.0);
    corners.extend(row(50.0).into_iter().rev());
    let forth = area(&s, &corners);
    corners.reverse();
    let back = area(&s, &corners);
    for own in [&forth, &back] {
        let on = |p: DVec3| own.contains(p, s.at(p, None).normal);
        assert!(on(v(0.0, 30.0, 0.0)) && on(v(-10.0, 30.0, 20.0)) && on(v(10.0, 30.0, 20.0)));
        assert!(!on(v(0.0, 5.0, 0.0)) && !on(v(10.0, 30.0, 28.0)));
    }
}
