// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steep helical grooves side by side in a sleeve (the grip of a flask):
//! the grooves are apart though their boxes meet, and cut in one boolean
//! they leave what cutting them one after the other leaves.

use super::*;
use crate::boolean::regions::Region as Skin;
use crate::boolean::{subtract, BooleanResult};
use crate::bspline::Interpolation;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::make_cylinder;
use crate::profile::{find_loops, regions, Curve2};
use std::time::Instant;

fn cut(a: &Solid, b: &Solid) -> Solid {
    match subtract(a, b) {
        Ok(BooleanResult::Solid { solid, .. }) => solid,
        other => panic!("{other:?}"),
    }
}

/// A tube about z, `z` its lower end.
fn sleeve(inner: f64, outer: f64, z: f64, height: f64) -> Solid {
    let rod = |r: f64, z: f64, h: f64| {
        let f = Frame::new(DVec3::new(0.0, 0.0, z), DVec3::Z, DVec3::X).unwrap();
        make_cylinder(&f, r, h).unwrap()
    };
    cut(&rod(outer, z, height), &rod(inner, z - 1.0, height + 2.0))
}

/// A circle of radius `r` on z = 0 swept along a helix of radius `at`.
fn groove(at: f64, r: f64, pitch: f64, height: f64) -> Solid {
    let w = TAU / pitch;
    let point = |z: f64| DVec3::new(at * (w * z).cos(), at * (w * z).sin(), z);
    let along = |z: f64| DVec3::new(-at * w * (w * z).sin(), at * w * (w * z).cos(), 1.0);
    let n = 12;
    let points: Vec<DVec3> = (0..=n)
        .map(|k| point(height * k as f64 / n as f64))
        .collect();
    let ends = Interpolation {
        start_tangent: Some(along(0.0)),
        end_tangent: Some(along(height)),
        ..Default::default()
    };
    let path = CenterCurve {
        segs: vec![PathSeg::Curve(Arc::new(
            BsplineCurve::interpolate(&points, &ends).unwrap(),
        ))],
        closed: false,
    };
    let circle = Curve2::Circle {
        center: DVec2::new(at, 0.0),
        radius: r,
    };
    let profile = regions(&find_loops(&[circle], 1e-9));
    sweep(
        &Plane::XY,
        &profile,
        &path,
        &SweepSpec::new(Control::KeepAngle),
    )
    .unwrap()
    .solid
}

fn round(groove: &Solid, n: usize) -> Vec<Solid> {
    (0..n)
        .map(|k| {
            let turn = TAU * k as f64 / n as f64;
            groove.transformed(&Transform::rotation(DVec3::ZERO, DVec3::Z, turn).unwrap())
        })
        .collect()
}

fn all_apart(tools: &[Solid]) -> bool {
    let skins: Vec<Skin> = tools.iter().map(|t| Skin::new(t).unwrap()).collect();
    (0..tools.len()).all(|i| (0..i).all(|j| skins[i].apart(&skins[j])))
}

#[test]
fn helical_grooves_side_by_side_are_cut_in_one_boolean() {
    let tube = sleeve(17.0, 19.0, -3.0, 30.0);
    let tools = round(&groove(19.4, 0.8, 160.0, 24.0), 6);
    assert!(all_apart(&tools));
    let mut one_by_one = tube.clone();
    for t in &tools {
        one_by_one = cut(&one_by_one, t);
    }
    let together = cut(
        &tube,
        &Solid::side_by_side(&tools.iter().collect::<Vec<_>>()),
    );
    let count = |s: &Solid| (s.faces.len(), s.edges.len(), s.vertices.len());
    assert_eq!(count(&one_by_one), count(&together));
    let volume = |s: &Solid| solid_properties(s).unwrap().volume;
    let (a, b) = (volume(&one_by_one), volume(&together));
    assert!((a - b).abs() < 1e-9 * a, "{a} {b}");
    assert!(b < volume(&tube) - 1.0);
    // Closer than their width they run into each other.
    let near = groove(19.4, 0.8, 160.0, 24.0);
    let turned = Transform::rotation(DVec3::ZERO, DVec3::Z, 1.5 / 19.4).unwrap();
    assert!(!all_apart(&[near.clone(), near.transformed(&turned)]));
}

/// The wire of a long spring lies on its helix, near the ends and between
/// them, within what the sweep promises.
#[test]
fn a_long_spring_keeps_to_its_helix() {
    let (at, wire, pitch, turns) = (20.0, 1.5, 5.0, 40.0);
    let n = 48 * turns as usize;
    let place = |k: usize| {
        let a = TAU * turns * k as f64 / n as f64;
        DVec3::new(at * a.cos(), at * a.sin(), a / TAU * pitch)
    };
    let along = Some(DVec3::new(0.0, at, pitch / TAU).normalize());
    let points: Vec<DVec3> = (0..=n).map(place).collect();
    let ends = Interpolation {
        start_tangent: along,
        end_tangent: along,
        ..Default::default()
    };
    let helix = Arc::new(BsplineCurve::interpolate(&points, &ends).unwrap());
    let path = CenterCurve {
        segs: vec![PathSeg::Curve(helix.clone())],
        closed: false,
    };
    let circle = Curve2::Circle {
        center: DVec2::new(0.0, at),
        radius: wire,
    };
    let profile = regions(&find_loops(&[circle], 1e-9));
    let spec = SweepSpec::new(Control::Pulling(DVec3::Z));
    let made = sweep(&Plane::ZX, &profile, &path, &spec).unwrap().solid;
    // Screwed back to the start by the turn of the helix at its section,
    // every point is on the circle.
    let mut worst = 0.0f64;
    for f in &made.faces {
        let Surface::Bspline(s) = &f.surface else {
            continue;
        };
        let [[u0, u1], [v0, v1]] = s.domain();
        for k in 0..=4001 {
            let v = v0 + (v1 - v0) * k as f64 / 4001.0;
            let turn = helix.eval(v).z / pitch;
            for i in 0..=5 {
                let u = u0 + (u1 - u0) * i as f64 / 5.0;
                let p = s.eval(DVec2::new(u, v));
                let q = DMat3::from_rotation_z(-turn * TAU) * p - DVec3::Z * (turn * pitch);
                worst = worst.max(((q.x - at).hypot(q.z) - wire).abs().max(q.y.abs()));
            }
        }
    }
    assert!(worst < 2.0 * APPROX, "{worst}");
}

/// Prints how long the grip of the flask takes.
/// `cargo test --release -p kangal-kernel --lib grooves -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn time_of_the_grooves_of_a_flask() {
    let time =
        |what: &str, t: Instant| println!("on {what}: {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    let tube = sleeve(37.0, 39.0, -8.0, 120.0);
    let t = Instant::now();
    let one = groove(39.8, 1.6, 480.0, 104.0);
    time("sweep", t);
    // The first starts on the seam of the sleeve.
    let tools = round(&one, 15);
    let t = Instant::now();
    assert!(all_apart(&tools));
    time("apart", t);
    let t = Instant::now();
    let first = cut(&tube, &tools[0]);
    time("one groove", t);
    let t = Instant::now();
    cut(
        &first,
        &Solid::side_by_side(&tools[1..].iter().collect::<Vec<_>>()),
    );
    time("fourteen together", t);
    let t = Instant::now();
    let mut s = first;
    for g in &tools[1..] {
        s = cut(&s, g);
    }
    time("fourteen one by one", t);
}
