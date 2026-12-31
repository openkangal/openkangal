// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cap of a ball and a tube laid flat.

use super::*;
use crate::body::surface_patch;
use crate::curve::Circle;
use crate::geom::Frame;
use crate::surface::{Cylinder, Sphere};
use std::f64::consts::{PI, TAU};

/// The cap of a ball of radius 1 about Z, of this half angle.
fn cap(half: f64) -> Solid {
    let ball = Surface::Sphere(Sphere {
        frame: Frame::new(DVec3::ZERO, DVec3::X, DVec3::Y).unwrap(),
        radius: 50.0,
    });
    let mut s = Solid::default();
    let (sn, cs) = half.sin_cos();
    let ring = Circle {
        center: DVec3::Z * (50.0 * cs),
        x: DVec3::X,
        y: DVec3::Y,
        radius: 50.0 * sn,
    };
    let at = |t: f64| Curve::Circle(ring).eval(t);
    let v = [s.add_vertex(at(0.0)), s.add_vertex(at(PI))];
    let e = [
        s.add_edge(Curve::Circle(ring), [0.0, PI], v[0], v[1], false),
        s.add_edge(Curve::Circle(ring), [PI, TAU], v[1], v[0], false),
    ];
    let run = e.map(crate::brep::CoEdge::fwd).to_vec();
    let f = s.add_face(ball, false, vec![run]);
    s.add_lump(vec![f]);
    s.into_sheet()
}

/// Against the series for small caps and the numbers of a fine net: the rim
/// 0.0202 longer round, the middle 0.0098 shorter.
#[test]
fn the_cap_of_a_ball_is_stretched_least() {
    let made = FlatSkin::new(&cap(0.4), &[]).unwrap();
    let s = made.stretched;
    assert!((s.most - 0.0202).abs() < 0.002, "{s:?}");
    assert!((s.least + 0.0098).abs() < 0.001, "{s:?}");
    let mut rim: f64 = 0.0;
    let mut middle: f64 = 0.0;
    for (p, share) in made.shares() {
        for k in 0..3 {
            if p[k].truncate().length() < 1.0 {
                middle = middle.min(share[k]);
            } else if p[k].truncate().length() > 50.0 * 0.4_f64.sin() - 1e-3 {
                rim = rim.max(share[k]);
            }
        }
    }
    assert!((rim - 0.02).abs() < 0.003 && (middle + 0.0098).abs() < 0.001);
    let area = TAU * 2500.0 * (1.0 - 0.4_f64.cos());
    assert!((s.area[0] / area - 1.0).abs() < 1e-3);
}

/// What bends one way only keeps all lengths, and the two ways undo each
/// other.
#[test]
fn a_part_of_a_tube_keeps_its_lengths() {
    let tube = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 20.0,
    });
    let sheet = surface_patch(&tube, [0.0, 2.0], [0.0, 30.0]).unwrap();
    let made = FlatSkin::new(&sheet, &[]).unwrap();
    assert!(made.stretched.most < 1e-3, "{:?}", made.stretched);
    let start = DVec3::new(20.0, 0.0, 0.0);
    let laid = made.laid(start, DVec3::Y).unwrap();
    let ring = Circle {
        center: DVec3::Z * 10.0,
        x: DVec3::X,
        y: DVec3::Y,
        radius: 20.0,
    };
    let piece = (Curve::Circle(ring), [0.0, 2.0]);
    let flat = laid.flatten(&[piece], &Plane::XY).unwrap();
    let (c, [a, b]) = &flat[0];
    let ends = [c.eval(*a), c.eval(*b)];
    assert!(
        ends[0].distance(DVec3::new(0.0, 10.0, 0.0)) < 0.02,
        "{ends:?}"
    );
    assert!(
        ends[1].distance(DVec3::new(40.0, 10.0, 0.0)) < 0.05,
        "{ends:?}"
    );
    let back = laid.wrap(&flat, &Plane::XY).unwrap();
    let (c, [a, b]) = &back[0];
    let half = c.eval(0.5 * (a + b));
    assert!((half.truncate().length() - 20.0).abs() < 1e-6);
    assert!((half.z - 10.0).abs() < 0.02, "{half}");
}

/// A line kept: its length stays, whatever that costs beside it.
#[test]
fn lengths_along_a_kept_line_stay() {
    let ring = Circle {
        center: DVec3::ZERO,
        x: DVec3::Z,
        y: DVec3::X,
        radius: 50.0,
    };
    let line = (Curve::Circle(ring), [-0.39, 0.39]);
    let made = FlatSkin::new(&cap(0.4), std::slice::from_ref(&line)).unwrap();
    let laid = made.laid(DVec3::Z * 50.0, DVec3::X).unwrap();
    let flat = laid.flatten(&[line], &Plane::XY).unwrap();
    let c = &flat[0].0;
    let [a, b] = flat[0].1;
    let long: f64 = (0..200)
        .map(|k| {
            let at = |k: usize| c.eval(a + (b - a) * k as f64 / 200.0);
            at(k).distance(at(k + 1))
        })
        .sum();
    assert!((long - 39.0).abs() < 0.03, "{long}");
}

#[test]
fn a_whole_ball_cannot_be_laid_flat() {
    let ball = crate::primitive::make_sphere(&Frame::WORLD, 10.0).unwrap();
    assert!(FlatSkin::new(&ball, &[]).is_err());
}
