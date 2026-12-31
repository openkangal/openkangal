// SPDX-License-Identifier: AGPL-3.0-or-later
//! The scale of a picture: which value gets which colour, smooth or in
//! bands, in even steps or even factors, and what is written beside it.

use super::values::Values;
use crate::analysis::Colours;
use crate::command::Legend;
use crate::units::{NumberFormat, Quantity as Q};

/// How many steps the scale beside a smooth picture has.
const STEPS: u32 = 8;
/// From a value that reaches down to zero a scale of factors spans this
/// many decades.
const DECADES: i32 = 4;

/// The colours of a scale, from its smallest value (blue) to its largest
/// (red).
const STOPS: [[f64; 3]; 5] = [
    [24.0, 52.0, 190.0],
    [30.0, 175.0, 215.0],
    [70.0, 190.0, 80.0],
    [245.0, 205.0, 40.0],
    [215.0, 40.0, 30.0],
];

/// The colour at `t` of the way along the scale, 0 to 1.
fn ramp(t: f64) -> [u8; 3] {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    } * 4.0;
    let i = (t.floor() as usize).min(3);
    let f = t - i as f64;
    std::array::from_fn(|k| (STOPS[i][k] + (STOPS[i + 1][k] - STOPS[i][k]) * f).round() as u8)
}

/// Which value gets which colour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Scale {
    /// The value of the first and the last colour.
    pub(crate) range: [f64; 2],
    bands: Option<u32>,
    log: bool,
    /// Red is at the smallest value.
    turned: bool,
}

impl Scale {
    /// The scale over `all`, unless `colours` has a range of its own: from
    /// zero for a value that is never negative.
    pub(super) fn over(
        all: impl Iterator<Item = f64>,
        values: &Values,
        colours: &Colours,
    ) -> Scale {
        let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
        for v in all.filter(|v| v.is_finite()) {
            (least, most) = (least.min(v), most.max(v));
        }
        if least > most {
            (least, most) = (0.0, 0.0);
        }
        if values.is_size && !(colours.log && least > 0.0) {
            least = 0.0;
        }
        let range = colours.range.unwrap_or([least, most]);
        // Factors need values above zero.
        let log = colours.log && range[1] > 0.0;
        let floor = range[1] * 10f64.powi(-DECADES);
        Scale {
            range: if log {
                [range[0].max(floor), range[1]]
            } else {
                range
            },
            bands: colours.bands,
            log,
            turned: values.small_is_bad,
        }
    }

    /// An even scale; `turned`: red is at the smallest value.
    pub(crate) fn even(range: [f64; 2], turned: bool) -> Scale {
        Scale {
            range,
            turned,
            ..Scale::default()
        }
    }

    /// Takes in the range of `other`.
    pub(super) fn widen(&mut self, other: &Scale) {
        self.range[0] = self.range[0].min(other.range[0]);
        self.range[1] = self.range[1].max(other.range[1]);
    }

    /// Where `v` is on the scale, 0 to 1 within it.
    fn part(&self, v: f64) -> f64 {
        let [lo, hi] = self.range;
        if hi <= lo {
            return 0.0;
        }
        if self.log {
            return (v.max(f64::MIN_POSITIVE) / lo).ln() / (hi / lo).ln();
        }
        (v - lo) / (hi - lo)
    }

    /// The value at `t` of the way along it.
    fn value(&self, t: f64) -> f64 {
        let [lo, hi] = self.range;
        if self.log {
            lo * (hi / lo).powf(t)
        } else {
            lo + (hi - lo) * t
        }
    }

    /// The colour of `v`; `inside` is a value of the same triangle, which
    /// says which band a value on a border belongs to.
    pub(crate) fn colour(&self, v: f64, inside: f64) -> [u8; 3] {
        let t = match self.bands {
            Some(n) => self.band_middle(self.part(inside), n),
            None => self.part(v),
        };
        self.turn(t)
    }

    /// The middle of the band `t` is in.
    fn band_middle(&self, t: f64, bands: u32) -> f64 {
        let n = f64::from(bands);
        ((t * n).floor().clamp(0.0, n - 1.0) + 0.5) / n
    }

    fn turn(&self, t: f64) -> [u8; 3] {
        ramp(if self.turned { 1.0 - t } else { t })
    }

    /// The values where the colours change their course: triangles divided
    /// there are coloured right by their corners.
    pub(super) fn borders(&self) -> Vec<f64> {
        if self.range[0] >= self.range[1] {
            return Vec::new();
        }
        // Outside the range the colour stays, so its ends are borders too.
        let steps = match (self.bands, self.log) {
            (Some(n), _) => n,
            (None, false) => STOPS.len() as u32 - 1,
            // Between corners the value runs straight, not its logarithm.
            (None, true) => 2 * STEPS,
        };
        (0..=steps)
            .map(|i| self.value(f64::from(i) / f64::from(steps)))
            .collect()
    }

    /// What is written beside the picture; `title` says what the colours
    /// are.
    pub(crate) fn legend(&self, title: &str, q: Q, f: &NumberFormat) -> Legend {
        let steps = self.bands.unwrap_or(STEPS);
        let level = |i: u32| f64::from(i) / f64::from(steps);
        let label = |i: u32| {
            let v = self.value(level(i));
            // Rounding of a zero in the middle of the range.
            let small = v.abs() < 1e-9 * (self.range[1] - self.range[0]).abs();
            f.result_number(q, if small { 0.0 } else { v })
        };
        Legend {
            title: match f.result_suffix(q).trim_start() {
                "" => title.to_owned(),
                unit => format!("{title} ({unit})"),
            },
            bands: (0..steps)
                .map(|i| self.turn((level(i) + level(i + 1)) / 2.0))
                .collect(),
            labels: (0..=steps).map(label).collect(),
        }
    }
}
