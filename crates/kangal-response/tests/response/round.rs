// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bladed wheel of 29 sectors with two masses each, blade and disc: the
//! model Lee, Castanier and Pierre (AIAA 2005-1990, section II) fitted to a
//! compressor wheel, with their numbers. The reduced model with both modes of
//! every number of waves must give what the equations of all 58 masses give.

use crate::near;
use kangal_response::round::{driven, largest, limit, scattered, swing, RoundModel, Unequal, Wave};
use kangal_response::{Complex, ResponseError};
use std::f64::consts::TAU;

const BLADES: usize = 29;
const ORDER: usize = 2;
/// The disc over the blade: mass, stiffness to the next sector, stiffness to
/// the ground. The blade alone has mass 1 and frequency 1.
const DISC: f64 = 374.20;
const NEXT: f64 = 2054.89;
const GROUND: f64 = 43.98;
const DAMPING: f64 = 0.001;

/// Both modes of `d` waves: the squares of the frequencies, and disc and
/// blade for a modal mass of 1.
fn tuned(d: usize) -> [(f64, [f64; 2]); 2] {
    let part = 1.0 - (TAU * d as f64 / BLADES as f64).cos();
    let k = (1.0 + GROUND + 2.0 * NEXT * part) / DISC;
    let off = -1.0 / DISC.sqrt();
    let (middle, half) = (0.5 * (k + 1.0), 0.5 * (k - 1.0));
    let away = half.hypot(off);
    [middle - away, middle + away].map(|square| {
        // (k - square) x + off y = 0 in coordinates of mass 1.
        let (x, y) = (-off, k - square);
        let size = x.hypot(y);
        (square, [x / size / DISC.sqrt(), y / size])
    })
}

/// The model of the waves; the force of 1 is on the blades.
fn model() -> (RoundModel, Vec<[f64; 2]>) {
    let mut waves = Vec::new();
    let mut shapes = Vec::new();
    for diameters in 0..=BLADES / 2 {
        for (omega2, shape) in tuned(diameters) {
            waves.push(Wave { diameters, omega2 });
            shapes.push(shape);
        }
    }
    // Only the spring of the blade deviates; the shapes are real.
    let bent = |i: usize| match i % 2 {
        0 => shapes[i / 2][1] - shapes[i / 2][0],
        _ => 0.0,
    };
    let n = 2 * waves.len();
    let model = RoundModel {
        count: BLADES,
        turning: Vec::new(),
        elastic: (0..n * n).map(|at| bent(at / n) * bent(at % n)).collect(),
        damping: DAMPING,
        stream: Default::default(),
        waves,
    };
    (model, shapes)
}

/// The blades of the whole wheel, all masses solved for by elimination.
fn whole(off: &[f64], omega: f64) -> Vec<Complex> {
    let n = 2 * BLADES;
    let mut a = vec![vec![Complex::ZERO; n + 1]; n];
    let loss = Complex::new(1.0, 2.0 * DAMPING);
    for i in 0..BLADES {
        let (next, before) = ((i + 1) % BLADES, (i + BLADES - 1) % BLADES);
        let blade = loss * ((1.0 + off[i]).powi(2) - 1.0);
        a[i][i] = loss * (1.0 + GROUND + 2.0 * NEXT) + blade + (-omega * omega * DISC).into();
        a[i][next] += loss * -NEXT;
        a[i][before] += loss * -NEXT;
        a[i][BLADES + i] = loss * -1.0 - blade;
        a[BLADES + i][i] = loss * -1.0 - blade;
        a[BLADES + i][BLADES + i] = loss + blade + (-omega * omega).into();
        a[BLADES + i][n] = Complex::turned(TAU * (ORDER * i) as f64 / BLADES as f64);
    }
    for k in 0..n {
        let own = a[k].clone();
        for (r, row) in a.iter_mut().enumerate() {
            if r != k {
                let part = row[k] / own[k];
                (k..=n).for_each(|c| row[c] = row[c] - part * own[c]);
            }
        }
    }
    (BLADES..n).map(|k| a[k][n] / a[k][k]).collect()
}

/// The blades of the reduced model.
fn reduced(model: &RoundModel, shapes: &[[f64; 2]], off: &[f64], omega: f64) -> Vec<Complex> {
    let force: Vec<Complex> = shapes.iter().map(|s| s[1].into()).collect();
    let wheel = Unequal::new(model, ORDER, &force, off).unwrap();
    let weights = wheel.answer(omega).unwrap();
    let blade = |j: usize| {
        let mut sum = Complex::ZERO;
        for ([re, _], s) in wheel.sector(&weights, j).iter().zip(shapes) {
            sum += *re * s[1];
        }
        sum
    };
    (0..BLADES).map(blade).collect()
}

#[test]
fn unequal_blades_answer_as_the_whole_wheel_does() {
    let (model, shapes) = model();
    let off = scattered(BLADES, 0.005, 3);
    for omega in [0.97, 0.99122, 1.0, 1.01, 1.07] {
        let [got, want] = [reduced(&model, &shapes, &off, omega), whole(&off, omega)];
        let size = want.iter().map(|x| x.amplitude()).fold(0.0, f64::max);
        for (g, w) in got.iter().zip(&want) {
            assert!((*g - *w).amplitude() < 1e-8 * size, "at {omega}");
        }
    }
}

/// Unequal blades swing more than equal ones, but not beyond the known
/// limit of a wheel with one motion per sector by much: here two veer.
#[test]
fn one_blade_of_an_unequal_wheel_swings_more() {
    let (model, shapes) = model();
    let force: Vec<Complex> = shapes.iter().map(|s| s[1].into()).collect();
    let d = driven(ORDER, BLADES);
    let block = model.block(d);
    let equal = |omega: f64| -> Result<f64, ResponseError> {
        let q = model.answer(ORDER, &force, omega)?;
        let mut sum = Complex::ZERO;
        for (q, i) in q.iter().zip(&block) {
            sum += *q * shapes[*i][1];
        }
        Ok(swing(&[sum, Complex::ZERO, Complex::ZERO]))
    };
    let own = model.frequencies(ORDER).unwrap();
    near("the first of two waves", own[0], 0.991_215_58, 1e-7);
    near("the second", own[1], 1.073_675_68, 1e-7);
    let (_, still) = largest([0.95, 1.05], 2e-4, equal).unwrap();
    let mut most = 0.0_f64;
    for seed in 1..=5 {
        let off = scattered(BLADES, 0.005, seed);
        let of = |omega: f64| -> Result<f64, ResponseError> {
            let all = reduced(&model, &shapes, &off, omega);
            Ok(all.iter().map(|x| x.amplitude()).fold(0.0, f64::max))
        };
        let (_, own) = largest([0.95, 1.05], 5e-4, of).unwrap();
        assert!(own > still, "{own} against {still}");
        most = most.max(own / still);
    }
    assert!(most > 1.2 && most < 1.2 * limit(BLADES), "{most}");
    near("the limit", limit(BLADES), 3.192_582_4, 1e-7);
}
