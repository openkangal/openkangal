// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lowest vibrations of a body on a grid (docs/design/
//! topology-optimisation.md, "Frequency"): `K v = λ M v` for several `v` at
//! once by the block iteration of Knyazev, "Toward the optimal preconditioned
//! eigensolver" (2001). Each step takes the best vectors out of the present ones,
//! what is left over after a cycle over the coarser grids, and the last steps.
//!
//! The best are those with the largest `v · M v` for `v · K v = 1`: void
//! voxels have stiffness but no mass, so `K` can be the measure and `M`
//! cannot.

use super::solve::{add, dot, Displacements, Prepared};
use super::turning::eigen;
use super::ElasticError;

/// The lowest vibrations, the lowest first.
#[derive(Clone, Debug, Default)]
pub(crate) struct Modes {
    /// `λ = ω²`, 1/s², one for each of `shapes`.
    pub values: Vec<f64>,
    /// With `v · M v = 1`; their compliance is `λ`.
    pub shapes: Vec<Displacements>,
}

/// Steps after which it is given up.
const STEPS: usize = 200;
/// Directions that add less than this to the others are dropped.
const ALIKE: f64 = 1e-11;
/// Under this part of the highest of a block a value is a free motion.
const FREE: f64 = 1e-10;

/// A vector with what the stiffness and the mass make of it.
#[derive(Clone)]
struct Own {
    v: Vec<f64>,
    k: Vec<f64>,
    m: Vec<f64>,
}

/// `Σ part · own`.
fn mixed<'a>(size: usize, parts: impl Iterator<Item = (f64, &'a Own)>) -> Own {
    let zero = || vec![0.0; size];
    let mut out = Own {
        v: zero(),
        k: zero(),
        m: zero(),
    };
    for (w, own) in parts {
        add(&mut out.v, w, &own.v);
        add(&mut out.k, w, &own.k);
        add(&mut out.m, w, &own.m);
    }
    out
}

/// The best `count` mixtures of `all`: their parts, and `v · M v` of each when
/// `v · K v` is 1.
fn best(all: &[&Own], count: usize) -> Vec<(f64, Vec<f64>)> {
    let n = all.len();
    let size: Vec<f64> = all.iter().map(|o| dot(&o.v, &o.k).sqrt()).collect();
    let part = |r: usize| if size[r] > 0.0 { 1.0 / size[r] } else { 0.0 };
    let table = |of: &dyn Fn(usize, usize) -> f64| -> Vec<Vec<f64>> {
        let mut out = vec![vec![0.0; n]; n];
        for r in 0..n {
            for c in 0..=r {
                let v = of(r, c) * part(r) * part(c);
                (out[r][c], out[c][r]) = (v, v);
            }
        }
        out
    };
    let stiff = table(&|r, c| dot(&all[r].v, &all[c].k));
    let heavy = table(&|r, c| dot(&all[r].v, &all[c].m));
    // Mixtures of length 1 that are square to each other in the stiffness.
    let own = eigen(stiff);
    let most = own.first().map_or(0.0, |o| o.0);
    let square: Vec<Vec<f64>> = (own.into_iter())
        .filter(|(v, _)| *v > ALIKE * most)
        .map(|(v, x)| x.iter().map(|x| x / v.sqrt()).collect())
        .collect();
    let through = |a: &[f64], b: &[f64]| -> f64 {
        let rows = heavy.iter().zip(a);
        rows.map(|(row, a)| a * row.iter().zip(b).map(|(h, b)| h * b).sum::<f64>())
            .sum()
    };
    let small = (square.iter())
        .map(|a| square.iter().map(|b| through(a, b)).collect())
        .collect();
    let found = eigen(small).into_iter().take(count);
    found
        .map(|(value, y)| {
            let mut out = vec![0.0; n];
            for (y, s) in y.iter().zip(&square) {
                for (r, (o, s)) in out.iter_mut().zip(s).enumerate() {
                    *o += y * s * part(r);
                }
            }
            (value, out)
        })
        .collect()
}

