// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lofted halves put together: the two halves of a wing that meet face to
//! face in the mirror plane, and the blades of a propeller that overlap at the
//! hub (docs/design/intersections.md §5).

use super::*;
use crate::boolean::{intersect, unite};
use crate::bspline::{Bspline, Interpolation};
use crate::check::check_solid_deep;
use crate::geom::Plane;
use crate::measure::solid_properties;
use crate::transform::Transform;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// A wing section: a cambered foil of chord `c` in the plane `y`, as a spline
/// from the trailing edge over the nose and back, closed by a line.
fn foil([x, y, z]: [f64; 3], c: f64) -> LoftSection {
    let (n, thick, camber) = (14, 0.13, 0.02);
    let points: Vec<DVec3> = (-n..=n)
        .map(|k: i32| {
            let side = if k < 0 { 1.0 } else { -1.0 };
            let q = 1.0 - (f64::from(k.abs()) / f64::from(n) * FRAC_PI_2).cos();
            let shape = 0.2969 * q.sqrt() - 0.126 * q - 0.3516 * q * q + 0.2843 * q.powi(3)
                - 0.1015 * q.powi(4);
            let mean = if q < 0.4 {
                camber / 0.16 * (0.8 * q - q * q)
            } else {
                camber / 0.36 * (0.2 + 0.8 * q - q * q)
            };
            DVec3::new(-(x + c * q), y, z + c * (mean + side * 5.0 * thick * shape))
        })
        .collect();
    let skin = Bspline::interpolate(&points, &Interpolation::default()).unwrap();
    let back = Bspline::line_segment(points[2 * n as usize], points[0], 0.0, 1.0).unwrap();
    LoftSection::new(vec![skin, back])
}

fn volume(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

/// The union is a valid solid and holds what `a` and `b` hold together.
fn united(a: &Solid, b: &Solid, common: f64) -> Solid {
    let made = unite(a, b).unwrap();
    let u = made.solid().unwrap().clone();
    check_solid(&u).unwrap();
    let want = volume(a) + volume(b) - common;
    let got = volume(&u);
    assert!((got - want).abs() <= 1e-5 * want, "{got} for {want}");
    u
}

fn wing_halves(root: f64, sections: usize) -> [Solid; 2] {
    let all = [
        foil([195.0, root, -22.0], 240.0),
        foil([225.0, 640.0, 23.0], 165.0),
        foil([270.0, 690.0, 52.0], 85.0),
    ];
    let half = loft(&all[..sections], &LoftSpec::default()).unwrap().solid;
    let mirror = Transform::mirror(&Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    });
    let other = half.transformed(&mirror);
    [half, other]
}

#[test]
fn wing_halves_meet_in_the_mirror_plane() {
    for sections in [3, 2] {
        let [a, b] = wing_halves(0.0, sections);
        let u = united(&a, &b, 0.0);
        assert_eq!(check_solid_deep(&u), Ok(()));
        assert_eq!(u.lumps.len(), 1);
    }
}

fn blade(first: [f64; 2]) -> Solid {
    let [z0, w0] = first;
    let sections: Vec<LoftSection> = [
        (z0, w0, 6.0, 60.0),
        (35.0, 13.0, 3.4, 48.0),
        (90.0, 15.0, 2.4, 30.0),
        (150.0, 7.0, 1.4, 18.0),
    ]
    .iter()
    .map(|&(z, w, t, turn): &(f64, f64, f64, f64)| {
        let (s, c) = turn.to_radians().sin_cos();
        let e = Bspline::ellipse_arc(
            DVec3::new(-26.0, 0.0, z),
            DVec3::new(s, c, 0.0) * w,
            DVec3::new(-c, s, 0.0) * t,
            0.0,
            TAU,
        );
        LoftSection::new(vec![e.unwrap()])
    })
    .collect();
    loft(&sections, &LoftSpec::default()).unwrap().solid
}

/// The two halves of a blade's skin meet at an angle that falls to nothing:
/// the deep check tells from their triangles that they do not cross.
#[test]
fn propeller_blades_meet_at_the_hub() {
    let turn = Transform::rotation(DVec3::new(-26.0, 0.0, 0.0), DVec3::X, PI).unwrap();
    for z in [0.0, -2.0] {
        let a = blade([z, 8.0]);
        let b = a.transformed(&turn);
        let common = intersect(&a, &b).map_or(0.0, |r| r.solid().map_or(0.0, volume));
        let u = united(&a, &b, common);
        assert_eq!(check_solid_deep(&u), Ok(()));
        assert_eq!(u.lumps.len(), 1);
    }
}
