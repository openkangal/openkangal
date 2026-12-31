// SPDX-License-Identifier: AGPL-3.0-or-later
//! Slow tearing (docs/design/cracks.md, "Tearing"): a tough metal holds more
//! the further its crack has torn, `J = C1 da^C2` by its tests. Under a load
//! the crack rests where what drives it is as much; beyond a certain load it
//! rests nowhere, and the part goes at once.

use crate::error::CrackError;
use crate::front::FrontPoint;
use crate::meshed::Contour;

/// Places at which the load is looked at between the first and the last size.
const PLACES: usize = 4000;

/// What a metal holds once its crack has torn by `da`: `factor da^exponent`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tearing {
    /// N/mm after 1 mm.
    pub factor: f64,
    /// Between 0 and 1.
    pub exponent: f64,
    /// The tests end here, mm.
    pub last: f64,
}

/// The crack after it tore so far, under the load of the case.
#[derive(Clone, Debug, PartialEq)]
pub struct Torn {
    /// Where it tore furthest, mm.
    pub moved: f64,
    /// The largest J, N/mm.
    pub largest: f64,
    pub contour: Contour,
    pub points: Vec<FrontPoint>,
}

/// The largest load at which the crack still comes to rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Holds {
    /// Times the load of the case.
    pub load: f64,
    /// How far it has torn by then, mm.
    pub moved: f64,
    /// The load still rises where the tests or the sizes end: it holds at
    /// least this.
    pub at_least: bool,
}

impl Tearing {
    fn check(&self) -> Result<(), CrackError> {
        let exponent = self.exponent > 0.0 && self.exponent < 1.0;
        let sound = |v: f64| v > 0.0 && v.is_finite();
        match exponent && sound(self.factor) && sound(self.last) {
            true => Ok(()),
            false => Err(CrackError::Input("the curve of tearing")),
        }
    }

    /// N/mm.
    pub fn at(&self, moved: f64) -> f64 {
        self.factor * moved.powf(self.exponent)
    }

    /// The largest load for a crack with these `[torn by, J]` under the load
    /// of the case, by rising sizes from 0 on. The part is elastic, so J goes
    /// with the square of the load.
    pub fn holds(&self, sizes: &[[f64; 2]]) -> Result<Holds, CrackError> {
        self.check()?;
        let known = sizes.iter().all(|s| s[1] > 0.0 && s[1].is_finite());
        let rises = sizes.windows(2).all(|w| w[1][0] > w[0][0]);
        if sizes.len() < 2 || sizes[0][0] != 0.0 || !known || !rises {
            return Err(CrackError::Input("the J of the crack as it tears"));
        }
        let logs: Vec<[f64; 2]> = sizes.iter().map(|s| [s[0], s[1].ln()]).collect();
        let bent = bends(&logs);
        let end = self.last.min(sizes[sizes.len() - 1][0]);
        let load = |moved: f64| (self.at(moved) / between(&logs, &bent, moved).exp()).sqrt();
        let step = end / PLACES as f64;
        let mut best = Holds {
            load: 0.0,
            moved: 0.0,
            at_least: false,
        };
        for i in 1..=PLACES {
            let moved = i as f64 * step;
            let now = load(moved);
            if now > best.load {
                best = Holds {
                    load: now,
                    moved,
                    at_least: i == PLACES,
                };
            }
        }
        match best.load.is_finite() && best.load > 0.0 {
            true => Ok(best),
            false => Err(CrackError::NoNumber),
        }
    }

    /// Lets the crack inside `contour` tear in `steps` steps of `far` mm at its
    /// hardest pulled place, the others by what the curve lets them at the same
    /// load. `solve` gives the front under the load of the case.
    pub fn follow<E: From<CrackError>>(
        &self,
        contour: Contour,
        (steps, far): (usize, f64),
        solve: &mut dyn FnMut(&Contour) -> Result<Vec<FrontPoint>, E>,
    ) -> Result<Vec<Torn>, E> {
        self.check()?;
        if !(far > 0.0 && far.is_finite()) {
            return Err(CrackError::Input("the step of the growth").into());
        }
        let mut out: Vec<Torn> = Vec::with_capacity(steps + 1);
        let mut contour = contour;
        for i in 0..=steps {
            let points = solve(&contour)?;
            let largest = points.iter().map(|p| p.j).fold(0.0, kangal_field::larger);
            if !largest.is_finite() || largest <= 0.0 {
                return Err(CrackError::NoNumber.into());
            }
            let along: Vec<f64> = points.iter().map(|p| p.along).collect();
            let share = |p: &FrontPoint| (p.j.max(0.0) / largest).powf(1.0 / self.exponent);
            let shares: Vec<f64> = points.iter().map(|p| far * share(p)).collect();
            let next = match i < steps {
                true => contour.grown(&along, &shares)?,
                false => contour.clone(),
            };
            out.push(Torn {
                moved: i as f64 * far,
                largest,
                contour: std::mem::replace(&mut contour, next),
                points,
            });
        }
        Ok(out)
    }
}

