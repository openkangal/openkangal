// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow along a channel of a rectangular section: `div(m grad u) = -slope`
//! with the viscosity `m` of the last round. A quarter of the section is cut
//! into even cells, twice, and the two answers are carried on to cells of no
//! size, for the error falls with their square.

use crate::bore::Loss;
use crate::DieError;
use kangal_flow::Shear;

/// Cells along each half side.
const COARSE: usize = 12;
const ROUNDS: usize = 600;
const RESTS: f64 = 1e-8;
/// The viscosity is held below so many times that of the mean shear: beyond it
/// what stands moves by less than anyone can see.
const MOST: f64 = 1e4;

#[derive(Clone, Copy)]
enum Known {
    Flow(f64),
    Slope(f64),
}

pub fn with_flow(law: &Shear, sides: [f64; 2], flow: f64) -> Result<Loss, DieError> {
    both(law, sides, Known::Flow(flow))
}

pub fn under_slope(law: &Shear, sides: [f64; 2], slope: f64) -> Result<Loss, DieError> {
    both(law, sides, Known::Slope(slope))
}

fn both(law: &Shear, sides: [f64; 2], known: Known) -> Result<Loss, DieError> {
    let coarse = Quarter::new(sides, COARSE).settle(law, known)?;
    let fine = Quarter::new(sides, 2 * COARSE).settle(law, known)?;
    let on = |a: f64, b: f64| b + (b - a) / 3.0;
    Ok(Loss {
        slope: on(coarse.slope, fine.slope),
        flow: on(coarse.flow, fine.flow).max(0.0),
        rate: law.rate_under(fine.stress),
        // At the middle of the longer walls, up to half a cell.
        stress: fine.stress,
    })
}

/// A quarter of the section: its middle at `x = y = 0`, the walls at the far sides.
struct Quarter {
    count: usize,
    /// Of a cell.
    size: [f64; 2],
    /// Viscosity at the sides across x, `count + 1` in each row, and across y.
    across: [Vec<f64>; 2],
    speed: Vec<f64>,
}

impl Quarter {
    fn new([wide, high]: [f64; 2], count: usize) -> Quarter {
        let sides = (count + 1) * count;
        Quarter {
            count,
            size: [wide, high].map(|v| 0.5 * v / count as f64),
            across: [vec![1.0; sides], vec![1.0; sides]],
            speed: vec![0.0; count * count],
        }
    }

    fn settle(mut self, law: &Shear, known: Known) -> Result<Loss, DieError> {
        let [hx, hy] = self.size;
        let n = self.count;
        let area = 4.0 * hx * hy * (n * n) as f64;
        let half = hx.min(hy) * n as f64;
        let thickens = law.viscosity(2.0) > law.viscosity(1.0);
        let mut last = 0.0;
        // Of the first round, with one viscosity, only the shape counts.
        for round in 0..ROUNDS {
            self.solve();
            let through = 4.0 * hx * hy * self.speed.iter().sum::<f64>();
            let slope = match known {
                Known::Flow(q) => q / through,
                Known::Slope(g) => g,
            };
            self.speed.iter_mut().for_each(|u| *u *= slope);
            let flow = through * slope;
            let now = match known {
                Known::Flow(_) => slope,
                Known::Slope(_) => flow,
            };
            if !now.is_finite() {
                break;
            }
            if round > 1 && (now - last).abs() <= RESTS * now.abs() {
                return Ok(Loss {
                    slope,
                    flow,
                    rate: 0.0,
                    stress: self.hardest(law),
                });
            }
            last = now;
            let most = MOST * law.viscosity(flow / (area * half));
            self.follow(law, most, thickens);
        }
        Err(DieError::Unsettled("the flow in the section"))
    }

    /// The speed for a slope of 1 with the present viscosity. The matrix is a narrow band,
    /// so it is solved at once (Cholesky).
    fn solve(&mut self) {
        let n = self.count;
        let [hx, hy] = self.size;
        let (tx, ty) = (hy / hx, hx / hy);
        let rows = n * n;
        // Of each row the entries from `n` columns before the diagonal up to it.
        let mut a = vec![0.0; rows * (n + 1)];
        let at = |row: usize, col: usize| row * (n + 1) + col + n - row;
        for c in 0..rows {
            let (i, j) = (c % n, c / n);
            let west = self.across[0][i + (n + 1) * j] * tx;
            let east = self.across[0][i + 1 + (n + 1) * j] * tx;
            let south = self.across[1][c] * ty;
            let north = self.across[1][c + n] * ty;
            let mut own = if i + 1 < n { east } else { 2.0 * east };
            own += if j + 1 < n { north } else { 2.0 * north };
            // Nothing passes the middle.
            if i > 0 {
                own += west;
                a[at(c, c - 1)] -= west;
            }
            if j > 0 {
                own += south;
                a[at(c, c - n)] -= south;
            }
            a[at(c, c)] += own;
        }
        for r in 0..rows {
            let first = r.saturating_sub(n);
            for c in first..=r {
                let from = first.max(c.saturating_sub(n));
                let known: f64 = (from..c).map(|k| a[at(r, k)] * a[at(c, k)]).sum();
                let left = a[at(r, c)] - known;
                a[at(r, c)] = match r == c {
                    true => left.sqrt(),
                    false => left / a[at(c, c)],
                };
            }
        }
        let u = &mut self.speed;
        for r in 0..rows {
            let known: f64 = (r.saturating_sub(n)..r).map(|k| a[at(r, k)] * u[k]).sum();
            u[r] = (hx * hy - known) / a[at(r, r)];
        }
        for r in (0..rows).rev() {
            let after = r + 1..rows.min(r + n + 1);
            let known: f64 = after.map(|k| a[at(k, r)] * u[k]).sum();
            u[r] = (u[r] - known) / a[at(r, r)];
        }
    }

