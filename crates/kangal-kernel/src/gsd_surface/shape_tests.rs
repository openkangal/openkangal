// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves extruded and revolved, guided profiles and networks
//! (docs/design/surface-options.md §3 to §5).

use super::*;
use crate::bspline::BsplineCurve;
use crate::curve::{Circle, Curve, Line};
use crate::measure::sheet_properties;
use crate::wireframe::Piece;
use glam::DVec3;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

fn line(a: DVec3, b: DVec3) -> Piece {
    (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
}

fn through(points: &[DVec3]) -> Piece {
    let at: Vec<f64> = (0..points.len()).map(|k| k as f64).collect();
    let c = BsplineCurve::interpolate_on_nodes(points, &at).unwrap();
    let r = c.domain();
    (Curve::Bspline(Arc::new(c)), r)
}

fn one(p: Piece) -> Chain {
    chain(&[p]).unwrap()
}

fn area(s: &Solid) -> f64 {
    sheet_properties(s).unwrap().area
}

/// The palm rest z = 10 - x²/200 - y²/100.
fn palm(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 10.0 - x * x / 200.0 - y * y / 100.0)
}

#[test]
fn a_space_curve_is_extruded_along_a_direction() {
    let curve = through(&[
        DVec3::new(-70.0, 0.0, 0.0),
        DVec3::new(0.0, 36.0, 9.0),
        DVec3::new(70.0, 0.0, 0.0),
    ]);
    let (s, src) = extrude_curves(&[curve.clone()], DVec3::Z, 0.0, 12.0).unwrap();
    assert_eq!(src, [0]);
    for k in 0..=10 {
        let p = curve.0.eval(curve.1[1] * f64::from(k) / 10.0) + DVec3::Z * 7.0;
        assert!(s.faces[0].surface.distance(p) < 1e-6);
    }
}

/// A closed free-form curve, whole and from its middle, round a grip.
#[test]
fn a_closed_free_form_rim_is_extruded_and_revolved() {
    let ring: Vec<DVec3> = (0..10)
        .map(|k| {
            let a = TAU * f64::from(k) / 10.0;
            DVec3::new(40.0 + 9.0 * a.cos(), a.sin(), 6.0 * a.sin())
        })
        .collect();
    let at: Vec<f64> = (0..=10).map(f64::from).collect();
    let rim = BsplineCurve::interpolate_at(&ring, &at, 3, true).unwrap();
    for start in [0.0, 3.4] {
        let piece = (Curve::Bspline(Arc::new(rim.clone())), [start, start + 10.0]);
        let (wall, src) = extrude_curves(&[piece.clone()], DVec3::Y, 0.0, 25.0).unwrap();
        assert_eq!(src, [0, 0]);
        let free = |s: &Solid| {
            (0..s.edges.len())
                .filter(|&e| {
                    let uses = s.faces.iter().flat_map(|f| f.loops.iter().flatten());
                    uses.filter(|c| c.edge == e).count() == 1
                })
                .count()
        };
        assert_eq!(free(&wall), 4, "two rims of two halves");
        let (skin, _) = revolve_curves(&[piece], DVec3::ZERO, DVec3::Z, 0.0, TAU).unwrap();
        assert_eq!(free(&skin), 0, "closed both ways");
    }
}

#[test]
fn three_curves_in_one_point_name_one_of_them() {
    let p = [DVec3::X, DVec3::Y, DVec3::NEG_X].map(|d| line(DVec3::ZERO, d * 20.0));
    assert!(matches!(
        extrude_curves(&p, DVec3::Z, 0.0, 5.0),
        Err(CarryError::Branch { .. })
    ));
}

#[test]
fn a_curve_beside_the_axis_is_revolved_all_round() {
    let wall = line(DVec3::new(20.0, 0.0, 0.0), DVec3::new(25.0, 0.0, 30.0));
    let (s, _) = revolve_curves(&[wall], DVec3::ZERO, DVec3::Z, 0.0, TAU).unwrap();
    let slant = 925.0f64.sqrt();
    assert!((area(&s) - PI * 45.0 * slant).abs() < 1e-3);
}

#[test]
fn a_profile_grows_and_reaches_a_second_guide() {
    let circle = Circle {
        center: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
        radius: 10.0,
    };
    let profile = one((Curve::Circle(circle), [0.0, TAU]));
    let guide = one(line(DVec3::ZERO, DVec3::X * 80.0));
    let slant = 6425.0f64.sqrt();
    let grown = sweep_explicit_carried(
        &profile,
        &guide,
        &Carry {
            scale: Value::Linear(1.0, 1.5),
            ..Carry::default()
        },
    )
    .unwrap();
    assert!((area(&grown) - PI * 25.0 * slant).abs() < 0.05);
    // A rail that opens from 10 to 15 beside the guide does the same.
    let rail = one(line(DVec3::Y * 10.0, DVec3::new(80.0, 15.0, 0.0)));
    let guided = sweep_explicit_carried(
        &profile,
        &guide,
        &Carry {
            held: HeldBy::Guide {
                second: &rail,
                uniform: true,
            },
            ..Carry::default()
        },
    )
    .unwrap();
    assert!((area(&guided) - PI * 25.0 * slant).abs() < 0.05);
}