/// Numbers without a pattern, the same ones every time.
fn scattered(seed: usize, n: usize) -> f64 {
    let mixed = (n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((seed as u64 + 1) << 17);
    let mixed = (mixed ^ (mixed >> 31)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (mixed >> 32) as f64 / f64::from(u32::MAX) - 0.5
}

impl Prepared<'_> {
    /// The `wanted` lowest vibrations with the masses `mass` of all
    /// displacements, t. `start`: some that are near; as many as it has, or
    /// two more than wanted, go through the steps together. Those wanted are
    /// good when all but `residual` of their forces is in balance.
    pub(crate) fn lowest(
        &mut self,
        mass: &[f64],
        wanted: usize,
        start: &[Displacements],
        residual: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Modes, ElasticError> {
        let size = mass.len();
        let moves = self.moving_places();
        let block = wanted + 2;
        let mut now: Vec<Own> = Vec::with_capacity(block);
        for b in 0..block {
            if stopped() {
                return Err(ElasticError::Stopped);
            }
            let v = match start.get(b) {
                Some(s) if s.values.len() == size => {
                    let own = s.values.iter().zip(&moves);
                    own.map(|(v, m)| if *m { *v } else { 0.0 }).collect()
                }
                _ => {
                    // Masses pushed about at random: smooth, and with some of
                    // every low shape.
                    let push = (0..size).map(|n| match moves[n] {
                        true => mass[n] * scattered(b, n),
                        false => 0.0,
                    });
                    let push: Vec<f64> = push.collect();
                    let mut v = vec![0.0; size];
                    self.cycle.cycle(&push, &mut v)?;
                    v
                }
            };
            now.push(self.own(v, mass));
        }
        let mut steps: Vec<Own> = Vec::new();
        let mut values: Vec<f64> = Vec::new();
        let mut left: f64 = f64::INFINITY;
        for step in 0..STEPS {
            if stopped() {
                return Err(ElasticError::Stopped);
            }
            // What the present ones leave unbalanced.
            let mut more = Vec::new();
            if step > 0 {
                left = 0.0;
                for (b, (own, value)) in now.iter().zip(&values).enumerate() {
                    let mut r = own.k.clone();
                    add(&mut r, -value, &own.m);
                    let all = dot(&own.k, &own.k).sqrt();
                    let off = dot(&r, &r).sqrt() / all;
                    if b < wanted {
                        left = kangal_field::larger(left, off);
                    }
                    more.push(r);
                }
                if left <= residual {
                    break;
                }
                for r in &mut more {
                    let mut z = vec![0.0; size];
                    self.cycle.cycle(r, &mut z)?;
                    *r = z;
                }
            }
            let more: Vec<Own> = more.into_iter().map(|v| self.own(v, mass)).collect();
            let all: Vec<&Own> = now.iter().chain(&more).chain(&steps).collect();
            let found = best(&all, block);
            // No mass moves with them, or not enough of them are left.
            let sound = |v: &f64| v.is_finite() && *v > 0.0;
            if found.len() < wanted || !found.iter().take(wanted).all(|f| sound(&f.0)) {
                return Err(ElasticError::NotHeld);
            }
            let old = now.len();
            let of = |parts: &[f64], from: usize| {
                let own = parts.iter().copied().zip(all.iter().copied());
                mixed(size, own.skip(from).filter(|p| p.0 != 0.0))
            };
            let next: Vec<Own> = found.iter().map(|(_, p)| of(p, 0)).collect();
            let went: Vec<Own> = match step {
                0 => Vec::new(),
                _ => found.iter().map(|(_, p)| of(p, old)).collect(),
            };
            values = found.iter().map(|(v, _)| 1.0 / v).collect();
            (now, steps) = (next, went);
        }
        if !(left <= ROUGH) {
            return Err(ElasticError::NoConvergence(left));
        }
        let most = values[wanted - 1];
        if values[0] <= FREE * most {
            return Err(ElasticError::NotHeld);
        }
        // From v · K v = 1 to v · M v = 1.
        let shapes = now.into_iter().zip(&values).map(|(own, value)| {
            let part = value.sqrt();
            Displacements {
                values: own.v.into_iter().map(|v| v * part).collect(),
                compliance: *value,
                iterations: 0,
                residual: left,
            }
        });
        Ok(Modes {
            shapes: shapes.collect(),
            values,
        })
    }

    fn own(&self, v: Vec<f64>, mass: &[f64]) -> Own {
        let mut k = vec![0.0; v.len()];
        self.stiffly(&v, &mut k);
        Own {
            m: v.iter().zip(mass).map(|(v, m)| v * m).collect(),
            k,
            v,
        }
    }
}

/// More than this unbalanced is no vibration.
const ROUGH: f64 = 0.05;
