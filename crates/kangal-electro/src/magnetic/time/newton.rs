// SPDX-License-Identifier: AGPL-3.0-or-later
//! The field at the end of a step: the lowest place of the energy of the
//! field, of `(k/2) (A - Aₛ)ᵀ Mσ (A - Aₛ)` for the metal, and of the voltage
//! left over in each coil, `v² / (2 k R)`. A step that is too long is halved.

use crate::magnetic::equations::Equations;
use crate::magnetic::ready::Lead;
use crate::magnetic::solve::change_of;
use crate::{small, ElectroError, SolveOptions};
use kangal_linsolve::Csr;

const STEPS: usize = 60;
const HALVINGS: usize = 30;
const SETTLED: f64 = 1e-6;

pub(super) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

pub(super) fn product(a: &Csr, x: &[f64]) -> Vec<f64> {
    let mut y = vec![0.0; x.len()];
    a.matvec(x, &mut y);
    y
}

/// What the metal keeps.
pub(super) struct Kept<'a> {
    /// `a₀ / h`, 1/s.
    pub rate: f64,
    pub metal: &'a Csr,
    /// `Aₛ`, at the free unknowns.
    pub from: Vec<f64>,
}

#[derive(Clone, Copy)]
pub(super) enum Flow {
    /// A.
    Given(f64),
    /// V, ohm, and the linkage the coil comes from, V·s.
    Voltage { u: f64, r: f64, from: f64 },
}

pub(super) struct CoilNow<'a> {
    /// The right side of 1 A in one turn, at every unknown and at the free ones.
    pub all: &'a [f64],
    pub free: &'a [f64],
    pub flow: Flow,
}

/// The equations of a step ready to be solved.
pub(super) struct Ready {
    pub rate: f64,
    slope: Csr,
    lead: Lead,
    /// The answers to 1 A in each coil with a voltage.
    coils: Vec<Vec<f64>>,
}

struct Left {
    side: Vec<f64>,
    energy: f64,
    currents: Vec<f64>,
}

pub(super) struct Problem<'a> {
    pub equations: &'a Equations<'a>,
    pub kept: Option<Kept<'a>>,
    pub coils: Vec<CoilNow<'a>>,
}

