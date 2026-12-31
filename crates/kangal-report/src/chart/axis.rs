// SPDX-License-Identifier: AGPL-3.0-or-later
//! The scale of an axis: its range, its ticks at round numbers and their labels.
//! Design note: docs/design/analysis-report.md.

use super::Axis;
use crate::number::{decimal, exponent10, superscript, Numbers};

/// A range smaller than this part of its values is a constant with rounding noise.
const FLAT: f64 = 1e-6;

/// Values are in the shown unit, not in the unit they were given in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Scale {
    pub lo: f64,
    pub hi: f64,
    pub log: bool,
    /// Value and label, rising.
    pub ticks: Vec<(f64, String)>,
    /// The common power of ten taken out of the labels.
    pub power: i32,
}

impl Scale {
    /// A scale over `values` with about `target` steps. With `zero`, zero is always on it.
    pub fn over(values: impl Iterator<Item = f64>, log: bool, zero: bool, target: usize) -> Scale {
        let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
        for v in values {
            min = min.min(v);
            max = max.max(v);
        }
        if min > max {
            (min, max) = if log { (1.0, 10.0) } else { (0.0, 1.0) };
        }
        if log {
            return Scale::log(min, max);
        }
        let flat = max - min <= FLAT * min.abs().max(max.abs());
        // Zero joins when it is about as near as the data is wide.
        if zero || flat || (min > 0.0 && min <= 0.5 * max) {
            min = min.min(0.0);
        }
        if zero || flat || (max < 0.0 && max >= 0.5 * min) {
            max = max.max(0.0);
        }
        if max == min {
            max = min + 1.0;
        }
        Scale::linear(min, max, target)
    }

    fn linear(min: f64, max: f64, target: usize) -> Scale {
        let raw = (max - min) / target.max(1) as f64;
        let mut k = exponent10(raw);
        let lead = raw / decimal(1.0, k);
        let mut m = 10.0;
        for step in [1.0, 2.0, 2.5, 5.0] {
            if lead <= step * (1.0 + 1e-9) {
                m = step;
                break;
            }
        }
        if m == 10.0 {
            m = 1.0;
            k += 1;
        }
        let step = decimal(m, k);
        // Whole numbers of steps, so ticks do not gather rounding errors.
        let first = (min / step + 1e-9).floor();
        let last = (max / step - 1e-9).ceil();
        let at = |i: f64| decimal(i * m, k);
        let (lo, hi) = (at(first), at(last));
        let size = exponent10(lo.abs().max(hi.abs()));
        let power = if (-3..5).contains(&size) {
            0
        } else {
            size.div_euclid(3) * 3
        };
        let places = (power - k + i32::from(m == 2.5)).max(0) as usize;
        let ticks = (0..=(last - first) as usize)
            .map(|n| {
                let i = first + n as f64;
                let shown = decimal(i * m, k - power);
                (at(i), minus(format!("{:.*}", places, shown + 0.0)))
            })
            .collect();
        Scale {
            lo,
            hi,
            log: false,
            ticks,
            power,
        }
    }

    fn log(min: f64, max: f64) -> Scale {
        let first = exponent10(min);
        let mut last = exponent10(max);
        if decimal(1.0, last) < max || last == first {
            last += 1;
        }
        let decades = last - first;
        let mut ticks = Vec::new();
        for k in first..=last {
            let stride = (decades + 7) / 8;
            if (k - first) % stride.max(1) == 0 {
                ticks.push((decimal(1.0, k), power_label(1, k)));
            }
            if decades <= 2 && k < last {
                for m in [2, 5] {
                    ticks.push((decimal(f64::from(m), k), power_label(m, k)));
                }
            }
        }
        Scale {
            lo: decimal(1.0, first),
            hi: decimal(1.0, last),
            log: true,
            ticks,
            power: 0,
        }
    }

    /// Where `v` stands: 0 at the low end, 1 at the high end.
    pub fn at(&self, v: f64) -> f64 {
        if self.log {
            (v.log10() - self.lo.log10()) / (self.hi.log10() - self.lo.log10())
        } else {
            (v - self.lo) / (self.hi - self.lo)
        }
    }

    /// The title of the axis: label, common power and unit.
    pub fn title(&self, axis: &Axis, numbers: &Numbers) -> String {
        let symbol = numbers.symbol(&axis.quantity);
        let power = match self.power {
            0 => String::new(),
            p => format!("10{}", superscript(p)),
        };
        let unit = match (power.is_empty(), symbol.is_empty()) {
            (true, true) => return axis.label.clone(),
            (false, false) => format!("{power}\u{a0}{symbol}"),
            _ => power + &symbol,
        };
        format!("{} [{unit}]", axis.label)
    }
}

/// `m * 10^k` on a logarithmic axis.
fn power_label(m: i32, k: i32) -> String {
    if (-3..5).contains(&k) {
        let places = (-k).max(0) as usize;
        format!("{:.*}", places, decimal(f64::from(m), k))
    } else if m == 1 {
        format!("10{}", superscript(k))
    } else {
        format!("{m}×10{}", superscript(k))
    }
}

/// The printed minus instead of the hyphen.
fn minus(text: String) -> String {
    text.replace('-', "−")
}
