// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shapes with closed forms.

use glam::DVec3;
use kangal_form::{film, hand, hang, Cable, Film, Hanging, Net, NetError, Tension};
use std::f64::consts::{PI, TAU};

fn never() -> bool {
    false
}

fn ring(radius: f64, z: f64, count: usize) -> Vec<DVec3> {
    (0..count)
        .map(|n| {
            let a = TAU * n as f64 / count as f64;
            DVec3::new(radius * a.cos(), radius * a.sin(), z)
        })
        .collect()
}

fn line(a: DVec3, b: DVec3, count: usize) -> Vec<DVec3> {
    (0..count)
        .map(|n| a.lerp(b, n as f64 / (count - 1) as f64))
        .collect()
}

fn even() -> Film {
    Film::new(Tension::Even(1.0))
}

/// Between two rings of radius `R` at `± h` the film is the catenoid
/// `r = c cosh(z / c)` with `R = c cosh(h / c)`; its area is
/// `2 π c (h + c sinh(h / c) cosh(h / c))`.
#[test]
fn a_film_between_two_rings_is_a_catenoid() {
    let (radius, h) = (50.0, 25.0);
    // The wide one of the two solutions.
    let mut c: f64 = radius;
    for _ in 0..200 {
        c = radius / (h / c).cosh();
    }
    let net = Net::between(&ring(radius, -h, 72), &ring(radius, h, 72), 25, true).unwrap();
    let found = film(&net, &even(), &never).unwrap();
    let mut worst: f64 = 0.0;
    for p in &found.net.points {
        worst = worst.max((p.x.hypot(p.y) - c * (p.z / c).cosh()).abs());
    }
    let area = TAU * c * (h + c * (h / c).sinh() * (h / c).cosh());
    println!(
        "neck {c}, off by {worst}, area {} for {area}, {} rounds",
        found.area, found.rounds
    );
    assert!(worst < 0.002 * radius, "{worst}");
    assert!((found.area / area - 1.0).abs() < 0.003);
    // Farther apart than 0.6627 radii each there is none.
    let far = Net::between(&ring(radius, -40.0, 48), &ring(radius, 40.0, 48), 17, true).unwrap();
    let refused = film(&far, &even(), &never);
    assert!(
        matches!(refused, Err(NetError::Collapses | NetError::NotSettled)),
        "{refused:?}"
    );
}

/// A film over a ring with a pressure under it is part of a ball of radius
/// `2 T / p`.
#[test]
fn a_pressed_film_is_part_of_a_ball() {
    let ball = 60.0;
    let own = Film {
        pressure: 2.0 * 3.0 / ball,
        ..Film::new(Tension::Even(3.0))
    };
    let net = Net::within(&ring(40.0, 0.0, 256), 24).unwrap();
    let found = film(&net, &own, &never).unwrap();
    let down = (ball * ball - 1600.0f64).sqrt();
    let side = found.net.points[found.net.points.len() / 2].z.signum();
    let mut worst: f64 = 0.0;
    for p in &found.net.points {
        worst = worst.max((p.distance(DVec3::NEG_Z * down * side) - ball).abs());
    }
    println!("off the ball by {worst}, {} rounds", found.rounds);
    assert!(worst < 0.1, "{worst}");
    assert!(found
        .forces
        .iter()
        .all(|f| (f.largest - 3.0).abs() < 1e-9 && (f.least - 3.0).abs() < 1e-9));
    let too_much = Film {
        pressure: 1.0,
        ..own
    };
    assert!(film(&net, &too_much, &never).is_err());
}

