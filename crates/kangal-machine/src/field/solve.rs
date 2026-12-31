// SPDX-License-Identifier: AGPL-3.0-or-later
//! Newton's method for the potential: each step is shortened until the
//! energy of the field, less that of the currents, falls. That sum has one
//! lowest place, since no curve of iron falls.

use super::{Element, Field, Law, PHASES};
use crate::plane::{dot, times, P};
use crate::MachineError;
use kangal_electro::MU_0;
use kangal_linsolve::Csr;

/// A step that changes the potential by less than this part is the last.
const SETTLED: f64 = 1e-7;
const STEPS: usize = 60;

/// The field at one angle of the rotor.
#[derive(Clone, Debug)]
pub struct State {
    /// rad, against how it was drawn.
    pub angle: f64,
    /// A, in one conductor of each winding.
    pub currents: [f64; PHASES],
    pub(crate) potential: Vec<f64>,
    /// The energy of the field less that of the currents, J/mm, whole machine.
    /// Its fall with the angle is the torque.
    pub lowest: f64,
    /// The energy of the field, J/mm, whole machine.
    pub energy: f64,
}

/// How a material answers the slopes `g` of the potential at one place.
struct Answer {
    energy: f64,
    /// Turned with the slopes: `H·δB` is its product with those of `δA`.
    force: P,
    /// Along and across `g`: `ν` and what the curve adds along it.
    plain: f64,
    more: f64,
}

fn answer(law: &Law, remanence: Option<P>, g: P) -> Answer {
    match law {
        Law::Straight(mu) => {
            let nu = 1.0 / (MU_0 * mu);
            // B is g turned to the right; so the remanence goes to the left.
            let g = remanence.map_or(g, |[x, y]| [g[0] + y, g[1] - x]);
            Answer {
                energy: 0.5 * nu * dot(g, g),
                force: times(nu, g),
                plain: nu,
                more: 0.0,
            }
        }
        Law::Curve(curve) => {
            let b = dot(g, g).sqrt();
            let at = curve.at(b);
            let nu = if b > 1e-15 { at.h / b } else { at.slope };
            Answer {
                energy: at.energy,
                force: times(nu, g),
                plain: nu,
                more: if b > 1e-15 {
                    (at.slope - nu) / (b * b)
                } else {
                    0.0
                },
            }
        }
    }
}

/// Room for the numbers of one solution after the other.
pub(crate) struct Solver<'a> {
    field: &'a Field,
    matrix: Csr,
    across: Vec<f64>,
    across_at: Option<f64>,
}

static EMPTY: Law = Law::Straight(1.0);

