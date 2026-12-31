// SPDX-License-Identifier: AGPL-3.0-or-later
//! Skins judged against values worked out by hand.

use super::apart::{distances, Other};
use super::cuts::{bend_of_cut, cut};
use super::light::{light_lines, Lamps, Light};
use super::rules::{judge, Rule};
use crate::body::surface_patch;
use crate::brep::Solid;
use crate::geom::{Frame, Plane};
use crate::primitive::{make_box, make_cylinder, make_sphere};
use crate::surface::{Cylinder, Sphere, Surface};
use crate::tess::tessellate;
use glam::{DVec3, Vec3Swizzles};
use std::f64::consts::PI;

fn ball(at: DVec3, radius: f64) -> Solid {
    let frame = Frame {
        origin: at,
        ..Frame::WORLD
    };
    make_sphere(&frame, radius).unwrap()
}

/// A flat sheet of `x` by `y` at the height `z`.
fn plate(x: f64, y: f64, z: f64) -> Solid {
    let plane = Plane {
        origin: DVec3::Z * z,
        x: DVec3::X,
        y: DVec3::Y,
    };
    surface_patch(&Surface::Plane(plane), [0.0, x], [0.0, y]).unwrap()
}

#[test]
fn the_bend_of_a_cut_is_that_of_the_curve() {
    let sphere = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: 50.0,
    });
    // 30 from the middle: a circle of 40.
    let at = DVec3::new(40.0, 0.0, 30.0);
    let (k, side) = bend_of_cut(&sphere, sphere.project(at), DVec3::Z).unwrap();
    assert!((1.0 / k.abs() - 40.0).abs() < 1e-9);
    // It bends towards the axis.
    assert!((side * k).normalize().distance(-DVec3::X) < 1e-9);
    // A tube cut slanting: an ellipse of 40 by 20.
    let tube = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 20.0,
    });
    let m = DVec3::new((PI / 3.0).sin(), 0.0, (PI / 3.0).cos());
    let radius = |u: f64| {
        let p = DVec3::new(20.0 * u.cos(), 20.0 * u.sin(), 0.0);
        let p = p - DVec3::Z * (p.dot(m) / m.z);
        1.0 / bend_of_cut(&tube, tube.project(p), m).unwrap().0.abs()
    };
    assert!((radius(0.0) - 10.0).abs() < 1e-8, "{}", radius(0.0));
    assert!((radius(0.5 * PI) - 80.0).abs() < 1e-7);
    // A plane that touches the ball tells nothing.
    let top = sphere.project(DVec3::Z * 50.0 + DVec3::X * 0.1);
    assert!(bend_of_cut(&sphere, top, DVec3::Z).is_none());
}

#[test]
fn a_ball_is_cut_in_a_circle_with_even_teeth() {
    let ball = ball(DVec3::ZERO, 50.0);
    let mesh = tessellate(&ball);
    for z in [30.0, 0.0] {
        let runs = cut(&ball, &mesh.tris, DVec3::Z * z, DVec3::Z, 40);
        let want = (2500.0_f64 - z * z).sqrt();
        let count: usize = runs.iter().map(|r| r.len()).sum();
        assert!((35..=60).contains(&count), "{count} at {z}");
        for p in runs.iter().flatten() {
            assert!((p.at.z - z).abs() < 1e-8);
            assert!((p.at.truncate().length() - want).abs() < 1e-6);
            assert!((1.0 / p.bend.unwrap().abs() - want).abs() < 1e-6);
        }
        let long: f64 = (runs.iter())
            .flat_map(|r| r.windows(2).map(|w| w[0].at.distance(w[1].at)))
            .sum();
        assert!(
            (long / (2.0 * PI * want) - 1.0).abs() < 5e-3,
            "{long} at {z}"
        );
    }
}

#[test]
fn isophotes_of_a_ball_are_its_circles() {
    let ball = ball(DVec3::ZERO, 50.0);
    let light = Light::Isophotes {
        to: DVec3::Z,
        step: PI / 12.0,
    };
    let lines = light_lines(&ball, &tessellate(&ball).tris, &light, None);
    for line in 0..11 {
        let want = 50.0 * (PI / 12.0 * (line + 1) as f64).sin();
        let its: Vec<_> = lines.iter().filter(|p| p.line == line).collect();
        let long: f64 = its.iter().map(|p| p.ends[0].distance(p.ends[1])).sum();
        assert!(
            (long / (2.0 * PI * want) - 1.0).abs() < 0.01,
            "{line}: {long}"
        );
        for p in its.iter().flat_map(|p| p.ends) {
            assert!((p.truncate().length() - want).abs() < 1e-3);
        }
    }
}

#[test]
fn a_lamp_is_seen_on_a_great_circle_of_a_ball() {
    let ball = ball(DVec3::ZERO, 50.0);
    let lamps = Lamps {
        at: DVec3::new(0.0, 20.0, 100.0),
        along: DVec3::X,
        step: DVec3::Y * 10.0,
        count: 1,
    };
    let tris = tessellate(&ball).tris;
    let lines = light_lines(&ball, &tris, &Light::Highlight(lamps), None);
    assert!(!lines.is_empty());
    // The plane through the lamp and the middle.
    let square = DVec3::X.cross(lamps.at).normalize();
    for p in lines.iter().flat_map(|p| p.ends) {
        assert!(p.dot(square).abs() < 1e-3, "{p}");
    }
    // Mirrored to an eye above, only the side turned to the lamp shows it.
    let eye = DVec3::Z * 500.0;
    let seen = light_lines(&ball, &tris, &Light::Reflection { lamps, eye }, None);
    assert!(!seen.is_empty());
    for p in seen.iter().flat_map(|p| p.ends) {
        let (n, v) = (p.normalize(), (p - eye).normalize());
        let ray = v - 2.0 * n.dot(v) * n;
        let to = lamps.at - p;
        let off = DVec3::X.cross(ray).normalize().dot(to);
        assert!(off.abs() < 1e-3 && ray.yz().dot(to.yz()) > 0.0, "{off}");
    }
}

