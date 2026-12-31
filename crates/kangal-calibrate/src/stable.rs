// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a law of rubber is stable: a further strain needs a further stress
//! (Drucker), in every direction of the sheet, not only along the pull.

use crate::reading::Mode;
use crate::rubber::pull;
use kangal_matdata::RubberAt;

/// Is it stable at stretches that keep the volume?
fn holds(law: &RubberAt, l: [f64; 3]) -> bool {
    const STEP: f64 = 1e-5;
    // The two stresses against the third axis, over the two logarithmic
    // strains; the third strain follows.
    let at = |a: f64, b: f64| {
        let e = [a.exp(), b.exp(), (-a - b).exp()];
        let l = [l[0] * e[0], l[1] * e[1], l[2] * e[2]];
        [pull(law, l, [0, 2]), pull(law, l, [1, 2])]
    };
    let slope = |a: f64, b: f64| {
        let (up, down) = (at(a * STEP, b * STEP), at(-a * STEP, -b * STEP));
        [0, 1].map(|k| (up[k] - down[k]) / (2.0 * STEP))
    };
    let (x, y) = (slope(1.0, 0.0), slope(0.0, 1.0));
    let size = law.shear();
    x[0] > 1e-6 * size && x[0] * y[1] - x[1] * y[0] > 1e-9 * size * size
}

/// The strains from the smallest to the largest between which it holds
/// without a gap, starting from no strain.
pub(crate) fn range(law: &RubberAt, mode: Mode) -> [f64; 2] {
    const STEPS: usize = 200;
    let (least, most) = match mode {
        Mode::Shear => (-9.0f64, 9.0f64),
        _ => (-0.8, 9.0),
    };
    let reach = |end: f64| {
        let mut last = 0.0;
        for k in 1..=STEPS {
            // Even steps of the stretch's logarithm.
            let part = k as f64 / STEPS as f64;
            let strain = match mode {
                Mode::Shear => end * part,
                _ => (part * end.ln_1p()).exp_m1(),
            };
            if !holds(law, mode.stretches(strain)) {
                break;
            }
            last = strain;
        }
        last
    };
    [reach(least), reach(most)]
}
