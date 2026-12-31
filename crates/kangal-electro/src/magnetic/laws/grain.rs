// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steel with a grain: one curve along it, another across. Flux densities
//! that hold the same energy lie on an ellipse through the points of both
//! curves that hold it; the field follows from that energy. Real steel is
//! often worst near 55 degrees to the grain, which no ellipse shows.

use super::{beside, straight, turned, unit, Answer};
use crate::magnetic::curve::BhCurve;
use crate::ElectroError;
use kangal_field::vec3::{add, dot, norm, V3};

/// V·s/mm². Below it both curves are straight.
const SMALL: f64 = 1e-10;
const ROUNDS: usize = 100;
/// How well the energy is found, as a part of it.
const NEAR: f64 = 1e-14;
/// Where the energy is looked at when the curves are read, V·s/mm² and
/// degrees.
const LOOKED: [f64; 12] = [
    0.05e-6, 0.2e-6, 0.4e-6, 0.6e-6, 0.8e-6, 1.0e-6, 1.2e-6, 1.4e-6, 1.6e-6, 1.8e-6, 2.0e-6, 2.2e-6,
];
const TURNED: usize = 18;

#[derive(Clone, Debug, PartialEq)]
pub struct Grain {
    along: V3,
    /// Along the grain and across it.
    curves: [BhCurve; 2],
}

/// The energy an ellipse holds, and how it changes with the flux density.
struct Ellipse {
    energy: f64,
    h: [f64; 3],
    slope: [[f64; 3]; 3],
}

impl Grain {
    /// Refuses two curves between which the energy is no bowl: there the
    /// field would not be known.
    pub fn new(grain: V3, curves: [BhCurve; 2]) -> Result<Grain, ElectroError> {
        let Some(along) = unit(grain) else {
            return Err(ElectroError::BadValue("the way of a grain".into()));
        };
        let own = Grain { along, curves };
        for b in LOOKED {
            for i in 0..=TURNED {
                let angle = std::f64::consts::FRAC_PI_2 * i as f64 / TURNED as f64;
                let s = own.ellipse([b * angle.cos(), b * angle.sin(), 0.0]).slope;
                let flat = s[0][0] * s[1][1] - s[0][1] * s[1][0];
                if !(s[0][0] > 0.0 && flat > 0.0 && s[2][2] > 0.0) {
                    return Err(ElectroError::BadValue(format!(
                        "the pair of B-H curves along the grain and across it, which at {:.1} T \
                         and {:.0} degrees to the grain leave the field open,",
                        b * 1e6,
                        angle.to_degrees()
                    )));
                }
            }
        }
        Ok(own)
    }

    /// The curve of each axis: the third is like the second.
    fn curve(&self, axis: usize) -> &BhCurve {
        &self.curves[axis.min(1)]
    }

    /// The energy at `b`, told along the grain and two ways across it.
    fn energy(&self, b: [f64; 3]) -> f64 {
        let size = norm(b);
        let ends = [0, 1].map(|k| self.curves[k].at(size).energy);
        // Both points of the ellipse lie inside at the one, outside at the other.
        let (mut low, mut high) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
        let mut w = 0.5 * (low + high);
        for _ in 0..ROUNDS {
            let (mut over, mut fall) = (-1.0, 0.0);
            for (k, b) in b.iter().enumerate().filter(|(_, b)| **b != 0.0) {
                let x = self.curve(k).holding(w);
                over += (b / x).powi(2);
                fall -= 2.0 * b * b / (x.powi(3) * self.curve(k).at(x).h);
            }
            if over > 0.0 {
                low = w;
            } else {
                high = w;
            }
            let next = w - over / fall;
            let next = match next > low && next < high {
                true => next,
                false => 0.5 * (low + high),
            };
            let moved = (next - w).abs();
            w = next;
            if moved <= NEAR * w || high - low <= NEAR * high {
                break;
            }
        }
        w
    }

    fn ellipse(&self, b: [f64; 3]) -> Ellipse {
        let w = self.energy(b);
        let (mut by_w, mut by_ww) = (0.0, 0.0);
        let mut first = [0.0; 3];
        let mut mixed = [0.0; 3];
        let mut second = [0.0; 3];
        for (k, b) in b.iter().enumerate() {
            let x = self.curve(k).holding(w);
            let at = self.curve(k).at(x);
            let (x1, x2) = (1.0 / at.h, -at.slope / at.h.powi(3));
            first[k] = 2.0 * b / x.powi(2);
            mixed[k] = -4.0 * b * x1 / x.powi(3);
            second[k] = 2.0 / x.powi(2);
            by_w -= 2.0 * b * b * x1 / x.powi(3);
            by_ww += b * b * (6.0 * x1 * x1 / x.powi(4) - 2.0 * x2 / x.powi(3));
        }
        let h = first.map(|g| -g / by_w);
        let mut slope = [[0.0; 3]; 3];
        for (i, row) in slope.iter_mut().enumerate() {
            for (j, s) in row.iter_mut().enumerate() {
                let own = if i == j { second[i] } else { 0.0 };
                let sum = own + mixed[i] * h[j] + mixed[j] * h[i] + by_ww * h[i] * h[j];
                *s = -sum / by_w;
            }
        }
        Ellipse {
            energy: w,
            h,
            slope,
        }
    }

    /// The grain, the way across it the flux takes, and what stands on both.
    fn axes(&self, b: V3) -> [V3; 3] {
        let mut across = b;
        add(&mut across, -dot(b, self.along), self.along);
        let [first, second] = beside(self.along);
        // Any way across is like the other, so rounding does no harm.
        match unit(across).filter(|_| norm(across) > 1e-9 * norm(b)) {
            Some(a) => [self.along, a, kangal_field::vec3::cross(self.along, a)],
            None => [self.along, first, second],
        }
    }

    pub(super) fn answer(&self, b: V3) -> Answer {
        let axes = self.axes(b);
        if norm(b) < SMALL {
            let first = [0, 1, 2].map(|k| self.curve(k).at(0.0).slope);
            let own = [
                [first[0], 0.0, 0.0],
                [0.0, first[1], 0.0],
                [0.0, 0.0, first[2]],
            ];
            return straight(&turned(&own, &axes), b);
        }
        let e = self.ellipse(axes.map(|a| dot(a, b)));
        let mut h = [0.0; 3];
        for (part, axis) in e.h.iter().zip(axes) {
            add(&mut h, *part, axis);
        }
        Answer {
            h,
            slope: turned(&e.slope, &axes),
            energy: e.energy,
        }
    }

    /// Does either curve end before the energy there is?
    pub(super) fn is_beyond(&self, b: V3) -> bool {
        if norm(b) < SMALL {
            return false;
        }
        let w = self.energy(self.axes(b).map(|a| dot(a, b)));
        let along = dot(b, self.along);
        let used = [along != 0.0, norm(b) > along.abs()];
        (self.curves.iter().zip(used)).any(|(c, used)| used && w > c.at(c.end()).energy)
    }
}