/// Woven membranes between two rings: a larger force along the axis than
/// around it makes the neck wider. In balance `N_axis / R_axis = N_round / r`
/// at the neck.
#[test]
fn the_neck_of_a_woven_membrane_is_in_balance() {
    let net = Net::between(&ring(50.0, -30.0, 72), &ring(50.0, 30.0, 72), 41, true).unwrap();
    let woven = |warp: f64, weft: f64| {
        Film::new(Tension::Woven {
            direction: DVec3::Z,
            warp,
            weft,
        })
    };
    let radius = |f: &kangal_form::Found, row: usize| f.net.at(row, 0).truncate().length();
    let soap = film(&net, &even(), &never).unwrap();
    let own = film(&net, &woven(2.0, 1.0), &never).unwrap();
    assert!(radius(&own, 20) > radius(&soap, 20) + 3.0);
    // The bend of the middle line at the neck by three points.
    let (a, b, c) = (own.net.at(18, 0), own.net.at(20, 0), own.net.at(22, 0));
    let step = 0.5 * (c.z - a.z);
    let bend = (radius(&own, 18) - 2.0 * radius(&own, 20) + radius(&own, 22)) / (step * step);
    let left = 2.0 * bend * b.truncate().length();
    println!("{left} for 1");
    assert!((left - 1.0).abs() < 0.03, "{left}");
}

/// A strip between two level lines hangs as a chain does:
/// `z = a cosh(x / a)`, and its force across the middle is `a w`.
#[test]
fn a_hanging_strip_is_a_catenary() {
    let (half, rise) = (50.0, 30.0);
    // a (cosh(half / a) − 1) = rise.
    let mut a: f64 = 40.0;
    for _ in 0..100 {
        let (f, g) = (
            a * ((half / a).cosh() - 1.0) - rise,
            (half / a).cosh() - 1.0 - half / a * (half / a).sinh(),
        );
        a -= f / g;
    }
    let side = |x: f64| line(DVec3::new(x, 0.0, 0.0), DVec3::new(x, 40.0, 0.0), 9);
    let net = Net::between(&side(-half), &side(half), 61, false).unwrap();
    let weight = 0.02;
    let found = hang(&net, &Hanging::new(DVec3::NEG_Z * weight, rise), &never).unwrap();
    let mut worst: f64 = 0.0;
    for p in &found.net.points {
        let want = a * ((p.x / a).cosh() - 1.0) - rise;
        worst = worst.max((p.z - want).abs());
    }
    println!("off by {worst}, {} rounds", found.rounds);
    assert!(worst < 0.002 * half, "{worst}");
    let middle = found.net.triangles.len() / 2;
    let force = found.forces[middle].largest;
    assert!(
        (force / (a * weight) - 1.0).abs() < 0.01,
        "{force} for {}",
        a * weight
    );
}

/// A vault over a rectangle: the weight goes into the held sides, all of it
/// by pull, and turning the weight over turns the shape over.
#[test]
fn a_hanging_vault_only_pulls() {
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
    let c = [p(0.0, 0.0), p(120.0, 0.0), p(120.0, 80.0), p(0.0, 80.0)];
    let long = |a, b| line(a, b, 25);
    let short = |a, b| line(a, b, 17);
    let sides = [
        long(c[0], c[1]),
        short(c[1], c[2]),
        long(c[2], c[3]),
        short(c[3], c[0]),
    ];
    let net = Net::inside([&sides[0], &sides[1], &sides[2], &sides[3]]).unwrap();
    let down = hang(&net, &Hanging::new(DVec3::NEG_Z, 25.0), &never).unwrap();
    let up = hang(&net, &Hanging::new(DVec3::Z, 25.0), &never).unwrap();
    let least = down.net.points.iter().map(|p| p.z).fold(0.0, f64::min);
    assert!((least + 25.0).abs() < 1e-4, "{least}");
    assert!(down.forces.iter().all(|f| f.least > 0.0));
    for (a, b) in down.net.points.iter().zip(&up.net.points) {
        assert!((a.z + b.z).abs() < 1e-5 && (a.x - b.x).abs() < 1e-5);
    }
}

