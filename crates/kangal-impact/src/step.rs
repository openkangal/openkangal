// SPDX-License-Identifier: AGPL-3.0-or-later
//! The longest stable step. Central differences stay stable up to `2 / w`,
//! `w` the highest natural frequency, and no assembled mesh has a higher one
//! than its worst element alone. That one is bounded from its present shape:
//! the largest eigenvalue of a symmetric positive matrix `s` is at most the
//! eighth root of the trace of `s` to the eighth. Design:
//! `docs/design/impact.md`, "Steps".

use crate::bodies::{Bodies, Cell, Solid, State};
use crate::parallel;
use crate::vec3::V3;
use kangal_fe::nonlinear::Law;

/// Entries of a strain that make the energy a sum of squares: the change of
/// volume, three stretches and three shears without it.
const ROWS: usize = 7;

/// A square matrix, row by row.
struct Square {
    size: usize,
    values: Vec<f64>,
}

pub(crate) struct Steps {
    /// Per body the elastic constants.
    laws: Vec<Law>,
    viscosity: [f64; 2],
    threads: usize,
}

impl Steps {
    pub fn new(laws: Vec<Law>, viscosity: [f64; 2], threads: usize) -> Steps {
        Steps {
            laws,
            viscosity,
            threads,
        }
    }

    /// The longest stable step of the whole elements.
    pub fn longest(&self, bodies: &Bodies, state: &State) -> f64 {
        let each = self.each(bodies, state).into_iter().flatten();
        each.fold(f64::INFINITY, f64::min)
    }

    /// That of every element, by body; infinite for broken ones and those of
    /// rigid bodies.
    pub fn each(&self, bodies: &Bodies, state: &State) -> Vec<Vec<f64>> {
        let mut out = Vec::with_capacity(bodies.solids.len());
        for ((solid, law), cells) in bodies.solids.iter().zip(&self.laws).zip(&state.cells) {
            let mut own = vec![f64::INFINITY; cells.len()];
            let mut nothing = vec![(); cells.len()];
            parallel::each(
                self.threads,
                (&mut own, &mut nothing),
                [1, 1],
                |e, out, _| {
                    if cells[e].whole && !solid.rigid {
                        out[0] = self.of_element(solid, law, state, e, &cells[e]);
                    }
                },
            );
            out.push(own);
        }
        out
    }

    fn of_element(&self, solid: &Solid, law: &Law, state: &State, e: usize, cell: &Cell) -> f64 {
        let highest = highest(solid, law, state, e);
        // The viscosity shortens the step.
        let [linear, square] = self.viscosity;
        let volume = solid.volume(e);
        let length = solid.length(e);
        let density = solid.density / cell.ratio;
        let power = cell.smoothing / (cell.ratio * volume);
        // power = density (linear sound length rate² + ...): the rate back.
        let rate = (power / (density * linear.max(1e-3) * solid.sound * length))
            .abs()
            .sqrt();
        let damped = linear + square * square * length * rate / solid.sound;
        let part = 0.5 * damped * length * highest / solid.sound;
        2.0 / highest * ((1.0 + part * part).sqrt() - part)
    }
}

/// A bound of the highest natural frequency of element `e` alone, rad/s.
fn highest(solid: &Solid, law: &Law, state: &State, e: usize) -> f64 {
    let own = &solid.particles;
    let (points, nodes) = (own.points(e), own.element(e).len());
    let mass = solid.weight(e);
    let moved = solid.moved(&state.u, e);
    let (bulk, shear) = (law.bulk().sqrt(), (2.0 * law.shear()).sqrt());
    // One column for each freedom: what it does to the rows of the energy.
    let (rows, columns) = (ROWS * points, 3 * nodes);
    let mut does = vec![0.0; rows * columns];
    let parts: Vec<f64> = (0..nodes)
        .map(|a| 1.0 / (mass * solid.part(e, a)).sqrt())
        .collect();
    for (p, block) in does.chunks_exact_mut(ROWS * columns).enumerate() {
        let (volume, slopes) = own.point(e, p);
        let f = own.gradient(e, p, &moved);
        let slopes = present(slopes, &f, matches!(law, Law::Rubber { .. }), volume);
        for (a, inverse) in parts.iter().enumerate() {
            let g = slopes[a].map(|g| g * inverse);
            for i in 0..3 {
                let mut set = |row: usize, v: f64| block[row * columns + 3 * a + i] = v;
                set(0, bulk * g[i]);
                for k in 0..3 {
                    let own = if k == i { 2.0 } else { -1.0 };
                    set(1 + k, shear * g[i] * own / 3.0);
                    // Shears yz, xz, xy.
                    if k != i {
                        set(4 + 3 - i - k, shear * g[k] / 2f64.sqrt());
                    }
                }
            }
        }
    }
    let four = squared(&squared(&smaller(&does, rows, columns)));
    let trace: f64 = four.values.iter().map(|v| v * v).sum();
    trace.powf(0.125).sqrt()
}

/// `a aᵀ` or `aᵀ a`, whichever is smaller: but for zeros they have the same
/// eigenvalues.
fn smaller(a: &[f64], rows: usize, columns: usize) -> Square {
    let size = rows.min(columns);
    let mut values = vec![0.0; size * size];
    if rows <= columns {
        for (r, one) in a.chunks_exact(columns).enumerate() {
            for (c, other) in a.chunks_exact(columns).enumerate() {
                values[r * size + c] = one.iter().zip(other).map(|(x, y)| x * y).sum();
            }
        }
    } else {
        for row in a.chunks_exact(columns) {
            for (x, out) in row.iter().zip(values.chunks_exact_mut(size)) {
                out.iter_mut().zip(row).for_each(|(o, y)| *o += x * y);
            }
        }
    }
    Square { size, values }
}

/// The slopes of the shape functions on the deformed body, times the root of
/// the present volume. Rubber also resists on the undeformed one.
fn present(slopes: &[V3], f: &[V3; 3], rubber: bool, volume: f64) -> Vec<V3> {
    let cofactor = |i: usize, j: usize| {
        let (a, b) = ((i + 1) % 3, (i + 2) % 3);
        let (c, d) = ((j + 1) % 3, (j + 2) % 3);
        f[a][c] * f[b][d] - f[a][d] * f[b][c]
    };
    let j = (0..3)
        .map(|k| f[0][k] * cofactor(0, k))
        .sum::<f64>()
        .max(1e-6);
    let of = |g: &V3| -> V3 {
        std::array::from_fn(|i| {
            let turned = (0..3).map(|k| cofactor(i, k) * g[k]).sum::<f64>() / j;
            let own = if rubber { g[i].abs() } else { 0.0 };
            volume.sqrt() * (turned + own * turned.signum())
        })
    };
    slopes.iter().map(of).collect()
}

/// Of a symmetric one.
fn squared(m: &Square) -> Square {
    smaller(&m.values, m.size, m.size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both ways round have the same trace of the eighth power.
    #[test]
    fn both_products_have_the_same_eigenvalues() {
        let a = [1.0, 2.0, 0.5, -1.0, 0.3, 0.7];
        let turned = [1.0, -1.0, 2.0, 0.3, 0.5, 0.7];
        let trace = |m: Square| {
            let four = squared(&squared(&m));
            four.values.iter().map(|v| v * v).sum::<f64>()
        };
        let (wide, tall) = (trace(smaller(&a, 2, 3)), trace(smaller(&turned, 3, 2)));
        assert!((wide / tall - 1.0).abs() < 1e-12, "{wide} {tall}");
    }
}
