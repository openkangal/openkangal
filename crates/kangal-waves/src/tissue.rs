// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a wave leaves in bodies such as tissue: its mean over cubes of a mass,
//! and the mean flow through their skin at the worst mixture of several
//! sources. The way cubes at the skin are chosen is our own and near to that
//! of the standards, not the same. Design: `docs/design/waves.md`, "People
//! nearby".

use crate::scatter::Matrix;
use faer::{c64, Mat, Side};
use kangal_field::vec3::V3;

/// A cube may have so much of its volume outside of the bodies.
const AIR: f64 = 0.1;

/// Cubic cells along the axes with what is in them.
#[derive(Clone, Debug, PartialEq)]
pub struct Cells {
    /// The low corner, and the side of a cell, mm.
    pub origin: V3,
    pub size: f64,
    pub count: [usize; 3],
    /// Of each cell, X fastest: W, and kg.
    pub power: Vec<f64>,
    pub mass: Vec<f64>,
}

/// The largest mean over cubes of one mass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mean {
    /// W/kg.
    pub value: f64,
    /// The cell in the middle of the cube, or of the side of it on the skin,
    /// mm.
    pub at: V3,
}

/// Sums from the low corner on: of any box from eight of them.
struct Sums {
    count: [usize; 3],
    all: Vec<f64>,
}

impl Sums {
    fn of(count: [usize; 3], value: impl Fn(usize) -> f64) -> Sums {
        let [nx, ny, nz] = count.map(|n| n + 1);
        let mut all = vec![0.0; nx * ny * nz];
        let at = |x: usize, y: usize, z: usize| x + nx * (y + ny * z);
        for z in 1..nz {
            for y in 1..ny {
                let mut row = 0.0;
                for x in 1..nx {
                    row += value(x - 1 + count[0] * (y - 1 + count[1] * (z - 1)));
                    all[at(x, y, z)] = row + all[at(x, y - 1, z)] + all[at(x, y, z - 1)]
                        - all[at(x, y - 1, z - 1)];
                }
            }
        }
        Sums { count, all }
    }

    /// Of the cells from `low` up to, not with, `high`; outside there is
    /// nothing.
    fn between(&self, low: [i64; 3], high: [i64; 3]) -> f64 {
        let within = |v: [i64; 3]| -> [usize; 3] {
            std::array::from_fn(|k| v[k].clamp(0, self.count[k] as i64) as usize)
        };
        let (a, b) = (within(low), within(high));
        let [nx, ny] = [self.count[0] + 1, self.count[1] + 1];
        let at = |x: usize, y: usize, z: usize| self.all[x + nx * (y + ny * z)];
        at(b[0], b[1], b[2]) - at(a[0], b[1], b[2]) - at(b[0], a[1], b[2]) - at(b[0], b[1], a[2])
            + at(a[0], a[1], b[2])
            + at(a[0], b[1], a[2])
            + at(b[0], a[1], a[2])
            - at(a[0], a[1], a[2])
    }
}

/// How a cube of `n` cells stands to its cell.
#[derive(Clone, Copy)]
enum Stands {
    /// The cell in the middle: `2 n - 1` cells wide.
    Around,
    /// With the cell in the middle of one of its sides, reaching from there
    /// to one way along an axis.
    From { axis: usize, up: bool },
}

impl Stands {
    fn cells(self, at: [i64; 3], n: i64) -> ([i64; 3], [i64; 3]) {
        let (mut low, mut high) = (at.map(|v| v - n + 1), at.map(|v| v + n));
        if let Stands::From { axis, up } = self {
            let wide = 2 * n - 1;
            match up {
                true => (low[axis], high[axis]) = (at[axis], at[axis] + wide),
                false => (low[axis], high[axis]) = (at[axis] + 1 - wide, at[axis] + 1),
            }
        }
        (low, high)
    }
}

impl Cells {
    /// The largest mean of power over cubes that weigh `mass`, kg; `None` when
    /// no cube with enough of the bodies in it weighs that much.
    pub fn strongest_mean(&self, mass: f64) -> Option<Mean> {
        let power = Sums::of(self.count, |i| self.power[i]);
        let weight = Sums::of(self.count, |i| self.mass[i]);
        let full = Sums::of(self.count, |i| f64::from(u8::from(self.mass[i] > 0.0)));
        let most = *self.count.iter().max()? as i64 + 1;
        let mut best: Option<Mean> = None;
        // The mean over one cube, or `None` when it has too much air or never
        // weighs enough.
        let mean = |at: [i64; 3], stands: Stands| -> Option<f64> {
            let weighs = |n: i64| {
                let (low, high) = stands.cells(at, n);
                weight.between(low, high)
            };
            if weighs(most) < mass {
                return None;
            }
            let (mut below, mut above) = (0, most);
            while above - below > 1 {
                let n = (below + above) / 2;
                match weighs(n) >= mass {
                    true => above = n,
                    false => below = n,
                }
            }
            let (low, high) = stands.cells(at, above);
            let cells: i64 = (0..3).map(|k| high[k] - low[k]).product();
            if full.between(low, high) < (1.0 - AIR) * cells as f64 {
                return None;
            }
            // Between two sizes as the mass says.
            let part = |n: i64| {
                let (low, high) = stands.cells(at, n);
                match n {
                    0 => [0.0; 2],
                    _ => [weight.between(low, high), power.between(low, high)],
                }
            };
            let ([m0, p0], [m1, p1]) = (part(below), part(above));
            Some((p0 + (p1 - p0) * (mass - m0) / (m1 - m0)) / mass)
        };
        let [nx, ny, nz] = self.count;
        for i in (0..nx * ny * nz).filter(|i| self.mass[*i] > 0.0) {
            let cell = [i % nx, i / nx % ny, i / (nx * ny)];
            let at = cell.map(|v| v as i64);
            let found = mean(at, Stands::Around).or_else(|| {
                let ways = (0..6).map(|w| Stands::From {
                    axis: w / 2,
                    up: w % 2 == 0,
                });
                ways.filter_map(|w| mean(at, w)).reduce(f64::max)
            });
            if let Some(value) = found.filter(|v| best.is_none_or(|b| *v > b.value)) {
                best = Some(Mean {
                    value,
                    at: std::array::from_fn(|k| {
                        self.origin[k] + self.size * (cell[k] as f64 + 0.5)
                    }),
                });
            }
        }
        best
    }
}