#[test]
fn a_network_leaves_a_surface_in_its_tangent_plane() {
    let bez = |p: &[DVec3]| {
        let n = p.len();
        let knots = [vec![0.0; n], vec![1.0; n]].concat();
        let c = BsplineCurve::new(n - 1, knots, p.to_vec(), None).unwrap();
        one((Curve::Bspline(Arc::new(c)), [0.0, 1.0]))
    };
    let at = DVec3::new;
    // The support ends along y = 0 and slopes there by up to one half in the
    // middle, not at all at its two corners.
    let points = [0.0, 30.0, 60.0].iter().flat_map(|&x| {
        let low = if x == 30.0 { -40.0 } else { 0.0 };
        [at(x, -40.0, low), at(x, 0.0, 0.0)]
    });
    let knots = [vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], vec![0.0, 0.0, 1.0, 1.0]];
    let support =
        crate::bspline::BsplineSurface::new([2, 1], knots, [3, 2], points.collect(), None).unwrap();
    let support = crate::surface::Surface::Bspline(Arc::new(support));
    let along = [
        bez(&[at(0.0, 0.0, 0.0), at(60.0, 0.0, 0.0)]),
        bez(&[at(0.0, 40.0, 20.0), at(60.0, 40.0, 20.0)]),
    ];
    let step = |x: f64, rise: f64| {
        bez(&[
            at(x, 0.0, 0.0),
            at(x, 13.0, rise),
            at(x, 27.0, 20.0),
            at(x, 40.0, 20.0),
        ])
    };
    let across = [step(0.0, 0.0), step(60.0, 0.0)];
    let supports = vec![vec![support.clone()]];
    let worst = |s: &Solid| {
        (1..20)
            .map(|k| {
                let p = at(3.0 * f64::from(k), 0.0, 0.0);
                let near = |f: &crate::brep::Face| f.surface.closest(p).1.distance(p);
                let face = (s.faces.iter())
                    .min_by(|a, b| near(a).total_cmp(&near(b)))
                    .unwrap();
                let n = face.surface.normal(face.surface.closest(p).0);
                let m = support.normal(support.closest(p).0);
                n.cross(m).length() / (n.length() * m.length())
            })
            .fold(0.0, f64::max)
    };
    let free = worst(&network(&along, &across).unwrap());
    let s = network_on(&along, &across, [&supports, &[]]).unwrap();
    let held = worst(&s);
    println!("sine to the support: free {free:.4}, held {held:.2e}");
    assert!(free > 0.3);
    assert!(held < 1e-3, "{held:.2e}");
    for c in along.iter().chain(&across) {
        for k in 0..=20 {
            let p = c.curves[0].eval(f64::from(k) / 20.0);
            let d = (s.faces.iter())
                .map(|f| f.surface.distance(p))
                .fold(f64::INFINITY, f64::min);
            assert!(d < 1e-4, "{p} is {d} off");
        }
    }
    // A curve of the net that rises off the support at once is refused.
    let steep = [step(0.0, 0.0), step(60.0, 8.0)];
    assert!(matches!(
        network_on(&along, &steep, [&supports, &[]]),
        Err(SurfError::NetworkTangent { curve: 1, .. })
    ));
}

#[test]
fn a_network_holds_the_curves_both_ways() {
    let (xs, ys) = ([-40.0, 0.0, 40.0], [-30.0, 0.0, 30.0]);
    let along: Vec<Chain> = ys
        .iter()
        .map(|&y| one(through(&xs.map(|x| palm(x, y)))))
        .collect();
    let across: Vec<Chain> = xs
        .iter()
        .map(|&x| one(through(&ys.map(|y| palm(x, y)))))
        .collect();
    let s = network(&along, &across).unwrap();
    for c in along.iter().chain(&across) {
        for k in 0..=20 {
            let [a, b] = c.curves[0].domain();
            let p = c.curves[0].eval(a + (b - a) * f64::from(k) / 20.0);
            let d = (s.faces.iter())
                .map(|f| f.surface.distance(p))
                .fold(f64::INFINITY, f64::min);
            assert!(d < 1e-4, "{p} is {d} off");
        }
    }
    assert_eq!(network(&along[..1], &across), Err(SurfError::NetworkFew));
    let mut apart = across;
    apart[1] = one(through(&ys.map(|y| palm(0.0, y) + DVec3::Z)));
    assert!(matches!(
        network(&along, &apart),
        Err(SurfError::NetworkMiss { v: 1, .. })
    ));
}

#[test]
fn a_network_takes_curves_that_pass_each_other_within_a_tolerance() {
    let (xs, ys) = ([-40.0, 0.0, 40.0], [-30.0, 0.0, 30.0]);
    let along: Vec<Chain> = ys
        .iter()
        .map(|&y| one(through(&xs.map(|x| palm(x, y)))))
        .collect();
    let lift = DVec3::Z * 0.2;
    let across: Vec<Chain> = xs
        .iter()
        .map(|&x| one(through(&ys.map(|y| palm(x, y) + lift))))
        .collect();
    let free: [&[Vec<crate::surface::Surface>]; 2] = [&[], &[]];
    assert!(matches!(
        network_within(&along, &across, free, 0.1),
        Err(SurfError::NetworkMiss { .. })
    ));
    let s = network_within(&along, &across, free, 0.5).unwrap();
    assert_eq!(crate::check::check_sheet(&s), Ok(()));
    let mut worst: f64 = 0.0;
    for c in along.iter().chain(&across) {
        for k in 0..=20 {
            let [a, b] = c.curves[0].domain();
            let p = c.curves[0].eval(a + (b - a) * f64::from(k) / 20.0);
            let d = (s.faces.iter())
                .map(|f| f.surface.distance(p))
                .fold(f64::INFINITY, f64::min);
            worst = worst.max(d);
        }
    }
    // Half of the 0.2 to either side.
    println!("the curves are up to {worst} off");
    assert!(worst > 0.05 && worst < 0.105, "{worst}");
}