    /// The speed of a cell; those beyond the middle and the walls are mirror images.
    fn at(&self, i: isize, j: isize) -> f64 {
        let n = self.count as isize;
        let into = |k: isize| match k {
            k if k < 0 => (0, 1.0),
            k if k >= n => (n - 1, -1.0),
            k => (k, 1.0),
        };
        let ((i, a), (j, b)) = (into(i), into(j));
        a * b * self.speed[(i + n * j) as usize]
    }

    /// How fast the liquid is sheared at the side after cell `(i, j)`, along x (`way` 0)
    /// or y; a cell -1 has that side in the middle.
    fn rate(&self, way: usize, i: isize, j: isize) -> f64 {
        let (next, past) = match way {
            0 => ((i + 1, j), (0, 1)),
            _ => ((i, j + 1), (1, 0)),
        };
        let through = (self.at(next.0, next.1) - self.at(i, j)) / self.size[way];
        let slope = |(i, j): (isize, isize)| {
            self.at(i + past.0, j + past.1) - self.at(i - past.0, j - past.1)
        };
        through.hypot((slope((i, j)) + slope(next)) / (4.0 * self.size[1 - way]))
    }

    fn follow(&mut self, law: &Shear, most: f64, thickens: bool) {
        let n = self.count as isize;
        let of = |rate: f64| law.viscosity(rate).min(most);
        let x = (0..n).flat_map(|j| (-1..n).map(move |i| (i, j)));
        let x: Vec<f64> = x.map(|(i, j)| of(self.rate(0, i, j))).collect();
        let y = (-1..n).flat_map(|j| (0..n).map(move |i| (i, j)));
        let y: Vec<f64> = y.map(|(i, j)| of(self.rate(1, i, j))).collect();
        for (old, new) in self.across.iter_mut().zip([x, y]) {
            for (old, new) in old.iter_mut().zip(new) {
                // Whole, but for liquids that thicken, which would swing.
                *old = if thickens { (*old * new).sqrt() } else { new };
            }
        }
    }

    /// The strongest pull at a wall, MPa.
    fn hardest(&self, law: &Shear) -> f64 {
        let n = self.count as isize;
        let stress = |rate: f64| law.viscosity(rate) * rate;
        let east = (0..n).map(|j| stress(self.rate(0, n - 1, j)));
        let north = (0..n).map(|i| stress(self.rate(1, i, n - 1)));
        east.chain(north).fold(f64::NEG_INFINITY, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Bore;

    fn power(exponent: f64) -> Shear {
        Shear::Power {
            yields: 0.0,
            factor: 1.0,
            exponent,
            most: f64::INFINITY,
        }
    }

    /// Mean speeds of the law of powers with K = slope = 1, from a separate calculation
    /// with 16, 32 and 64 cells; their part of a wide slot is published.
    #[test]
    fn square_and_flat_bores_flow_as_known() {
        let known = [
            (1.0, 1.0, 0.035_144_3),
            (1.0, 0.6, 0.012_644_9),
            (1.0, 0.4, 0.003_611_3),
            (0.5, 1.0, 0.014_292_7),
            (0.5, 0.6, 0.003_910_2),
            (0.5, 0.4, 0.000_791_9),
        ];
        for (high, exponent, speed) in known {
            let law = power(exponent);
            let own = under_slope(&law, [1.0, high], 1.0).unwrap();
            let mean = own.flow / high;
            assert!(
                (mean / speed - 1.0).abs() < 0.005,
                "{high} {exponent}: {mean}"
            );
            let back = with_flow(&law, [1.0, high], own.flow).unwrap();
            assert!((back.slope - 1.0).abs() < 1e-3, "{back:?}");
        }
    }

    /// Of a wide opening nearly only the two long walls count: the plain liquid passes
    /// `1 - 0.630 high / wide` of what it would without the short ones.
    #[test]
    fn a_wide_opening_is_a_slot() {
        let law = power(1.0);
        let wide = with_flow(&law, [10.0, 1.0], 5.0).unwrap();
        let slot = Bore::Slot {
            wide: 10.0,
            high: 1.0,
        };
        let slot = slot.loss(&law, 5.0).unwrap();
        let passes = slot.slope / wide.slope;
        assert!((passes - (1.0 - 0.630 / 10.0)).abs() < 0.004, "{passes}");
    }
}