/// The largest `c* H c` with `|c_m| = sizes[m]` and any phases; `h` is its own
/// mirror image. One phase after the other is set best, from `starts` starts.
pub fn worst_phases(h: &Matrix, sizes: &[f64]) -> f64 {
    const STARTS: usize = 20;
    const ROUNDS: usize = 200;
    let n = sizes.len();
    let value = |c: &[c64]| -> f64 {
        let row = |i: usize| -> c64 { (0..n).map(|j| h.at(i, j) * c[j]).sum() };
        (0..n).map(|i| (c[i].conj() * row(i)).re).sum()
    };
    let mut best = f64::NEG_INFINITY;
    for start in 0..STARTS {
        // Phases spread without a pattern, the same in every run.
        let turn = |i: usize| (start * (i + 1)) as f64 * 2.399_963;
        let mut c: Vec<c64> = (0..n)
            .map(|i| c64::new(turn(i).cos(), turn(i).sin()) * sizes[i])
            .collect();
        let mut last = value(&c);
        for _ in 0..ROUNDS {
            for i in 0..n {
                let others = (0..n).filter(|j| *j != i);
                let sum: c64 = others.map(|j| h.at(i, j) * c[j]).sum();
                if sum.norm() > 0.0 {
                    c[i] = sum / sum.norm() * sizes[i];
                }
            }
            let now = value(&c);
            let still = now - last <= 1e-12 * now.abs();
            last = now;
            if still {
                break;
            }
        }
        best = best.max(last);
    }
    best
}

/// The largest `c* H c` with `Σ |c_m|² = 1`.
pub fn worst_mixture(h: &Matrix) -> Option<f64> {
    let n = h.size;
    let m = Mat::from_fn(n, n, |i, j| (h.at(i, j) + h.at(j, i).conj()) * 0.5);
    let values = m.self_adjoint_eigenvalues(Side::Lower).ok()?;
    values.into_iter().reduce(f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Z0;

    /// Flat tissue at 900 MHz (41.5, 0.97 S/m, 1000 kg/m³) with a wave of 10
    /// W/m² straight at it; worked out beside the program.
    #[test]
    fn a_wave_on_flat_tissue() {
        let k = crate::wave_number(9e8);
        // S/m to 1/(ohm mm).
        let carried = 0.97e-3;
        let e = c64::new(41.5, -carried * Z0 / k);
        let root = e.sqrt();
        let through = c64::new(2.0, 0.0) / (root + 1.0);
        let fall = -k * root.im;
        assert!((1.0 / fall - 36.1591).abs() < 1e-3);
        // Peak field, V/mm, for 10 W/m².
        let field = (2.0 * 1e-5 * Z0).sqrt() * through.norm();
        let density = 1e-6;
        let at = |z: f64| 0.5 * carried * field * field * (-2.0 * fall * z).exp();
        assert!((at(0.0) / density - 0.243567).abs() < 1e-5);
        let count = [40, 40, 40];
        let cells = Cells {
            origin: [0.0; 3],
            size: 1.0,
            count,
            power: (0..64000).map(|i| at((i / 1600) as f64 + 0.5)).collect(),
            mass: vec![density; 64000],
        };
        for (mass, wanted) in [(1e-3, 0.187083), (1e-2, 0.142318)] {
            let found = cells.strongest_mean(mass).unwrap();
            assert!((found.value / wanted - 1.0).abs() < 0.04, "{found:?}");
            assert!(found.at[2] < 12.0);
        }
        // The whole block weighs 64 g.
        assert_eq!(cells.strongest_mean(0.1), None);
    }

    #[test]
    fn the_worst_of_two_sources() {
        let h = Matrix {
            size: 2,
            values: vec![
                c64::new(2.0, 0.0),
                c64::new(0.6, 0.3),
                c64::new(0.6, -0.3),
                c64::new(1.0, 0.0),
            ],
        };
        assert!((worst_phases(&h, &[1.0, 1.0]) - 4.341641).abs() < 1e-6);
        assert!((2.0 * worst_mixture(&h).unwrap() - 4.673320).abs() < 1e-6);
        assert!((worst_phases(&h, &[1.0, 0.0]) - 2.0).abs() < 1e-12);
    }
}
