// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the sheet through a net of points and of the places of curves
//! opposite each other (docs/design/form-finding.md).

use super::tests_depth::{arc, line, off, open, round};
use super::*;
use crate::check::check_sheet;
use crate::measure::sheet_properties;
use std::f64::consts::{PI, TAU};

fn circle(r: f64, z: f64, start: f64) -> Chain {
    let (o, x, y) = (DVec3::Z * z, DVec3::X, DVec3::Y);
    round(vec![arc(o, x, y, r, start, start + TAU)])
}

fn square(half: f64, z: f64) -> Chain {
    let p = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(x, y)| DVec3::new(half * x, half * y, z));
    round((0..4).map(|k| line(p[k], p[(k + 1) % 4])).collect())
}

/// A net between two closed curves whose rows are moved by `bow`.
fn between(a: &Chain, b: &Chain, bow: impl Fn(DVec3, f64) -> DVec3) -> Solid {
    let [a, b] = matched(a, b).unwrap();
    let pair = paired(&a, &b, 48).unwrap();
    let [mut p, mut q] = pair.sides.each_ref().map(Paced::points);
    p.pop();
    q.pop();
    let rows = 25;
    let points: Vec<DVec3> = (0..rows)
        .flat_map(|r| {
            let t = r as f64 / (rows - 1) as f64;
            let row: Vec<DVec3> = p
                .iter()
                .zip(&q)
                .map(|(p, q)| bow(p.lerp(*q, t), t))
                .collect();
            row
        })
        .collect();
    let sheet = netted(&Netting {
        points: &points,
        wide: p.len(),
        round: true,
        smooth: pair.smooth,
        creases: [&pair.breaks, &[]],
        held: [Some(&pair.sides[0]), Some(&pair.sides[1]), None, None],
    })
    .unwrap();
    assert_eq!(check_sheet(&sheet), Ok(()));
    sheet
}

/// The catenoid between two rings, one of them started elsewhere and run
/// the other way.
#[test]
fn a_net_between_rings_becomes_one_round_sheet() {
    let (h, c) = (20.0f64, 40.0f64);
    let r = c * (h / c).cosh();
    let turned = circle(r, h, 1.0).reversed();
    let sheet = between(&circle(r, -h, 0.0), &turned, |p, _| {
        let own = c * (p.z / c).cosh() / p.truncate().length();
        DVec3::new(p.x * own, p.y * own, p.z)
    });
    assert_eq!(sheet.faces.len(), 2);
    let want = TAU * c * (h + c * (h / c).sinh() * (h / c).cosh());
    let area = sheet_properties(&sheet).unwrap().area;
    println!("area {area} for {want}");
    assert!((area / want - 1.0).abs() < 1e-5);
    for k in 0..36 {
        let a = TAU * f64::from(k) / 36.0;
        for (radius, z) in [(r, -h), (c, 0.0), (r, h)] {
            let p = DVec3::new(radius * a.cos(), radius * a.sin(), z);
            assert!(off(&sheet, p) < 1e-3, "{p}");
        }
    }
}

/// A round neck on a square foot: four faces that meet at the corners.
#[test]
fn a_square_and_a_ring_share_the_places_of_the_corners() {
    let foot = square(40.0, 0.0);
    let neck = circle(20.0, 50.0, 0.3);
    let sheet = between(&foot, &neck, |p, _| p);
    assert_eq!(sheet.faces.len(), 4);
    for x in [-40.0, -13.0, 0.0, 25.0, 40.0] {
        assert!(off(&sheet, DVec3::new(x, 40.0, 0.0)) < 1e-3);
    }
}

#[test]
fn corners_that_do_not_match_are_refused() {
    let p = |k: usize| {
        DVec3::new(30.0, 0.0, 50.0) * (TAU * k as f64 / 3.0).cos()
            + DVec3::new(0.0, 30.0, 0.0) * (TAU * k as f64 / 3.0).sin()
    };
    let three = round((0..3).map(|k| line(p(k), p((k + 1) % 3))).collect());
    let four = square(40.0, 0.0);
    assert_eq!((corner_count(&three), corner_count(&four)), (3, 4));
    let [a, b] = matched(&four, &three).unwrap();
    assert!(matches!(paired(&a, &b, 24), Err(SurfError::CornersApart)));
    let straight = open(vec![line(DVec3::ZERO, DVec3::X)]);
    assert!(matches!(
        matched(&four, &straight),
        Err(SurfError::OpenAndClosed)
    ));
}

