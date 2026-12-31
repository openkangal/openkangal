// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shapes found again in a mesh of a stepped shaft with a round between its
//! steps, a cone and a ball on top, turned in space, clean and with noise.

use super::*;
use glam::DQuat;
use std::f64::consts::TAU;

/// (radius, height) along the outline and how many points each piece has.
struct Outline(Vec<(f64, f64)>);

impl Outline {
    fn line(&mut self, to: (f64, f64), step: f64) {
        let from = *self.0.last().unwrap();
        let n = ((to.0 - from.0).hypot(to.1 - from.1) / step)
            .ceil()
            .max(1.0) as usize;
        for k in 1..=n {
            let s = k as f64 / n as f64;
            self.0
                .push((from.0 + s * (to.0 - from.0), from.1 + s * (to.1 - from.1)));
        }
    }

    /// In facets of 1 at the most: one strip of a ball is a cone.
    fn arc(&mut self, center: (f64, f64), r: f64, from: f64, to: f64, step: f64) {
        let n = (r * (to - from).abs() / step.min(1.0)).ceil().max(1.0) as usize;
        for k in 0..=n {
            let a = from + (to - from) * k as f64 / n as f64;
            self.0
                .push((center.0 + r * a.cos(), center.1 + r * a.sin()));
        }
    }
}

const HALF: f64 = 0.35;

/// Disc r 20, z 0 to 10; round of 3; pin r 8 to z 30; cone to r 3; ball r 6.
fn shaft(step: f64) -> Vec<(f64, f64)> {
    let mut o = Outline(vec![(20.0, 0.0)]);
    o.line((20.0, 10.0), step);
    o.line((11.0, 10.0), step);
    o.arc((11.0, 13.0), 3.0, 1.5 * TAU / 2.0, TAU / 2.0, step);
    o.line((8.0, 30.0), step);
    let up = 5.0 / HALF.tan();
    o.line((3.0, 30.0 + up), step);
    let start = (-(1.0f64 - 0.25).sqrt()).atan2(0.5);
    let center = 30.0 + up + 6.0 * (0.75f64).sqrt();
    o.arc((0.0, center), 6.0, start, 1.3, step);
    o.0.dedup_by(|a, b| (a.0 - b.0).hypot(a.1 - b.1) < 1e-9);
    o.0
}

fn turned() -> (DQuat, DVec3) {
    (
        DQuat::from_scaled_axis(DVec3::new(0.3, -0.8, 0.4)),
        DVec3::new(12.0, -40.0, 7.0),
    )
}

fn mesh(step: f64, around: usize, noise: f64) -> Skin {
    let (turn, by) = turned();
    let mut seed = 9u32;
    let mut random = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed >> 16) / 65536.0 - 0.5
    };
    let outline = shaft(step);
    let mut points = Vec::new();
    for (r, z) in &outline {
        for k in 0..around {
            let a = k as f64 / around as f64 * TAU;
            let off = DVec3::new(random(), random(), random()) * 2.0 * noise;
            points.push(turn * (DVec3::new(r * a.cos(), r * a.sin(), *z) + off) + by);
        }
    }
    let mut triangles = Vec::new();
    for ring in 0..outline.len() - 1 {
        for k in 0..around {
            let l = (k + 1) % around;
            let (a, b) = (ring * around, (ring + 1) * around);
            triangles.push([a + k, a + l, b + l].map(|i| i as u32));
            triangles.push([a + k, b + l, b + k].map(|i| i as u32));
        }
    }
    Skin::new(points, &triangles).unwrap()
}

/// The triangle nearest to a point of the shaft as it was before the turn.
fn at(skin: &Skin, p: DVec3) -> u32 {
    let (turn, by) = turned();
    let p = turn * p + by;
    (0..skin.triangles() as u32)
        .min_by(|a, b| {
            let d = |t: u32| skin.middles[t as usize].distance_squared(p);
            d(*a).total_cmp(&d(*b))
        })
        .unwrap()
}

fn found(skin: &Skin, p: DVec3) -> Fit {
    let tolerance = Tolerance {
        angle: 0.2,
        distance: usual_distance(skin),
    };
    fit(skin, &[at(skin, p)], None, tolerance).expect("a shape")
}

