// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shapes laid flat.

use crate::flatten;
use crate::shapes::{aluminium, near, quarter};
use crate::YieldLaw;

/// A quarter of a disc in rings, lifted by `height(radius)`.
fn lifted(radius: f64, n: u32, height: impl Fn(f64) -> [f64; 2]) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let own = quarter(radius, n, 1.0);
    let at = |p: &[f64; 2]| {
        let r = p[0].hypot(p[1]);
        let [out, z] = height(r);
        let part = if r > 0.0 { out / r } else { 0.0 };
        [p[0] * part, p[1] * part, z]
    };
    (own.points.iter().map(at).collect(), own.triangles)
}

#[test]
fn a_flat_piece_stays_as_it_is() {
    let (points, triangles) = lifted(10.0, 6, |r| [r, 3.0]);
    let metal = aluminium(YieldLaw::even());
    let flat = flatten(&points, &triangles, 1.0, &metal, 1.0, &mut |_| true).unwrap();
    assert!(flat.settled);
    for (p, q) in flat.points.iter().zip(&points) {
        assert!((p[0] - q[0]).hypot(p[1] - q[1]) < 0.02, "{p:?} {q:?}");
    }
    assert!(flat.thickness.iter().all(|t| (t - 1.0).abs() < 2e-3));
}

/// The whole disc: the quarter four times, joined where they meet.
fn around(radius: f64, n: u32, height: impl Fn(f64) -> [f64; 2]) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let (own, sides) = lifted(radius, n, height);
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut triangles = Vec::new();
    for turn in 0..4 {
        let place = |p: &[f64; 3]| match turn {
            0 => *p,
            1 => [-p[1], p[0], p[2]],
            2 => [-p[0], -p[1], p[2]],
            _ => [p[1], -p[0], p[2]],
        };
        let numbers: Vec<u32> = (own.iter().map(place))
            .map(|p| {
                let same = |q: &[f64; 3]| (0..3).all(|k| (p[k] - q[k]).abs() < 1e-9);
                let found = points.iter().position(same).unwrap_or_else(|| {
                    points.push(p);
                    points.len() - 1
                });
                found as u32
            })
            .collect();
        triangles.extend(sides.iter().map(|t| t.map(|n| numbers[n as usize])));
    }
    (points, triangles)
}

/// A cup with a flat bottom and an upright wall, against its closed form.
#[test]
fn a_cup_comes_from_the_disc_worked_out_by_hand() {
    let (bottom, wall) = (10.0, 8.0);
    let (points, triangles) = around(bottom + wall, 16, |r| match r <= bottom {
        true => [r, 0.0],
        false => [bottom, r - bottom],
    });
    let metal = aluminium(YieldLaw::even());
    let flat = flatten(&points, &triangles, 1.0, &metal, 1.0, &mut |_| true).unwrap();
    let area = std::f64::consts::PI * (bottom * bottom + 2.0 * bottom * wall);
    // Nothing pulls at the free wall, so it is pressed around only and gets
    // thicker by the root of that; the bottom keeps its thickness. A ring of
    // the blank of radius u times that of the bottom then makes the wall at
    // the height 2/3 (u^1.5 - 1), also in bottoms.
    let out = (1.0 + 1.5 * wall / bottom).powf(2.0 / 3.0);
    let blank = std::f64::consts::PI * (out * bottom).powi(2);
    println!("{} {blank} {area}", flat.area);
    assert!(flat.settled);
    near(flat.area, blank, 0.03);
    let rim = flat.outline[0].iter().map(|n| *n as usize);
    for n in rim {
        near(flat.minor[n], -out.ln(), 0.05);
        near(flat.thickness[n], out.sqrt(), 0.03);
    }
    assert_eq!(flat.outline.len(), 1);
}

#[test]
fn faces_of_both_sides_are_refused() {
    let (points, mut triangles) = lifted(10.0, 2, |r| [r, 0.0]);
    let turned: Vec<_> = triangles.iter().map(|t| [t[0], t[2], t[1]]).collect();
    triangles.extend(turned);
    let metal = aluminium(YieldLaw::even());
    let got = flatten(&points, &triangles, 1.0, &metal, 1.0, &mut |_| true);
    let said = got.unwrap_err().to_string();
    assert!(said.contains("pick those of one side"), "{said}");
}