#[test]
fn two_balls_are_as_far_apart_as_their_middles_say() {
    let a = ball(DVec3::ZERO, 50.0);
    let b = ball(DVec3::X * 0.04, 50.1);
    let (ta, tb) = (tessellate(&a).tris, tessellate(&b).tris);
    let other = Other::new(&b, 10.0).unwrap();
    let found = distances(&a, &ta, &other, &tb, true);
    let (least, most) = (found.least.unwrap(), found.most.unwrap());
    assert!((least.signed + 0.14).abs() < 1e-3, "{least:?}");
    assert!((most.signed + 0.06).abs() < 1e-3, "{most:?}");
    let largest = found.largest.unwrap().signed.abs();
    assert!(
        found.bound >= 0.14 - 1e-9 && found.bound < 0.16,
        "{}",
        found.bound
    );
    assert!(largest <= found.bound);
    assert_eq!(found.beyond, 0.0);
}

#[test]
fn past_the_edge_and_out_of_reach_there_is_no_value() {
    let (a, b) = (plate(100.0, 50.0, 1.0), plate(60.0, 50.0, 0.0));
    let (ta, tb) = (tessellate(&a).tris, tessellate(&b).tris);
    let other = Other::new(&b, 10.0).unwrap();
    let on = other.from(DVec3::new(30.0, 20.0, 1.0), DVec3::Z).unwrap();
    assert!((on.signed - 1.0).abs() < 1e-12);
    assert!(other.from(DVec3::new(80.0, 20.0, 1.0), DVec3::Z).is_none());
    assert!(other.from(DVec3::new(30.0, 20.0, 11.0), DVec3::Z).is_none());
    let found = distances(&a, &ta, &other, &tb, true);
    assert!((found.largest.unwrap().signed - 1.0).abs() < 1e-3);
    assert!(found.beyond > 0.0);
}

#[test]
fn planted_faults_are_found_and_nothing_else() {
    // Walls at a small gap: 0.02 where 0.01 is allowed.
    let (a, b) = (plate(40.0, 30.0, 0.0), {
        let plane = Plane {
            origin: DVec3::new(40.02, 0.0, 0.0),
            x: DVec3::X,
            y: DVec3::Y,
        };
        surface_patch(&Surface::Plane(plane), [0.0, 40.0], [0.0, 30.0]).unwrap()
    });
    let (ta, tb) = (tessellate(&a).tris, tessellate(&b).tris);
    let skins = [(&a, ta.as_slice()), (&b, tb.as_slice())];
    let rules = [
        (Rule::Gap, 0.01),
        (Rule::Angle, 0.5_f64.to_radians()),
        (Rule::Short, 0.1),
        (Rule::Narrow, 0.1),
        (Rule::Radius, 1.0),
        (Rule::Open, 8.0),
    ];
    let found = judge(&skins, &rules, 0.1);
    let failed: Vec<Rule> = (found.iter())
        .filter(|v| !v.passed())
        .map(|v| v.rule)
        .collect();
    assert_eq!(failed, [Rule::Gap]);
    assert!((found[0].worst.unwrap() - 0.02).abs() < 1e-9);
    assert_eq!(found[0].faults.len(), 1);
    // A strip 30 by 0.05: narrow, with two short edges.
    let strip = plate(30.0, 0.05, 0.0);
    let tris = tessellate(&strip).tris;
    let found = judge(&[(&strip, &tris)], &rules, 0.1);
    let count: Vec<usize> = found.iter().map(|v| v.faults.len()).collect();
    assert_eq!(count, [0, 0, 2, 1, 0, 0]);
    let width = 2.0 * 30.0 * 0.05 / 60.1;
    assert!((found[3].worst.unwrap() - width).abs() < 1e-9);
    // A pin of radius 0.4 in a whole body, where no edge is open.
    let pin = make_cylinder(&Frame::WORLD, 0.4, 12.0).unwrap();
    let tris = tessellate(&pin).tris;
    let rules = [(Rule::Radius, 1.0), (Rule::Open, 0.0), (Rule::Angle, 2.0)];
    let found = judge(&[(&pin, &tris)], &rules, 0.1);
    assert!((found[0].worst.unwrap() - 0.4).abs() < 1e-9);
    assert_eq!(found[0].faults.len(), 1);
    assert!(found[1].passed() && found[2].passed());
    // The corners of a box are kinks unless they are allowed.
    let block = make_box(&Frame::WORLD, 10.0, 20.0, 30.0).unwrap();
    let tris = tessellate(&block).tris;
    let found = judge(&[(&block, &tris)], &[(Rule::Angle, 0.01)], 0.1);
    assert_eq!(found[0].faults.len(), 12);
}
