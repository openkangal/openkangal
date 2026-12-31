// SPDX-License-Identifier: AGPL-3.0-or-later
//! Resonances of a space: the lowest frequencies at which the pressure in it
//! swings by itself. Its walls are rigid; where it is open wide to the
//! outside the pressure is zero. Design: `docs/design/sound.md`,
//! "Resonances".

use crate::room::hold;
use crate::{SoundError, Space};
use kangal_linsolve::{largest_pairs, orthonormal, Analysis, Cholesky, Csr, Pencil, SolveError};
use std::f64::consts::TAU;

/// One resonance.
#[derive(Clone, Debug)]
pub struct Resonance {
    pub frequency: f64,
    /// At the nodes; the largest is 1.
    pub pressure: Vec<f64>,
    /// Elements in the length of a wave of this frequency.
    pub per_wave: f64,
}

/// The shift, in units of the square of the speed over the size of the space:
/// small beside the first resonance of a box, large beside rounding.
const SHIFT: f64 = 1e-3;
/// How well the energy of a shape must agree with its frequency.
const AGREES: f64 = 1e-3;

struct Swinging<'a> {
    factor: Cholesky,
    mass: &'a Csr,
    /// The pressure is zero at these nodes.
    open: Vec<bool>,
}

impl Swinging<'_> {
    fn free(&self, mut v: Vec<f64>) -> Vec<f64> {
        for (v, open) in v.iter_mut().zip(&self.open) {
            if *open {
                *v = 0.0;
            }
        }
        v
    }
}

impl Pencil for Swinging<'_> {
    fn size(&self) -> usize {
        self.open.len()
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        Ok(self.free(self.factor.solve(&self.free(b.to_vec()))?))
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        let b: Vec<_> = b.iter().map(|b| self.free(b.clone())).collect();
        let x = self.factor.solve_all(&b)?;
        Ok(x.into_iter().map(|x| self.free(x)).collect())
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        self.mass.matvec(x, y);
        for (y, open) in y.iter_mut().zip(&self.open) {
            if *open {
                *y = 0.0;
            }
        }
    }
}

/// The `count` lowest resonances of `space`, by rising frequency. At the
/// nodes `open` the pressure is zero. That the pressure of a closed space can
/// rise as a whole is no resonance and left out.
pub fn resonances(
    space: &Space,
    open: &[u32],
    count: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Resonance>, SoundError> {
    let size = space.mesh.nodes.len();
    let mut is_open = vec![false; size];
    for n in open {
        let node = is_open.get_mut(*n as usize);
        *node.ok_or_else(|| SoundError::BadReference(format!("node {n}")))? = true;
    }
    if count == 0 {
        return Ok(Vec::new());
    }
    // In terms of the square of the wave number: the speed comes in at the
    // end.
    let shift = SHIFT / extent2(&space.mesh.nodes);
    let mut a = space.stiffness.clone();
    for (a, m) in a.vals.iter_mut().zip(&space.mass.vals) {
        *a += shift * m;
    }
    hold(&mut a, &is_open, 1.0);
    let factor = Analysis::of(&a)?.factor(&a, stopped)?;
    let swinging = Swinging {
        factor,
        mass: &space.mass,
        open: is_open,
    };
    let known = orthonormal(&swinging, even(space, &swinging.open));
    let pairs = largest_pairs(&swinging, &known, count, stopped)?;

    let mut out = Vec::with_capacity(pairs.len());
    let mut work = vec![0.0; size];
    for pair in pairs {
        let mut pressure = pair.vector;
        a.matvec(&pressure, &mut work);
        let energy: f64 = pressure.iter().zip(&work).map(|(x, y)| x * y).sum();
        let off = (energy * pair.theta - 1.0).abs();
        if !(off <= AGREES) {
            return Err(SolveError::NoConvergence(off).into());
        }
        let square = 1.0 / pair.theta - shift;
        if !(square > 0.0) {
            return Err(SolveError::NotPositiveDefinite.into());
        }
        let frequency = square.sqrt() * space.medium.speed / TAU;
        let by = |m: f64, p: &f64| if p.abs() > m.abs() { *p } else { m };
        let largest = pressure.iter().fold(0.0, by);
        pressure.iter_mut().for_each(|p| *p /= largest);
        out.push(Resonance {
            frequency,
            pressure,
            per_wave: space.fineness.per_wave(frequency, space.medium.speed),
        });
    }
    out.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
    Ok(out)
}

/// An even pressure in each connected part of the space without an opening.
fn even(space: &Space, open: &[bool]) -> Vec<Vec<f64>> {
    let part = space.parts();
    let count = part.iter().max().map_or(0, |m| m + 1);
    let mut closed = vec![true; count];
    for (p, open) in part.iter().zip(open) {
        closed[*p] &= !open;
    }
    let of = |k: usize| part.iter().map(|p| f64::from(u8::from(*p == k))).collect();
    (0..count).filter(|k| closed[*k]).map(of).collect()
}

/// The square of the diagonal of the box around `nodes`.
pub(crate) fn extent2(nodes: &[[f64; 3]]) -> f64 {
    let along = |k: usize| {
        let ends = nodes.iter().map(|p| p[k]);
        let (low, high) = ends.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
        (high - low).powi(2)
    };
    (0..3).map(along).sum()
}

#[cfg(test)]
#[path = "resonances_tests.rs"]
mod tests;
