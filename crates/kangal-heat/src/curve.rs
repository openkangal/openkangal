// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value over temperature and a value over time.
//! Design: `docs/design/heat.md`.

/// A value over temperature (K): straight between its points, the value of
/// the nearest end outside them. One point is a constant.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    points: Vec<[f64; 2]>,
}

impl Curve {
    pub fn constant(value: f64) -> Curve {
        Curve {
            points: vec![[0.0, value]],
        }
    }

    /// `[temperature, value]` with rising temperatures; `None` when there is
    /// no point, one is not a number or the temperatures do not rise.
    pub fn new(points: Vec<[f64; 2]>) -> Option<Curve> {
        let numbers = points.iter().flatten().all(|v| v.is_finite());
        let rising = points.windows(2).all(|w| w[1][0] > w[0][0]);
        (!points.is_empty() && numbers && rising).then_some(Curve { points })
    }

    /// Straight between `values` at rising temperatures, both given here in
    /// the program.
    pub(crate) fn through(at: &[f64], values: &[f64]) -> Curve {
        Curve {
            points: at.iter().zip(values).map(|(t, v)| [*t, *v]).collect(),
        }
    }

    /// Its values times `factor`; `None` when that is no number.
    pub fn scaled(&self, factor: f64) -> Option<Curve> {
        let points = self.points.iter().map(|p| [p[0], factor * p[1]]);
        Curve::new(points.collect())
    }

    /// This curve and `more` on top of it between `from` and `to`.
    pub(crate) fn raised(&self, from: f64, to: f64, more: f64) -> Curve {
        // The sides are steep but not upright, and their areas even out.
        let side = 1e-6 * (to - from);
        let mut at: Vec<f64> = self.points.iter().map(|p| p[0]).collect();
        at.extend([from - side, from + side, to - side, to + side]);
        at.sort_by(f64::total_cmp);
        at.dedup();
        let inside = |t: f64| {
            let up = ((t - from + side) / (2.0 * side)).clamp(0.0, 1.0);
            let down = ((to + side - t) / (2.0 * side)).clamp(0.0, 1.0);
            up.min(down)
        };
        let points = at.iter().map(|t| [*t, self.at(*t) + more * inside(*t)]);
        Curve {
            points: points.collect(),
        }
    }

    /// The temperature at which the integral from `from` on is `sum`; for a
    /// curve that is above zero.
    pub(crate) fn after(&self, from: f64, sum: f64) -> f64 {
        let (mut at, mut left) = (from, sum);
        let up = sum > 0.0;
        loop {
            let next = if up {
                self.points.iter().map(|p| p[0]).find(|t| *t > at)
            } else {
                self.points.iter().rev().map(|p| p[0]).find(|t| *t < at)
            };
            let here = self.at(at);
            let Some(next) = next else {
                return at + left / here;
            };
            let whole = self.integral(at, next);
            if whole.abs() < left.abs() {
                left -= whole;
                at = next;
                continue;
            }
            // here · d + slope / 2 · d² = left, in the form that keeps its
            // digits when the slope is small.
            let slope = (self.at(next) - here) / (next - at);
            let root = (here * here + 2.0 * slope * left).max(0.0).sqrt();
            return at + 2.0 * left / (here + root);
        }
    }

    pub fn is_constant(&self) -> bool {
        self.points.iter().all(|p| p[1] == self.points[0][1])
    }

    /// The temperatures between which it was given; `None` for a constant.
    pub fn range(&self) -> Option<[f64; 2]> {
        match self.points.as_slice() {
            [first, .., last] => Some([first[0], last[0]]),
            _ => None,
        }
    }

    /// The smallest value.
    pub fn least(&self) -> f64 {
        self.points.iter().map(|p| p[1]).fold(f64::MAX, f64::min)
    }

    /// The largest value.
    pub fn most(&self) -> f64 {
        self.points.iter().map(|p| p[1]).fold(f64::MIN, f64::max)
    }

    /// Its slope at `t`, at a bend that of the side above; 0 outside its
    /// points.
    pub(crate) fn slope(&self, t: f64) -> f64 {
        let after = self.points.partition_point(|p| p[0] <= t);
        let before = after.checked_sub(1).map(|a| self.points[a]);
        match (before, self.points.get(after)) {
            (Some(p), Some(q)) => (q[1] - p[1]) / (q[0] - p[0]),
            _ => 0.0,
        }
    }

    pub fn at(&self, t: f64) -> f64 {
        let after = self.points.partition_point(|p| p[0] <= t);
        match (after.checked_sub(1), self.points.get(after)) {
            (Some(a), Some(q)) => {
                let p = self.points[a];
                p[1] + (q[1] - p[1]) * (t - p[0]) / (q[0] - p[0])
            }
            (Some(a), None) => self.points[a][1],
            (None, _) => self.points[0][1],
        }
    }

    /// The integral over the temperature from `from` to `to`, exact.
    pub fn integral(&self, from: f64, to: f64) -> f64 {
        if from > to {
            return -self.integral(to, from);
        }
        let mut sum = 0.0;
        let mut at = from;
        let inside = self.points.iter().map(|p| p[0]);
        for next in inside.filter(|t| *t > from && *t < to).chain([to]) {
            sum += 0.5 * (next - at) * (self.at(at) + self.at(next));
            at = next;
        }
        sum
    }
}