/// A sail with free edges between four masts: the edge cables are arcs of
/// radius `cable force / tension` where the sail is flat.
#[test]
fn edge_cables_of_a_flat_sail_are_arcs() {
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
    let c = [p(0.0, 0.0), p(100.0, 0.0), p(100.0, 100.0), p(0.0, 100.0)];
    let n = 21;
    let side = |a: usize| line(c[a], c[(a + 1) % 4], n);
    let sides = [side(0), side(1), side(2), side(3)];
    let mut net = Net::inside([&sides[0], &sides[1], &sides[2], &sides[3]]).unwrap();
    let at = |r: usize, k: usize| (r * n + k) as u32;
    let last = n - 1;
    for (m, f) in net.fixed.iter_mut().enumerate() {
        *f = [0, last].contains(&(m / n)) && [0, last].contains(&(m % n));
    }
    let edges: [Vec<u32>; 4] = [
        (0..n).map(|k| at(0, k)).collect(),
        (0..n).map(|k| at(last, k)).collect(),
        (0..n).map(|k| at(k, 0)).collect(),
        (0..n).map(|k| at(k, last)).collect(),
    ];
    let own = Film {
        cables: edges
            .map(|points| Cable {
                points,
                force: 200.0,
            })
            .to_vec(),
        ..Film::new(Tension::Even(2.0))
    };
    let found = film(&net, &own, &never).unwrap();
    // Radius 100 over a chord of 100: the arc is 13.397 deep.
    let deep = found.net.at(0, last / 2).y;
    println!("{deep} deep, {} rounds", found.rounds);
    assert!((deep - (100.0 - 7500f64.sqrt())).abs() < 0.05, "{deep}");
    let area = 1e4 - 4.0 * (PI / 6.0 - 3f64.sqrt() / 4.0) * 1e4;
    assert!(
        (found.area / area - 1.0).abs() < 0.003,
        "{} for {area}",
        found.area
    );
}

/// A span of 100 with a rise of 30, worked out apart from the code.
#[test]
fn the_chain_by_hand() {
    let c = hand::chain(100.0, 30.0).unwrap();
    assert!((c.length - 120.941_017).abs() < 1e-5 && (c.parameter - 45.944_707).abs() < 1e-5);
    assert!((c.pull[1] - 75.944_707).abs() < 1e-5);
    assert!(hand::chain(100.0, 0.0).is_none());
    // At the widest gap the smallest ring that carries a film is the ring.
    let widest = 0.5 * hand::widest_gap(1.0);
    let least = (1..4000)
        .map(|n| f64::from(n) * 1e-3)
        .map(|c| c * (widest / c).cosh());
    assert!((least.fold(f64::INFINITY, f64::min) - 1.0).abs() < 1e-5);
}

#[test]
fn what_makes_no_net_is_said() {
    let a = ring(10.0, 0.0, 12);
    assert_eq!(Net::between(&a, &a[1..], 5, true), Err(NetError::Unequal));
    let l = |a: DVec3, b: DVec3| line(a, b, 5);
    let (o, x, y) = (DVec3::ZERO, DVec3::X, DVec3::Y);
    let open = [l(o, x), l(x, x + y), l(x + y, y), l(y, o + 0.1 * x)];
    assert_eq!(
        Net::inside([&open[0], &open[1], &open[2], &open[3]]),
        Err(NetError::Open)
    );
    let mut net = Net::within(&a, 4).unwrap();
    net.fixed.fill(false);
    assert_eq!(film(&net, &even(), &never), Err(NetError::Fixed));
    let net = Net::within(&a, 4).unwrap();
    assert_eq!(
        film(&net, &Film::new(Tension::Even(0.0)), &never),
        Err(NetError::Value("the tension"))
    );
    assert_eq!(film(&net, &even(), &|| true), Err(NetError::Stopped));
}

/// Loads past all numbers: the moves are no numbers, which no round may take
/// for standing still.
#[test]
fn a_net_without_numbers_has_not_settled() {
    let net = Net::within(&ring(10.0, 0.0, 12), 4).unwrap();
    let mut hanging = Hanging::new(DVec3::new(0.0, 0.0, -1e150), 1.0);
    hanging.rise = None;
    hanging.density = 1e-200;
    assert!(hang(&net, &hanging, &never).is_err());
}