impl Problem<'_> {
    fn rate(&self) -> f64 {
        self.kept.as_ref().map_or(0.0, |k| k.rate)
    }

    fn all(&self, x: &[f64]) -> Vec<f64> {
        let nothing = vec![0.0; self.equations.space.size()];
        self.equations.numbers.all(x, &nothing)
    }

    fn left(&self, x: &[f64]) -> Result<Left, ElectroError> {
        let mut given = vec![0.0; self.equations.space.size()];
        for c in &self.coils {
            if let Flow::Given(i) = c.flow {
                given.iter_mut().zip(c.all).for_each(|(s, u)| *s += i * u);
            }
        }
        let own = self.equations.left(&self.all(x), &given)?;
        let mut out = Left {
            side: self.equations.numbers.free(&own.side),
            energy: own.energy,
            currents: Vec::new(),
        };
        if let Some(k) = &self.kept {
            let off: Vec<f64> = x.iter().zip(&k.from).map(|(a, b)| a - b).collect();
            let held = product(k.metal, &off);
            out.energy += 0.5 * k.rate * dot(&off, &held);
            (out.side.iter_mut().zip(&held)).for_each(|(s, h)| *s -= k.rate * h);
        }
        let rate = self.rate();
        for c in &self.coils {
            out.currents.push(match c.flow {
                Flow::Given(i) => i,
                Flow::Voltage { u, r, from } => {
                    let v = u - rate * (dot(c.free, x) - from);
                    out.energy += 0.5 * v * v / (rate * r);
                    let i = v / r;
                    (out.side.iter_mut().zip(c.free)).for_each(|(s, u)| *s += i * u);
                    i
                }
            });
        }
        Ok(out)
    }

    /// The coils with a voltage, and their resistance.
    fn fed(&self) -> Vec<(&CoilNow<'_>, f64)> {
        let own = self.coils.iter().filter_map(|c| match c.flow {
            Flow::Voltage { r, .. } => Some((c, r)),
            Flow::Given(_) => None,
        });
        own.collect()
    }

    fn ready(&self, x: &[f64], options: &SolveOptions) -> Result<Ready, ElectroError> {
        let mut slope = self.equations.slope(&self.all(x))?;
        if let Some(k) = &self.kept {
            let own = slope.vals.iter_mut().zip(&k.metal.vals);
            own.for_each(|(s, m)| *s += k.rate * m);
        }
        let none = || ElectroError::BadMesh("it holds nothing that is unknown".into());
        let lead = Lead::new(&slope, self.equations.are_edges(), options)?.ok_or_else(none)?;
        let sides: Vec<Vec<f64>> = self.fed().iter().map(|(c, _)| c.free.to_vec()).collect();
        let coils = lead.solve(self.equations.joined(&slope), &sides, options)?;
        Ok(Ready {
            rate: self.rate(),
            slope,
            lead,
            coils,
        })
    }

    /// The step that takes away `side`.
    fn step(
        &self,
        own: &Ready,
        side: &[f64],
        options: &SolveOptions,
    ) -> Result<Vec<f64>, ElectroError> {
        let a = self.equations.joined(&own.slope);
        let mut out = own.lead.solve(a, &[side.to_vec()], options)?.remove(0);
        // `(S + Σ w c cᵀ) x = side`, w = rate / R.
        let mut matrix = Vec::new();
        let mut b = Vec::new();
        for (k, (c, r)) in self.fed().into_iter().enumerate() {
            let mut row: Vec<f64> = own.coils.iter().map(|y| dot(c.free, y)).collect();
            row[k] += r / own.rate;
            matrix.push(row);
            b.push(dot(c.free, &out));
        }
        if b.is_empty() {
            return Ok(out);
        }
        let z = small::solve(matrix, b).ok_or_else(|| {
            ElectroError::NoWay("two coils are one: their currents are not told apart".into())
        })?;
        for (z, y) in z.iter().zip(&own.coils) {
            out.iter_mut().zip(y).for_each(|(o, y)| *o -= z * y);
        }
        Ok(out)
    }

    /// The field and the currents of the coils. `ready`: the equations of
    /// the step before; they serve again when `is_same` and nothing bends.
    pub fn solve(
        &self,
        first: &[f64],
        ready: &mut Option<Ready>,
        is_same: bool,
        options: &SolveOptions,
    ) -> Result<(Vec<f64>, Vec<f64>), ElectroError> {
        let bends = self.equations.model.is_curved();
        let mut x = first.to_vec();
        let mut left = self.left(&x)?;
        let mut change = f64::INFINITY;
        for _ in 0..STEPS {
            if (options.stopped)() {
                return Err(ElectroError::Stopped);
            }
            let serves = |r: &&Ready| is_same && !bends && r.rate == self.rate();
            if ready.as_ref().filter(serves).is_none() {
                *ready = Some(self.ready(&x, options)?);
            }
            let Some(own) = ready.as_ref() else {
                return Err(ElectroError::TooLarge);
            };
            let step = self.step(own, &left.side, options)?;
            let down = dot(&step, &left.side);
            let mut part = 1.0;
            let mut halvings = 0;
            let next = loop {
                let next: Vec<f64> = x.iter().zip(&step).map(|(x, s)| x + part * s).collect();
                let found = self.left(&next)?;
                let level = 1e-12 * left.energy.abs().max(found.energy.abs());
                if !bends || found.energy <= left.energy - 1e-4 * part * down + level {
                    left = found;
                    break next;
                }
                halvings += 1;
                part *= 0.5;
                if halvings == HALVINGS {
                    return Err(ElectroError::NotSettled(change.min(1.0)));
                }
            };
            let size = dot(&next, &product(&own.slope, &next));
            let moved = part * part * dot(&step, &product(&own.slope, &step));
            change = change_of(moved, size, left.energy);
            x = next;
            if !bends || change <= SETTLED {
                return Ok((x, left.currents));
            }
        }
        Err(ElectroError::NotSettled(change))
    }
}