/// The four shapes, the numbers to `close` and the area to a part of `part`.
fn check(skin: &Skin, close: f64, part: f64) {
    let (turn, by) = turned();
    let up = turn * DVec3::Z;
    let f = found(skin, DVec3::new(15.0, 2.0, 10.0));
    let Shape::Plane { origin, normal } = f.shape else {
        panic!("{:?}", f.shape)
    };
    assert!(normal.dot(up) > 1.0 - close * close, "{normal} {up}");
    assert!(((origin - by).dot(up) - 10.0).abs() < close);
    let ring = TAU / 2.0 * (400.0 - 121.0);
    assert!((f.area / ring - 1.0).abs() < part, "{} {ring}", f.area);

    let f = found(skin, DVec3::new(0.0, 8.0, 22.0));
    let Shape::Round {
        origin,
        axis,
        radius,
        half,
    } = f.shape
    else {
        panic!("{:?}", f.shape)
    };
    assert_eq!(half, 0.0);
    assert!(!f.hollow);
    assert!((radius - 8.0).abs() < close, "{radius}");
    assert!(axis.dot(up).abs() > 1.0 - close * close);
    let q = origin - by;
    assert!((q - q.dot(up) * up).length() < 2.0 * close);
    let long = f.along[1] - f.along[0];
    assert!((long - 17.0).abs() < 1.2, "{long}");

    let f = found(skin, DVec3::new(5.0, 0.0, 30.0 + 3.0 / HALF.tan()));
    let Shape::Round { half, axis, .. } = f.shape else {
        panic!("{:?}", f.shape)
    };
    assert!((half - HALF).abs() < close, "{half}");
    assert!(axis.dot(up) < -1.0 + close, "it opens downwards");

    let top = 30.0 + 5.0 / HALF.tan() + 6.0 * (0.75f64).sqrt();
    let f = found(skin, DVec3::new(6.0, 0.0, top));
    let Shape::Sphere { center, radius } = f.shape else {
        panic!("{:?}", f.shape)
    };
    assert!((radius - 6.0).abs() < close, "{radius}");
    assert!(center.distance(turn * DVec3::new(0.0, 0.0, top) + by) < close);
}

#[test]
fn a_clean_mesh_gives_its_shapes_exactly() {
    check(&mesh(1.0, 96, 0.0), 1e-3, 0.02);
}

#[test]
fn a_mesh_of_long_facets_gives_its_shapes() {
    check(&mesh(50.0, 48, 0.0), 1e-3, 0.02);
}

#[test]
fn noise_is_averaged_out() {
    let skin = mesh(0.5, 120, 0.05);
    assert!((0.01..0.06).contains(&skin.noise), "{}", skin.noise);
    check(&skin, 0.05, 0.1);
    let f = found(&skin, DVec3::new(0.0, 8.0, 22.0));
    assert!(
        (0.005..0.05).contains(&f.deviation.mean),
        "{:?}",
        f.deviation
    );
    assert!(f.deviation.largest <= usual_distance(&skin));
}

#[test]
fn a_region_goes_over_a_torn_seam() {
    // Two halves of a plate that share no point, a hair apart.
    let mut points = Vec::new();
    let mut triangles = Vec::new();
    for half in 0..2 {
        let first = points.len() as u32;
        for i in 0..=10 {
            for j in 0..=10 {
                let x = f64::from(half) * 10.01 + f64::from(i);
                points.push(DVec3::new(x, f64::from(j), 0.0));
            }
        }
        for i in 0..10 {
            for j in 0..10 {
                let a = first + i * 11 + j;
                triangles.push([a, a + 11, a + 12]);
                triangles.push([a, a + 12, a + 1]);
            }
        }
    }
    let skin = Skin::new(points, &triangles).unwrap();
    let tolerance = Tolerance {
        angle: 0.2,
        distance: 0.01,
    };
    let f = fit(&skin, &[0], Some(Kind::Plane), tolerance).unwrap();
    assert_eq!(f.region.len(), 400);
    assert!(f.shape.normal(DVec3::ZERO).z > 0.999_999);
    // A flat plate has no other shape of itself.
    assert!(fit(&skin, &[0], Some(Kind::Sphere), tolerance).is_none());
    let any = fit(&skin, &[0], None, tolerance).unwrap();
    assert!(matches!(any.shape, Shape::Plane { .. }));
}