impl From<f64> for Curve {
    fn from(value: f64) -> Curve {
        Curve::constant(value)
    }
}

/// A time (s), and from which side a jump there is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moment {
    /// When it is reached: before a jump.
    Until(f64),
    /// From there on: after a jump.
    From(f64),
}

impl Moment {
    pub(crate) fn time(self) -> f64 {
        match self {
            Moment::Until(t) | Moment::From(t) => t,
        }
    }
}

/// A value over time (s).
#[derive(Clone, Debug, PartialEq)]
pub enum Amount {
    Constant(f64),
    /// `[time, value]` with times that do not fall: straight between the
    /// points, the end values outside. Two points at one time are a jump.
    Table(Vec<[f64; 2]>),
}

impl Amount {
    pub fn is_usable(&self) -> bool {
        match self {
            Amount::Constant(v) => v.is_finite(),
            Amount::Table(points) => {
                !points.is_empty()
                    && points.iter().flatten().all(|v| v.is_finite())
                    && points.windows(2).all(|w| w[1][0] >= w[0][0])
            }
        }
    }

    /// Is `test` true of every value it can take?
    pub fn all(&self, test: impl Fn(f64) -> bool) -> bool {
        match self {
            Amount::Constant(v) => test(*v),
            Amount::Table(points) => points.iter().all(|p| test(p[1])),
        }
    }

    /// The value at a moment.
    pub fn at(&self, moment: Moment) -> f64 {
        match moment {
            Moment::Until(t) => self.value(t, |p| p < t),
            Moment::From(t) => self.value(t, |p| p <= t),
        }
    }

    fn value(&self, t: f64, before: impl Fn(f64) -> bool) -> f64 {
        let points = match self {
            Amount::Constant(v) => return *v,
            Amount::Table(points) => points,
        };
        let after = points.partition_point(|p| before(p[0]));
        match (after.checked_sub(1), points.get(after)) {
            (Some(a), Some(q)) => {
                let p = points[a];
                p[1] + (q[1] - p[1]) * (t - p[0]) / (q[0] - p[0])
            }
            (Some(a), None) => points[a][1],
            (None, _) => points[0][1],
        }
    }

    /// The times at which it jumps or bends.
    pub(crate) fn breaks(&self) -> impl Iterator<Item = f64> + '_ {
        let points: &[[f64; 2]] = match self {
            Amount::Constant(_) => &[],
            Amount::Table(points) => points,
        };
        points.iter().map(|p| p[0])
    }
}

impl From<f64> for Amount {
    fn from(value: f64) -> Amount {
        Amount::Constant(value)
    }
}

/// A coefficient of a surface.
#[derive(Clone, Debug, PartialEq)]
pub enum Coefficient {
    OverTime(Amount),
    /// Over the temperature of the surface, K.
    OverTemperature(Curve),
    /// One times the other.
    Both(Amount, Curve),
}

impl Coefficient {
    /// The value at the surface temperature `t`.
    pub(crate) fn at(&self, moment: Moment, t: f64) -> f64 {
        match self {
            Coefficient::OverTime(a) => a.at(moment),
            Coefficient::OverTemperature(c) => c.at(t),
            Coefficient::Both(a, c) => a.at(moment) * c.at(t),
        }
    }

    /// Its slope with the surface temperature.
    pub(crate) fn slope(&self, moment: Moment, t: f64) -> f64 {
        match self {
            Coefficient::OverTime(_) => 0.0,
            Coefficient::OverTemperature(c) => c.slope(t),
            Coefficient::Both(a, c) => a.at(moment) * c.slope(t),
        }
    }

    pub(crate) fn is_usable(&self) -> bool {
        match self {
            Coefficient::OverTime(a) => a.is_usable() && a.all(|v| v >= 0.0),
            Coefficient::OverTemperature(c) => c.least() >= 0.0,
            Coefficient::Both(a, c) => a.is_usable() && a.all(|v| v >= 0.0) && c.least() >= 0.0,
        }
    }

    /// Is `test` true of every value it can take?
    pub(crate) fn all(&self, test: impl Fn(f64) -> bool) -> bool {
        match self {
            Coefficient::OverTime(a) => a.all(test),
            Coefficient::OverTemperature(c) => c.points.iter().all(|p| test(p[1])),
            // The ends of the products of two ranges.
            Coefficient::Both(a, c) => {
                let ends = [c.least(), c.most()];
                a.all(|v| ends.iter().all(|e| test(v * e)))
            }
        }
    }

    pub(crate) fn follows_temperature(&self) -> bool {
        match self {
            Coefficient::OverTime(_) => false,
            Coefficient::OverTemperature(c) | Coefficient::Both(_, c) => !c.is_constant(),
        }
    }
}

impl From<f64> for Coefficient {
    fn from(value: f64) -> Coefficient {
        Coefficient::OverTime(value.into())
    }
}
