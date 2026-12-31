// SPDX-License-Identifier: AGPL-3.0-or-later
//! The triangle against its own energy, a plane stretch and beam theory.

use crate::relax::relax;
use crate::shapes::{near, plain, quarter, strip};
use crate::sheet::Sheet;
use crate::{Mirror, YieldLaw};
use glam::DVec3;
use kangal_field::gauss;

#[test]
fn gauss_points_are_those_of_the_books() {
    let three = gauss(3);
    near(three[2][0], 0.6f64.sqrt(), 1e-14);
    near(three[0][1], 5.0 / 9.0, 1e-14);
    assert!(three[1][0].abs() < 1e-15);
    for n in 3..=9 {
        let sum: f64 = gauss(n).iter().map(|p| p[1] * p[0].powi(4)).sum();
        near(sum, 0.4, 1e-13);
    }
}

/// Elastic work of the sheet with its thickness taken as unchanged.
fn work(sheet: &Sheet) -> f64 {
    let of = |c: &crate::sheet::Cell| {
        let mut sum = 0.0;
        let pushed = sheet.look(c).unwrap();
        for (layer, p) in pushed.layers.iter().zip(&sheet.points) {
            let both = layer.stress.iter().zip(layer.strain);
            sum += 0.5 * p[1] * c.patch.area * both.map(|(s, e)| s * e).sum::<f64>();
        }
        sum
    };
    sheet.cells.iter().map(of).sum()
}

/// The forces are the slopes of the work, for a sheet stretched, sheared and
/// bent at once, at its edges and at its mirrors too.
#[test]
fn forces_are_the_slopes_of_the_work() {
    let (blank, metal) = (quarter(20.0, 4, 1.0), plain(1e9));
    let mut sheet = Sheet::new(&blank, &metal, 5, Some(1)).unwrap();
    for (n, p) in sheet.at.iter_mut().enumerate() {
        let (x, y) = (p.x, p.y);
        let jitter = 0.05 * (12.9898 * n as f64).sin();
        *p = DVec3::new(
            1.02 * x + 0.001 * x * y,
            0.99 * y,
            0.01 * x * x + 0.004 * y * y + jitter,
        );
    }
    let at = sheet.at.clone();
    let reset = |s: &mut Sheet| s.cells.iter_mut().for_each(|c| c.thinned = 1.0);
    let mut forces = vec![DVec3::ZERO; at.len()];
    sheet.resist(&mut forces).unwrap();
    reset(&mut sheet);
    for n in [0, 5, 11, at.len() - 3] {
        for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
            // Along a mirror only: across it the mirror image moves too.
            if sheet.keep_on(n, axis) != axis {
                continue;
            }
            let step = 1e-5;
            sheet.at[n] = at[n] + step * axis;
            let more = work(&sheet);
            sheet.at[n] = at[n] - step * axis;
            let less = work(&sheet);
            sheet.at[n] = at[n];
            let slope = (more - less) / (2.0 * step);
            let force = forces[n].dot(axis);
            assert!(
                (slope - force).abs() < 1e-3 * slope.abs().max(10.0),
                "{force} {slope}"
            );
        }
    }
}

/// A strip bent to an arc and let go springs back by its moment over its
/// stiffness: `s t²/4 (1 - (2 c / t)² / 3)`, `c` the half height that stays
/// elastic, `s = 2 Y / sqrt 3` where the strip cannot get narrower.
#[test]
fn a_bent_strip_springs_back_as_theory_says() {
    let (yields, thickness, radius) = (300.0, 1.0, 20.0);
    let metal = plain(yields);
    let mut blank = strip([20.0, 2.0], [20, 2], thickness);
    let mirror = |point, normal| Mirror { point, normal };
    blank.mirrors = vec![
        mirror([0.0, 0.0], [1.0, 0.0]),
        mirror([0.0, 0.0], [0.0, 1.0]),
        mirror([0.0, 2.0], [0.0, 1.0]),
    ];
    let mut sheet = Sheet::new(&blank, &metal, 9, Some(1)).unwrap();
    let flat = sheet.at.clone();
    let mut forces = vec![DVec3::ZERO; flat.len()];
    // In steps, as a tool would.
    for k in 1..=40 {
        let bend = f64::from(k) / 40.0 / radius;
        for (p, f) in sheet.at.iter_mut().zip(&flat) {
            let angle = f.x * bend;
            *p = DVec3::new(angle.sin() / bend, f.y, (1.0 - angle.cos()) / bend);
        }
        sheet.resist(&mut forces).unwrap();
    }
    assert!(relax(&mut sheet, None, &mut |_| true).unwrap());
    // From three points of the edge near the mirror.
    let bend = |a: usize| {
        let p = sheet.at[a * 3];
        2.0 * p.z / (p.x * p.x + p.z * p.z)
    };
    let e = metal.young / (1.0 - 0.09);
    let s = 2.0 * yields / 3f64.sqrt();
    let core = s / e * radius;
    let moment = 0.25 * s * thickness.powi(2) * (1.0 - (2.0 * core / thickness).powi(2) / 3.0);
    let back = 12.0 * moment / (e * thickness.powi(3));
    let start = sheet.at[0].z;
    println!("{} {} {back} {start}", bend(10), 1.0 / radius - bend(10));
    let got = sheet.at[30].z - start;
    let x = sheet.at[30].x;
    near(1.0 / radius - 2.0 * got / (x * x + got * got), back, 0.1);
}

/// Pulled evenly, the thickness goes by the volume, and a cut changes
/// nothing by itself.
#[test]
fn a_cut_keeps_the_strain() {
    let metal = plain(100.0);
    let blank = quarter(20.0, 6, 1.0);
    let mut sheet = Sheet::new(&blank, &metal, 5, Some(1)).unwrap();
    for p in &mut sheet.at {
        *p = DVec3::new(1.1 * p.x, 1.1 * p.y, 0.004 * (p.x * p.x + p.y * p.y));
    }
    let mut forces = vec![DVec3::ZERO; sheet.at.len()];
    for _ in 0..3 {
        sheet.resist(&mut forces).unwrap();
    }
    near(sheet.cells[0].thinned, 1.0 / 1.21, 0.01);
    let before: Vec<_> = (sheet.cells.iter())
        .map(|c| (c.patch.nodes, sheet.look(c).unwrap().layers[4].strain))
        .collect();
    let count = sheet.cells.len();
    sheet.trim(0, |p| p.x < 12.0);
    assert!(sheet.cells.len() < count);
    for c in &sheet.cells {
        let own = before.iter().find(|b| b.0[..3] == c.patch.nodes[..3]);
        let now = sheet.look(c).unwrap().layers[4].strain;
        for (a, b) in now.iter().zip(own.unwrap().1) {
            assert!((a - b).abs() < 1e-9, "{a} {b}");
        }
    }
    assert_eq!(metal.yields, YieldLaw::even());
}
