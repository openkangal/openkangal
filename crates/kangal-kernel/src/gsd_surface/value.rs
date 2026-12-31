// SPDX-License-Identifier: AGPL-3.0-or-later
//! A length or an angle that may run along a sweep's spine
//! (docs/design/gsd-depth.md §3).

use std::fmt;
use std::sync::Arc;

/// A function of the share of the spine, `0..1`.
pub type LawFn = Arc<dyn Fn(f64) -> f64 + Send + Sync>;

/// A value along the spine.
#[derive(Clone)]
pub enum Value {
    Constant(f64),
    /// From the first to the second in proportion to the length.
    Linear(f64, f64),
    /// From the first to the second by a smooth step, flat at both ends.
    SType(f64, f64),
    Law(LawFn),
}

impl Value {
    /// The value at the share `x` of the spine's length.
    pub fn at(&self, x: f64) -> f64 {
        let x = x.clamp(0.0, 1.0);
        match self {
            Value::Constant(a) => *a,
            Value::Linear(a, b) => a + (b - a) * x,
            Value::SType(a, b) => a + (b - a) * x * x * (3.0 - 2.0 * x),
            Value::Law(f) => f(x),
        }
    }

    /// The value through (share, value) places, in order: between two of them
    /// it never leaves what they give, outside them it stays (Fritsch and
    /// Carlson 1980).
    pub fn through(mut places: Vec<(f64, f64)>) -> Value {
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        places.dedup_by(|a, b| a.0 - b.0 <= 1e-9);
        let n = places.len();
        match n {
            0 => return Value::Constant(0.0),
            1 => return Value::Constant(places[0].1),
            _ => {}
        }
        let secant: Vec<f64> = (places.windows(2))
            .map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0))
            .collect();
        let mut slope: Vec<f64> = (0..n)
            .map(|k| match k {
                0 => secant[0],
                _ if k == n - 1 => secant[n - 2],
                _ if secant[k - 1] * secant[k] <= 0.0 => 0.0,
                _ => 0.5 * (secant[k - 1] + secant[k]),
            })
            .collect();
        for (k, d) in secant.iter().enumerate() {
            if *d == 0.0 {
                (slope[k], slope[k + 1]) = (0.0, 0.0);
                continue;
            }
            let size = (slope[k] / d).hypot(slope[k + 1] / d);
            if size > 3.0 {
                slope[k] *= 3.0 / size;
                slope[k + 1] *= 3.0 / size;
            }
        }
        Value::Law(Arc::new(move |x| {
            if x <= places[0].0 {
                return places[0].1;
            }
            if x >= places[n - 1].0 {
                return places[n - 1].1;
            }
            let k = places.partition_point(|p| p.0 <= x) - 1;
            let ((x0, a), (x1, b)) = (places[k], places[k + 1]);
            let h = x1 - x0;
            let t = (x - x0) / h;
            let s = 1.0 - t;
            let y = a * (1.0 + 2.0 * t) * s * s
                + slope[k] * h * t * s * s
                + b * (3.0 - 2.0 * t) * t * t
                - slope[k + 1] * h * s * t * t;
            // Rounding must not take it past what the places give either.
            y.clamp(a.min(b), a.max(b))
        }))
    }

    /// Is it zero all along?
    pub(super) fn is_zero(&self) -> bool {
        (0..=16).all(|k| self.at(f64::from(k) / 16.0) == 0.0)
    }
}

impl Default for Value {
    fn default() -> Value {
        Value::Constant(0.0)
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Constant(a) => write!(f, "Constant({a})"),
            Value::Linear(a, b) => write!(f, "Linear({a}, {b})"),
            Value::SType(a, b) => write!(f, "SType({a}, {b})"),
            Value::Law(_) => write!(f, "Law"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_at_places_are_met_and_not_overshot() {
        let v = Value::through(vec![(0.5, 10.0), (0.2, 2.0), (0.8, 10.0)]);
        for (x, y) in [
            (0.0, 2.0),
            (0.2, 2.0),
            (0.5, 10.0),
            (0.7, 10.0),
            (1.0, 10.0),
        ] {
            assert!((v.at(x) - y).abs() < 1e-12, "{x}");
        }
        let mut last = 0.0;
        for k in 0..=100 {
            let now = v.at(f64::from(k) / 100.0);
            assert!(now >= last && now <= 10.0 + 1e-12);
            last = now;
        }
        assert_eq!(Value::through(vec![(0.3, 7.0)]).at(0.9), 7.0);
        // A straight line stays one.
        let line = Value::through(vec![(0.0, 1.0), (0.4, 1.8), (1.0, 3.0)]);
        assert!((line.at(0.7) - 2.4).abs() < 1e-12);
    }
}
