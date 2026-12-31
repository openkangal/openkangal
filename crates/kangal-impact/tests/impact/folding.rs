// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tube that folds up under a slow push, against open literature
//! (docs/design/walls-in-a-blow.md, "Known answers").

use crate::parts::{balanced, follow, told, DENSITY, YOUNG};
use kangal_fe::nonlinear::{Hardening, Law};
use kangal_impact::{Ending, Hold, Settings, Study, Wall};
use kangal_response::{Curve, Interpolation};
use std::f64::consts::TAU;

const STRENGTH: f64 = 200.0;
const THICK: f64 = 1.5;
/// Of the middle of the wall.
const ACROSS: f64 = 48.5;
const LONG: f64 = 100.0;
const AROUND: u32 = 50;
const ROWS: u32 = 38;
/// mm/s: a hundredth of what the folds could follow.
const SPEED: f64 = 5000.0;

/// Rows of even triangles. The third row from the top stands out by a tenth of the
/// wall, so that the first fold begins there.
fn tube() -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let mut points = Vec::new();
    for j in 0..=ROWS {
        let out = if j == ROWS - 3 { 0.1 * THICK } else { 0.0 };
        let r = 0.5 * ACROSS + out;
        for i in 0..AROUND {
            let turn = f64::from(i) + 0.5 * f64::from(j % 2);
            let (sin, cos) = (TAU * turn / f64::from(AROUND)).sin_cos();
            points.push([r * cos, r * sin, LONG * f64::from(j) / f64::from(ROWS)]);
        }
    }
    let node = |j: u32, i: u32| j * AROUND + i % AROUND;
    let mut triangles = Vec::new();
    for j in 0..ROWS {
        for i in 0..AROUND {
            let (a, b) = (node(j, i), node(j, i + 1));
            let (c, d) = (node(j + 1, i), node(j + 1, i + 1));
            match j % 2 {
                0 => triangles.extend([[a, b, c], [b, d, c]]),
                _ => triangles.extend([[a, b, d], [a, d, c]]),
            }
        }
    }
    (points, triangles)
}

/// The mean push while it folds, from the work of what pushes. There is no exact
/// answer. For a metal that yields at `s` and hardens no more:
///
/// * `6 s t sqrt(D t)`, 15.4 kN here: J. M. Alexander, "An approximate analysis of the
///   collapse of thin cylindrical shells under axial loading", Quarterly Journal of
///   Mechanics and Applied Mathematics 13 (1960) 10-15. Its folds go outwards only, and
///   it is known to lie below measured values;
/// * `72.3 (D / t)^0.32 s t² / 4`, 24.7 kN here: a line through 70 slow tests, round and
///   other folds alike, of S. R. Guillow, G. Lu and R. H. Grzebieta, "Quasi-static axial
///   compression of thin-walled circular aluminium tubes", International Journal of
///   Mechanical Sciences 43 (2001) 2103-2123. Those tubes were of a metal that hardens a
///   little, so it lies above this one.
///
/// The computed push has to lie between both, a tenth of the first one below it
/// allowed.
#[test]
#[ignore = "long: a tube folds up in some 30 000 steps"]
fn a_tube_folds_with_the_push_of_the_literature() {
    let law = Law::Plastic {
        young: YOUNG,
        poisson: 0.3,
        hardening: Hardening::ideal(STRENGTH),
    };
    let (points, triangles) = tube();
    let count = points.len() as u32;
    let wall = Wall::new("tube", (points, triangles), THICK, law, DENSITY);
    // 60 mm of the 100.
    let mut study = Study::new(
        Vec::new(),
        Settings {
            samples: 600,
            ..Settings::until(0.0122)
        },
    );
    study.walls.push(wall);
    // Against itself, where folds lie on each other.
    study.itself = true;
    let begins = vec![[0.0, 0.0], [4e-4, SPEED], [1.0, SPEED]];
    study
        .curves
        .push(Curve::new(begins, Interpolation::Linear).unwrap());
    for i in 0..AROUND {
        for (node, speed) in [(i, None), (count - 1 - i, Some(0))] {
            for axis in 0..3 {
                let mut direction = [0.0; 3];
                direction[axis] = if axis == 2 { -1.0 } else { 1.0 };
                study.holds.push(Hold {
                    body: 0,
                    node,
                    direction,
                    // Only down.
                    speed: speed.filter(|_| axis == 2),
                });
            }
        }
    }
    let out = follow(&study);
    assert_eq!(out.ending, Ending::Complete);
    balanced(&out, 0.03);
    // How far the end has gone.
    let way = |time: f64| SPEED * (time - 2e-4);
    let work = |from: f64| {
        let at = out.history.iter().find(|h| way(h.time) >= from);
        let h = at.expect("it goes so far");
        (way(h.time), h.energies.loads - h.energies.kinetic)
    };
    // Behind the first peak, before all is folded.
    let (from, to) = (work(12.0), work(55.0));
    let mean = (to.1 - from.1) / (to.0 - from.0);
    let low = 6.0 * STRENGTH * THICK * (ACROSS * THICK).sqrt();
    let high = 72.3 * (ACROSS / THICK).powf(0.32) * STRENGTH * THICK * THICK / 4.0;
    told("mean push against folds outwards", mean, low);
    told("mean push against tests", mean, high);
    assert!(mean > 0.9 * low && mean < high, "{mean} N");
}