/// How fast the slope changes at each point of the smooth line through
/// `points` that is straight at its ends.
fn bends(points: &[[f64; 2]]) -> Vec<f64> {
    let count = points.len();
    let mut out = vec![0.0; count];
    let mut held = vec![0.0; count];
    // One equation for each inner point, solved from one end to the other.
    for i in 1..count - 1 {
        let [a, b, c] = [points[i - 1], points[i], points[i + 1]];
        let (before, after) = (b[0] - a[0], c[0] - b[0]);
        let turn = (c[1] - b[1]) / after - (b[1] - a[1]) / before;
        let pivot = 2.0 * (before + after) - before * held[i - 1];
        held[i] = after / pivot;
        out[i] = (6.0 * turn - before * out[i - 1]) / pivot;
    }
    for i in (1..count - 1).rev() {
        out[i] -= held[i] * out[i + 1];
    }
    out
}

/// The value of that line at `x`, inside its ends.
fn between(points: &[[f64; 2]], bends: &[f64], x: f64) -> f64 {
    let i = points.partition_point(|p| p[0] <= x);
    let i = i.clamp(1, points.len() - 1);
    let [a, b] = [points[i - 1], points[i]];
    let long = b[0] - a[0];
    let (u, v) = ((b[0] - x) / long, (x - a[0]) / long);
    let curve = (u.powi(3) - u) * bends[i - 1] + (v.powi(3) - v) * bends[i];
    u * a[1] + v * b[1] + curve * long * long / 6.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const OF: Tearing = Tearing {
        factor: 200.0,
        exponent: 0.2,
        last: 20.0,
    };

    /// J of a wide elastic plate under 100 MPa, half length 20 mm and more.
    fn plate(last: f64) -> Vec<[f64; 2]> {
        let j = |da: f64| 100f64.powi(2) * PI * (20.0 + da) / 210_000.0;
        (0..6)
            .map(|i| last * f64::from(i) / 5.0)
            .map(|da| [da, j(da)])
            .collect()
    }

    /// Both conditions together give `da = a C2 / (1 - C2)` = 5 mm and
    /// 858.967 MPa.
    #[test]
    fn a_wide_plate_runs_away_where_both_curves_touch() {
        let h = OF.holds(&plate(12.0)).unwrap();
        assert!((h.load / 8.58967 - 1.0).abs() < 1e-3, "{}", h.load);
        assert!((h.moved / 5.0 - 1.0).abs() < 0.05, "{}", h.moved);
        assert!(!h.at_least);
    }

    /// Where the tests end before that, it holds at least what it holds there.
    #[test]
    fn it_does_not_go_beyond_its_tests() {
        let short = Tearing { last: 0.2, ..OF };
        let h = short.holds(&plate(12.0)).unwrap();
        assert!(h.at_least && (h.moved - 0.2).abs() < 1e-12);
        assert!((h.load / 6.92591 - 1.0).abs() < 1e-3, "{}", h.load);
        assert!(OF.holds(&[[0.0, 1.0]]).is_err());
        assert!(OF.holds(&[[0.0, 1.0], [1.0, -1.0]]).is_err());
    }

    #[test]
    fn the_smooth_line_goes_through_its_points() {
        let points = [[0.0, 0.0], [1.0, 1.0], [2.0, 0.5], [4.0, 3.0]];
        let bent = bends(&points);
        for p in points {
            assert!((between(&points, &bent, p[0]) - p[1]).abs() < 1e-12);
        }
        let line = [[0.0, 1.0], [2.0, 5.0], [3.0, 7.0]];
        assert!((between(&line, &bends(&line), 1.3) - 3.6).abs() < 1e-12);
    }
}