impl<'a> Solver<'a> {
    pub fn new(field: &'a Field) -> Solver<'a> {
        Solver {
            field,
            matrix: field.pattern.clone(),
            across: Vec::new(),
            across_at: None,
        }
    }

    fn turn_to(&mut self, angle: f64) {
        if self.across_at != Some(angle) {
            let [inner, outer] = self.field.circles(angle);
            self.across = self.field.ring.across(inner, outer);
            self.across_at = Some(angle);
        }
    }

    /// The current through each mm² of an element.
    fn density(&self, e: &Element, currents: &[f64; PHASES]) -> f64 {
        let Some(r) = e.region else { return 0.0 };
        let turns = &self.field.region(r).filling.turns;
        let all: f64 = turns.iter().zip(currents).map(|(t, i)| t * i).sum();
        all / self.field.areas[r as usize]
    }

    /// `[energy of the field, that less the currents']` of the computed part,
    /// and what is left of the equations. With `matrix`, the slopes too.
    fn assemble(
        &mut self,
        a: &[f64],
        currents: &[f64; PHASES],
        matrix: bool,
    ) -> ([f64; 2], Vec<f64>) {
        let f = self.field;
        let mut left = vec![0.0; f.unknowns];
        let mut energy = [0.0; 2];
        if matrix {
            self.matrix.vals.iter_mut().for_each(|v| *v = 0.0);
        }
        for (e, to) in f.elements.iter().zip(&f.element_places) {
            let own: [f64; 6] = std::array::from_fn(|i| match e.unknowns[i] {
                u32::MAX => 0.0,
                u => e.signs[i] * a[u as usize],
            });
            let law = e.region.map_or(&EMPTY, |r| &f.region(r).filling.law);
            let j = self.density(e, currents);
            let mut out = [0.0; 6];
            let mut k = [0.0; 36];
            for (q, p) in e.places.iter().enumerate() {
                let mut g = [0.0; 2];
                let mut value = 0.0;
                for i in 0..6 {
                    g[0] += own[i] * p.slopes[i][0];
                    g[1] += own[i] * p.slopes[i][1];
                    value += own[i] * p.values[i];
                }
                let at = answer(law, e.remanence.map(|r| r[q]), g);
                energy[0] += p.weight * at.energy;
                energy[1] -= p.weight * j * value;
                let along: [f64; 6] = std::array::from_fn(|i| dot(p.slopes[i], g));
                for i in 0..6 {
                    out[i] += p.weight * (j * p.values[i] - dot(at.force, p.slopes[i]));
                    if matrix {
                        for m in 0..6 {
                            k[6 * i + m] += p.weight
                                * (at.plain * dot(p.slopes[i], p.slopes[m])
                                    + at.more * along[i] * along[m]);
                        }
                    }
                }
            }
            for i in (0..6).filter(|i| e.unknowns[*i] != u32::MAX) {
                left[e.unknowns[i] as usize] += e.signs[i] * out[i];
            }
            if matrix {
                for (n, to) in to.iter().enumerate().filter(|(_, t)| **t != u32::MAX) {
                    self.matrix.vals[*to as usize] += e.signs[n / 6] * e.signs[n % 6] * k[n];
                }
            }
        }
        // The ring.
        let n = f.ring.nodes();
        let on = f
            .on_ring
            .each_ref()
            .map(|r| -> Vec<f64> { r.iter().map(|u| a[*u as usize]).collect() });
        for i in 0..n {
            let row = i * n..(i + 1) * n;
            let (own, across) = (&f.ring_own[row.clone()], &self.across[row]);
            let mut sums = [0.0; 2];
            for j in 0..n {
                sums[0] += own[j] * on[0][j] + across[j] * on[1][j];
                sums[1] += own[j] * on[1][j];
                left[f.on_ring[1][j] as usize] -= across[j] * on[0][i];
                energy[0] += 0.5 * across[j] * on[0][i] * on[1][j];
            }
            left[f.on_ring[0][i] as usize] -= sums[0];
            left[f.on_ring[1][i] as usize] -= sums[1];
            energy[0] += 0.5 * (on[0][i] * sums[0] + on[1][i] * sums[1]);
        }
        if matrix {
            let [ii, oo, io, oi] = &f.ring_places;
            for k in 0..n * n {
                self.matrix.vals[ii[k] as usize] += f.ring_own[k];
                self.matrix.vals[oo[k] as usize] += f.ring_own[k];
                self.matrix.vals[io[k] as usize] += self.across[k];
                // Turned over: from the outer circle to the inner one.
                self.matrix.vals[oi[(k % n) * n + k / n] as usize] += self.across[k];
            }
        }
        energy[1] += energy[0];
        (energy, left)
    }

    /// The field with the rotor at `angle` and these currents; `from`: a field
    /// close to it.
    pub fn solve(
        &mut self,
        angle: f64,
        currents: [f64; PHASES],
        from: Option<&State>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<State, MachineError> {
        let f = self.field;
        self.turn_to(angle);
        let mut a = from.map_or_else(|| vec![0.0; f.unknowns], |s| s.potential.clone());
        let largest = |v: &[f64]| kangal_field::largest(v.iter().map(|x| x.abs()));
        let whole = f.plan.sectors as f64;
        let sources = {
            let (_, r) = self.assemble(&vec![0.0; f.unknowns], &currents, false);
            largest(&r)
        };
        let mut change = f64::INFINITY;
        for _ in 0..STEPS {
            if stopped() {
                return Err(MachineError::Stopped);
            }
            let (energy, left) = self.assemble(&a, &currents, true);
            if largest(&left) <= 1e-12 * sources {
                change = 0.0;
            }
            if change <= SETTLED {
                // The step after which nothing more changed was taken already.
                return Ok(State {
                    angle,
                    currents,
                    potential: a,
                    energy: whole * energy[0],
                    lowest: whole * energy[1],
                });
            }
            let factor = f.analysis.factor(&self.matrix, stopped)?;
            let step = factor.solve(&left)?;
            let slope: f64 = step.iter().zip(&left).map(|(s, l)| s * l).sum();
            let mut part = 1.0;
            let tiny = 1e-11 * energy[0].abs().max(energy[1].abs());
            let next = loop {
                let next: Vec<f64> = a.iter().zip(&step).map(|(a, s)| a + part * s).collect();
                let (now, _) = self.assemble(&next, &currents, false);
                if now[1] <= energy[1] - 1e-4 * part * slope + tiny {
                    break next;
                }
                part *= 0.5;
                if part < 1e-6 {
                    return Err(MachineError::NotSettled(largest(&left) / sources));
                }
            };
            change = part * largest(&step) / largest(&next);
            a = next;
            if !change.is_finite() {
                return Err(MachineError::Solve("the numbers broke down".into()));
            }
        }
        Err(MachineError::NotSettled(change))
    }
}
