// SPDX-License-Identifier: AGPL-3.0-or-later
//! A measured or computed curve without its high tones, as crash and drop tests
//! are read: the low pass filter of a channel class. It runs forwards and
//! backwards, so a peak stays where it is. Design: `docs/design/impact-cases.md`,
//! "The force through a filter".

use std::f64::consts::{PI, SQRT_2};

/// `5/3 (sqrt(2) - 1)^(-1/4)`: with it both passes together leave `1/sqrt(2)`
/// at 5/3 of the class.
const EDGE: f64 = 2.0775;
/// Points must lie so close, as a part of the period of the class.
const POINTS: f64 = 10.0;

/// The longest distance of the points, s, at which a class (Hz) can be used.
pub fn longest_step(class: f64) -> f64 {
    1.0 / (POINTS * class)
}

/// `values`, evenly `step` apart (s), through the filter of `class`, Hz. `None`
/// when the points are too far apart for it, or a number is not usable.
pub fn filtered(values: &[f64], step: f64, class: f64) -> Option<Vec<f64>> {
    let positive = |v: f64| v > 0.0 && v.is_finite();
    if !positive(step) || !positive(class) || step > longest_step(class) * (1.0 + 1e-9) {
        return None;
    }
    if !values.iter().all(|v| v.is_finite()) {
        return None;
    }
    let of = Coefficients::of(step, class);
    let mut out = values.to_vec();
    of.pass(&mut out);
    out.reverse();
    of.pass(&mut out);
    out.reverse();
    Some(out)
}

struct Coefficients {
    a0: f64,
    b1: f64,
    b2: f64,
}

impl Coefficients {
    fn of(step: f64, class: f64) -> Coefficients {
        let wa = (PI * EDGE * class * step).tan();
        let d = 1.0 + SQRT_2 * wa + wa * wa;
        Coefficients {
            a0: wa * wa / d,
            b1: -2.0 * (wa * wa - 1.0) / d,
            b2: (-1.0 + SQRT_2 * wa - wa * wa) / d,
        }
    }

    /// Before the first point the curve had its value.
    fn pass(&self, x: &mut [f64]) {
        let Some(&first) = x.first() else { return };
        let (mut x1, mut x2, mut y1, mut y2) = (first, first, first, first);
        for x in x {
            let now = *x;
            let y = self.a0 * (now + 2.0 * x1 + x2) + self.b1 * y1 + self.b2 * y2;
            (x2, x1, y2, y1) = (x1, now, y1, y);
            *x = y;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f64 = 1e-5;

    #[test]
    fn the_coefficients_of_class_180() {
        let own = Coefficients::of(STEP, 180.0);
        assert!((own.a0 - 1.3575359e-4).abs() < 1e-10);
        assert!((own.b1 - 1.96677466).abs() < 1e-7);
        assert!((own.b2 + 0.96731768).abs() < 1e-7);
    }

    /// At 5/3 of its class a sine keeps 1/sqrt(2) of its height.
    #[test]
    fn a_sine_at_the_edge() {
        let all: Vec<f64> = (0..40_000)
            .map(|i| (2.0 * PI * 300.0 * STEP * f64::from(i)).sin())
            .collect();
        let out = filtered(&all, STEP, 180.0).unwrap();
        let most = out[15_000..25_000]
            .iter()
            .copied()
            .fold(0.0, kangal_field::larger);
        assert!((most - 0.70712).abs() < 1e-4, "{most}");
    }

    /// A half sine 100 high and 3 ms long, by class; its area stays.
    #[test]
    fn a_pulse_by_class() {
        let count = 30_000;
        let all: Vec<f64> = (0..count)
            .map(|i| {
                let t = STEP * f64::from(i - count / 2);
                match (0.0..=3e-3).contains(&t) {
                    true => 100.0 * (PI * t / 3e-3).sin(),
                    false => 0.0,
                }
            })
            .collect();
        for (class, want) in [
            (60.0, 47.999),
            (180.0, 92.594),
            (600.0, 99.965),
            (1000.0, 99.996),
        ] {
            let out = filtered(&all, STEP, class).unwrap();
            let most = out.iter().copied().fold(0.0, kangal_field::larger);
            assert!((most - want).abs() < 0.01, "{class}: {most}");
            let area = |v: &[f64]| v.iter().sum::<f64>();
            assert!((area(&out) / area(&all) - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn points_too_far_apart_are_refused() {
        assert!(filtered(&[0.0; 9], 2.0 * longest_step(600.0), 600.0).is_none());
        assert!(filtered(&[f64::NAN; 9], STEP, 600.0).is_none());
        assert_eq!(filtered(&[], STEP, 600.0), Some(Vec::new()));
    }
}