/// A saddle over a square: `z = x y / 100`, its sides straight.
#[test]
fn a_net_inside_four_sides_ends_on_them() {
    let at = |x: f64, y: f64| DVec3::new(x, y, x * y / 100.0);
    let p = [at(0.0, 0.0), at(60.0, 0.0), at(60.0, 60.0), at(0.0, 60.0)];
    let boundary = round((0..4).map(|k| line(p[k], p[(k + 1) % 4])).collect());
    let [a, b, c, d] = sides_of(&boundary).unwrap();
    let across = paired(&a, &c.reversed(), 12).unwrap();
    let up = paired(&d.reversed(), &b, 12).unwrap();
    let points: Vec<DVec3> = (0..13)
        .flat_map(|j| (0..13).map(move |i| at(5.0 * f64::from(i), 5.0 * f64::from(j))))
        .collect();
    let sheet = netted(&Netting {
        points: &points,
        wide: 13,
        round: false,
        smooth: false,
        creases: [&[], &[]],
        held: [
            Some(&across.sides[0]),
            Some(&across.sides[1]),
            Some(&up.sides[0]),
            Some(&up.sides[1]),
        ],
    })
    .unwrap();
    assert_eq!(check_sheet(&sheet), Ok(()));
    assert_eq!(sheet.faces.len(), 1);
    for (x, y) in [(31.0, 0.0), (60.0, 7.0), (22.0, 41.0), (0.0, 58.0)] {
        assert!(off(&sheet, at(x, y)) < 1e-6);
    }
}

/// The part of a ball over a ring, from a net that has the ring cut into
/// four sides.
#[test]
fn a_dome_over_a_ring_ends_on_it() {
    let (ball, r) = (50.0f64, 30.0f64);
    let down = (ball * ball - r * r).sqrt();
    let [a, b, c, d] = sides_of(&circle(r, 0.0, 0.0)).unwrap();
    let across = paired(&a, &c.reversed(), 24).unwrap();
    let up = paired(&d.reversed(), &b, 24).unwrap();
    let [low, high] = across.sides.each_ref().map(Paced::points);
    let [left, right] = up.sides.each_ref().map(Paced::points);
    let points: Vec<DVec3> = (0..25)
        .flat_map(|j| {
            let v = j as f64 / 24.0;
            let row: Vec<DVec3> = (0..25)
                .map(|i| {
                    let u = i as f64 / 24.0;
                    let corners = low[0].lerp(low[24], u).lerp(high[0].lerp(high[24], u), v);
                    let p = low[i].lerp(high[i], v) + left[j].lerp(right[j], u) - corners;
                    let up = (ball * ball - p.truncate().length_squared()).sqrt() - down;
                    DVec3::new(p.x, p.y, up)
                })
                .collect();
            row
        })
        .collect();
    let sheet = netted(&Netting {
        points: &points,
        wide: 25,
        round: false,
        smooth: false,
        creases: [&[], &[]],
        held: [
            Some(&across.sides[0]),
            Some(&across.sides[1]),
            Some(&up.sides[0]),
            Some(&up.sides[1]),
        ],
    })
    .unwrap();
    assert_eq!(check_sheet(&sheet), Ok(()));
    let area = sheet_properties(&sheet).unwrap().area;
    let want = TAU * ball * (ball - down);
    println!("area {area} for {want}");
    assert!((area / want - 1.0).abs() < 1e-3);
    for k in 0..24 {
        let a = PI * f64::from(k) / 12.0;
        assert!(off(&sheet, DVec3::new(r * a.cos(), r * a.sin(), 0.0)) < 1e-3);
    }
}
