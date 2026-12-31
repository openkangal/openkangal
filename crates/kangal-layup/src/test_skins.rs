// SPDX-License-Identifier: AGPL-3.0-or-later
//! Skins and materials of the tests.

use crate::area::{Area, Loop};
use crate::skin::Skin;
use glam::{DVec2, DVec3};
use kangal_composite::{Kind, Lamina, PlyMaterial};
use kangal_kernel::body::{planar_sheet, surface_patch};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::profile::{find_loops, regions, Curve2};
use kangal_kernel::surface::{Cone, Cylinder, Sphere, Surface};
use std::f64::consts::FRAC_PI_2;

pub fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// A rectangle from the origin.
pub fn plate(x: f64, y: f64) -> Solid {
    let corners = [[0.0, 0.0], [x, 0.0], [x, y], [0.0, y]].map(DVec2::from_array);
    let lines: Vec<Curve2> = (0..4)
        .map(|n| Curve2::Line {
            a: corners[n],
            b: corners[(n + 1) % 4],
        })
        .collect();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    planar_sheet(&plane, &regions(&find_loops(&lines, 1e-9))).unwrap()
}

pub fn cylinder(radius: f64, turn: f64, height: f64) -> Solid {
    let c = Cylinder {
        frame: Frame::WORLD,
        radius,
    };
    surface_patch(&Surface::Cylinder(c), [0.0, turn], [0.0, height]).unwrap()
}

pub fn cone() -> Solid {
    let c = Cone {
        frame: Frame::WORLD,
        radius: 60.0,
        half_angle: 0.4,
    };
    surface_patch(&Surface::Cone(c), [0.0, 2.0], [0.0, 120.0]).unwrap()
}

/// A band of a sphere about z that reaches 80 degrees to both sides of the
/// equator; the point on x is its middle.
pub fn sphere(radius: f64) -> Solid {
    let s = Sphere {
        frame: Frame::WORLD,
        radius,
    };
    let high = 80f64.to_radians();
    surface_patch(&Surface::Sphere(s), [-FRAC_PI_2, FRAC_PI_2], [-high, high]).unwrap()
}

pub fn skin(sheet: &Solid) -> Skin {
    Skin::new(sheet, false).unwrap()
}

pub fn area(skin: &Skin, corners: &[DVec3]) -> Area {
    Area::new(skin, vec![Loop::through(skin, corners, 4.0).unwrap()]).unwrap()
}

pub fn rectangle(skin: &Skin, x: [f64; 2], y: [f64; 2]) -> Area {
    let c = [
        v(x[0], y[0], 0.0),
        v(x[1], y[0], 0.0),
        v(x[1], y[1], 0.0),
        v(x[0], y[1], 0.0),
    ];
    area(skin, &c)
}

pub fn carbon() -> PlyMaterial {
    let lamina = Lamina::new(135_000.0, 9_000.0, 0.3, 5_000.0);
    let mut m = PlyMaterial::new("Carbon", Kind::OneDirection, 0.25, lamina);
    m.density = 1.6e-6;
    m
}

#[track_caller]
pub fn close(is: f64, wanted: f64, off: f64) {
    assert!((is - wanted).abs() <= off, "{is} is not {wanted}");
}

/// A channel along y: a web of 20 between flanges 30 high, corners of radius 5.
/// It is laid from the inside.
pub fn channel(length: f64) -> Solid {
    use kangal_kernel::body::extrude_sheet;
    use kangal_kernel::profile::find_paths;
    let p = |x: f64, z: f64| DVec2::new(x, z);
    let line = |a, b| Curve2::Line { a, b };
    let arc = |center, start, end| Curve2::Arc { center, start, end };
    let curves = [
        line(p(-10.0, 30.0), p(-10.0, 5.0)),
        arc(p(-5.0, 5.0), p(-10.0, 5.0), p(-5.0, 0.0)),
        line(p(-5.0, 0.0), p(5.0, 0.0)),
        arc(p(5.0, 5.0), p(5.0, 0.0), p(10.0, 5.0)),
        line(p(10.0, 5.0), p(10.0, 30.0)),
    ];
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let paths = find_paths(&curves, 1e-9).unwrap();
    extrude_sheet(&plane, &paths, DVec3::Y, 0.0, length)
        .unwrap()
        .0
}

/// The inside of the channel at `y`, from the end of one flange to that of the
/// other.
pub fn channel_row(y: f64) -> Vec<DVec3> {
    let round = |cx: f64, from: f64| {
        (0..=12).map(move |n| {
            let a = from + FRAC_PI_2 * f64::from(n) / 12.0;
            v(cx + 5.0 * a.cos(), y, 5.0 + 5.0 * a.sin())
        })
    };
    let mut out = vec![v(-10.0, y, 30.0)];
    out.extend(round(-5.0, 2.0 * FRAC_PI_2));
    out.extend(round(5.0, 3.0 * FRAC_PI_2));
    out.push(v(10.0, y, 30.0));
    out
}

/// The channel with its normals inwards and the contour of all of it.
pub fn channel_skin(length: f64) -> (Skin, Area) {
    let sheet = channel(length);
    let own = Skin::new(&sheet, false).unwrap();
    let inwards = own.at(v(0.0, 10.0, 0.0), None).normal.z > 0.0;
    let skin = Skin::new(&sheet, !inwards).unwrap();
    let mut corners = channel_row(0.0);
    corners.extend(channel_row(length).into_iter().rev());
    let all = area(&skin, &corners);
    (skin, all)
}
