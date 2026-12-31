// SPDX-License-Identifier: AGPL-3.0-or-later
//! A seal sheet as its makers measure it: pressure over closing, one curve
//! up and some back, each from its own closing. The sheet lies across the z
//! axis of its material. Design: `docs/design/special-laws.md`, "Seals".

use crate::positive;
use kangal_fe::nonlinear::point::{About, Number, PointAnswer, PointFault, PointLaw, PointStep};

/// `[closing over the thickness, pressure in MPa]`, from no pressure to the
/// closing from which it comes back.
pub type Back = Vec<[f64; 2]>;

#[derive(Clone, Debug, PartialEq)]
pub struct Seal {
    /// The first time it is pressed, from (0, 0) on.
    pub up: Vec<[f64; 2]>,
    /// By rising closing. None: it comes back as it went.
    pub back: Vec<Back>,
    /// Against being shifted, and against being stretched along the sheet, so
    /// that it keeps its place. MPa.
    pub shear: f64,
}

const NUMBERS: [Number; 1] = [Number {
    name: "largest closing",
    unit: "",
}];

/// How much of its first stiffness an open sheet keeps, so that it stays
/// where it is.
const OPEN: f64 = 1e-4;

/// Value, slope and the area below up to `x` of points with straight lines.
fn along(points: &[[f64; 2]], x: f64) -> [f64; 3] {
    let mut area = 0.0;
    for w in points.windows(2) {
        let ([a, p], [b, q]) = (w[0], w[1]);
        let slope = (q - p) / (b - a);
        if x < b {
            let on = (x - a).max(0.0);
            let value = p + slope * on;
            return [value, slope, area + 0.5 * (p + value) * on];
        }
        area += 0.5 * (p + q) * (b - a);
    }
    let last = points.last().copied().unwrap_or_default();
    let slope = match points {
        [.., a, b] => (b[1] - a[1]) / (b[0] - a[0]),
        _ => 0.0,
    };
    [last[1], slope, area]
}

/// A curve back with both axes from 0 to 1.
fn shape(back: &[[f64; 2]], at: f64) -> [f64; 3] {
    let (Some(first), Some(last)) = (back.first(), back.last()) else {
        return [0.0; 3];
    };
    let (wide, high) = (last[0] - first[0], last[1]);
    let [value, slope, area] = along(back, first[0] + at * wide);
    [value / high, slope * wide / high, area / (wide * high)]
}

impl Seal {
    /// Pressure, slope and the energy given back on the way back from the
    /// closing `most`, at the closing `now` below it.
    fn returns(&self, now: f64, most: f64) -> [f64; 3] {
        let top = along(&self.up, most)[0];
        let end = |b: &Back| b[b.len() - 1][0];
        let after = self.back.iter().position(|b| end(b) >= most);
        // The two measured ones around it, and how far it is between them.
        let last = self.back.len() - 1;
        let (one, two) = match after {
            Some(0) => (0, 0),
            Some(k) => (k - 1, k),
            None => (last, last),
        };
        let [one, two] = [&self.back[one], &self.back[two]];
        let between = match end(two) > end(one) {
            true => (most - end(one)) / (end(two) - end(one)),
            false => 0.0,
        };
        let mix = |a: f64, b: f64| (1.0 - between) * a + between * b;
        // Beside the measured ones what stays shrinks or grows along.
        let scale = match end(two) > end(one) {
            true => 1.0,
            false => most / end(one),
        };
        let rest = scale * mix(one[0][0], two[0][0]);
        let wide = most - rest;
        let u = (now - rest) / wide;
        if u <= 0.0 {
            return [0.0; 3];
        }
        let (a, b) = (shape(one, u), shape(two, u));
        [
            top * mix(a[0], b[0]),
            top * mix(a[1], b[1]) / wide,
            top * wide * mix(a[2], b[2]),
        ]
    }

    /// Pressure, slope and energy at the closing `now` after the largest one
    /// `most`.
    fn at(&self, now: f64, most: f64) -> [f64; 3] {
        if now <= 0.0 {
            [0.0; 3]
        } else if self.back.is_empty() {
            along(&self.up, now)
        } else {
            self.returns(now, most)
        }
    }

    fn first_slope(&self) -> f64 {
        let slopes = self
            .up
            .windows(2)
            .map(|w| (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]));
        slopes.into_iter().find(|s| *s > 0.0).unwrap_or(0.0)
    }
}

impl PointLaw for Seal {
    fn about(&self) -> About {
        About {
            numbers: &NUMBERS,
            shear: self.shear,
            bulk: self.first_slope(),
            shares_volume: false,
            needs_time: false,
            symmetric: true,
            stiffens: true,
            lets_go: None,
        }
    }

    fn fault(&self) -> Option<&'static str> {
        let rises = |points: &[[f64; 2]]| {
            points.len() > 1
                && points.iter().flatten().all(|v| v.is_finite())
                && points
                    .windows(2)
                    .all(|w| w[1][0] > w[0][0] && w[1][1] >= w[0][1])
                && points[points.len() - 1][1] > 0.0
                && points[0][1] == 0.0
        };
        let ends = |b: &Back| b[b.len() - 1][0];
        if !positive(&[self.shear]) {
            Some("the shear modulus of the seal is not above zero")
        } else if !(rises(&self.up) && self.up[0][0] == 0.0) {
            Some("the curve of the seal while it is pressed has to begin at 0, 0 and rise")
        } else if !self.back.iter().all(|b| rises(b) && b[0][0] >= 0.0) {
            Some("a curve back of the seal has to begin at no pressure and rise to where it left")
        } else if !self.back.windows(2).all(|w| ends(&w[1]) > ends(&w[0])) {
            Some("the curves back of the seal have to come one after the other by their closing")
        } else {
            None
        }
    }

    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        let now = -step.strain[2];
        let before = kept[0];
        let last = self.up[self.up.len() - 1][0];
        if now > last * (1.0 + 1e-12) {
            return Err(PointFault::EndOfData(
                "the curve of the seal while it is pressed",
            ));
        }
        let most = before.max(now);
        keeps[0] = most;
        let stays = OPEN * self.first_slope();
        let ([pressure, slope, _], lost) = match now >= before {
            true => {
                let up = along(&self.up, now);
                let done = up[2] - along(&self.up, before)[2];
                let held = |c: f64| if c > 0.0 { self.at(c, c)[2] } else { 0.0 };
                (up, done - (held(now) - held(before)))
            }
            false => (self.at(now, before), 0.0),
        };
        let held = self.at(now, most)[2];
        let mut stress = step.strain.map(|e| self.shear * e);
        stress[2] = -pressure + stays * step.strain[2];
        let square: f64 = (step.strain.iter().enumerate())
            .map(|(k, e)| {
                if k == 2 {
                    stays * e * e
                } else {
                    self.shear * e * e
                }
            })
            .sum();
        let matrix = step.slope.then(|| {
            let mut out = [[0.0; 6]; 6];
            for (k, row) in out.iter_mut().enumerate() {
                row[k] = if k == 2 { slope + stays } else { self.shear };
            }
            out
        });
        Ok(PointAnswer {
            stress,
            slope: matrix,
            stored: held + 0.5 * square,
            lost: lost.max(0.0),
            flowed: 0.0,
            crept: 0.0,
        })
    }
}
