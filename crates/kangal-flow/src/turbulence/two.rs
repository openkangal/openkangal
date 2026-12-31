// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two equations: the energy of the fluctuations `k` and the rate `omega` at which it dies
//! away. What the kinds differ in are the factors of each cell (`usual.rs`, `tunable.rs`).

use super::layer::Layer;
use super::onset::{Calm, Turns};
use super::real::Real;
use super::{bends, strain, tunable, usual, Around, Equation, Equations, BETA_STAR};
use crate::scheme::{Carried, Cells, Edge};
use crate::Tuning;
use glam::DVec3;

/// The viscosity of eddies over how they spread heat, both over the density.
const PRANDTL: f64 = 0.9;

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Usual,
    Tunable(Tuning),
}

/// What a layer that may be calm changes in the factors of a cell; nothing by default.
#[derive(Clone, Copy, Default)]
pub(super) struct Held {
    /// The cell counts as near a wall at least so far.
    pub near: f64,
    /// Energy is made by shear and turning instead of by shear alone.
    pub by_turning: bool,
}

impl Kind {
    /// The added viscosity, Pa s; that in `h` is not asked for.
    pub(super) fn added<N: Real>(&self, h: &Here<N>) -> N {
        match self {
            Kind::Usual => usual::added(h),
            Kind::Tunable(_) => tunable::added(h),
        }
    }

    /// The energy made, W/m³, and the factors of a cell. `wall`: what is made beside a wall;
    /// `bend`: how much of the energy swirl and bent walls leave.
    pub(super) fn terms<N: Real>(
        &self,
        h: &Here<N>,
        wall: Option<N>,
        bend: f64,
        held: Held,
    ) -> (N, Terms<N>) {
        let limit = h.k * (10.0 * BETA_STAR * h.density) * h.omega;
        let by = if held.by_turning { h.spins } else { h.sheared };
        let makes = (h.added * h.sheared * by).min(limit) * bend;
        let makes = wall.unwrap_or(makes);
        let terms = match self {
            Kind::Usual => usual::terms(h, makes, bend, held.near),
            Kind::Tunable(own) => tunable::terms(h, own, makes),
        };
        (makes, terms)
    }

    /// The part of `omega` that dies away with itself at a wall.
    pub(super) fn film(&self) -> f64 {
        match self {
            Kind::Usual => usual::FILM,
            Kind::Tunable(_) => tunable::FILM,
        }
    }
}

pub(super) struct TwoEquations {
    k: Carried,
    omega: Carried,
    kind: Kind,
    /// Where layers turn turbulent, when that is asked.
    turns: Option<Turns>,
}

/// What the factors of a cell hang on.
pub(super) struct Here<N = f64> {
    pub k: N,
    pub omega: N,
    pub density: f64,
    /// Of the fluid itself, m²/s.
    pub nu: f64,
    /// Added viscosity, Pa s.
    pub added: N,
    /// Rate of shear and of turning, 1/s.
    pub sheared: N,
    pub spins: N,
    /// To the nearest wall, m.
    pub away: N,
    /// The slope of k along that of omega.
    pub slopes: N,
}

/// The factors of a cell.
pub(super) struct Terms<N = f64> {
    /// Of the added viscosity that spreads k and omega.
    pub sigmas: [N; 2],
    /// Of what is made of omega.
    pub alpha: N,
    /// Omega made, kg/(m³ s²).
    pub makes_omega: N,
    /// Of what dies away of omega.
    pub beta: N,
    /// Made where k and omega change together, kg/(m³ s²); may be negative.
    pub cross: N,
}

/// Of k and of omega, by cell.
struct Balance {
    made: [Vec<f64>; 2],
    taken: [Vec<f64>; 2],
    sigmas: [Vec<f64>; 2],
}

impl TwoEquations {
    pub fn new(cells: &Cells, [k, omega]: [Vec<f64>; 2], kind: Kind) -> TwoEquations {
        let none = vec![Edge::Enters(0.0); cells.bounds.len()];
        TwoEquations {
            k: Carried::new(cells, &none, k),
            omega: Carried::new(cells, &none, omega),
            kind,
            turns: None,
        }
    }

    pub fn turning(self, turns: Option<Turns>) -> TwoEquations {
        TwoEquations { turns, ..self }
    }

    fn here(&self, i: usize, a: &Around, w: &Layer, (added, slopes): (f64, f64)) -> Here {
        Here {
            k: self.k.value[i],
            omega: self.omega.value[i],
            density: a.density[i],
            nu: a.nu(i),
            added,
            sheared: strain(&a.turn[i]),
            spins: bends::turning(&a.turn[i]),
            away: w.away[i],
            slopes,
        }
    }

    fn balance(&self, a: &Around, w: &Layer, viscosity: &[f64], calm: Option<&Calm>) -> Balance {
        let cells = a.cells;
        let n = cells.count();
        let k_slope: Vec<DVec3> = self.k.gradient(cells);
        let o_slope: Vec<DVec3> = self.omega.gradient(cells);
        let none = || [vec![0.0; n], vec![0.0; n]];
        let mut out = Balance {
            made: none(),
            taken: none(),
            sigmas: none(),
        };
        let bent = (w.bends).then(|| bends::usual(a, w, &self.omega.value));
        for i in 0..n {
            let h = self.here(i, a, w, (viscosity[i], k_slope[i].dot(o_slope[i])));
            let bend = bent.as_ref().map_or(1.0, |b| b[i]);
            let wall = w.at[i].as_ref().map(|w| w.makes);
            let held = calm.map_or(Held::default(), |c| Held {
                near: c.near[i],
                by_turning: c.by_turning,
            });
            let (makes, t) = self.kind.terms(&h, wall, bend, held);
            let volume = cells.volume[i];
            // Omega is made as if all were turbulent.
            let (makes, dies) = match calm {
                Some(c) => (makes * c.makes[i] + c.adds[i], c.dies(i)),
                None => (makes, 1.0),
            };
            out.sigmas[0][i] = t.sigmas[0];
            out.sigmas[1][i] = t.sigmas[1];
            out.made[0][i] = makes * volume;
            out.taken[0][i] = BETA_STAR * h.density * h.omega * volume * dies;
            out.made[1][i] = t.makes_omega * volume;
            out.taken[1][i] = t.beta * h.density * h.omega * volume;
            let cross = t.cross * volume;
            out.made[1][i] += cross.max(0.0);
            out.taken[1][i] += (-cross).max(0.0) / h.omega;
            if let Some(lifts) = a.lifts.get(i) {
                // W/m³ of k, over k.
                let lifts = h.added / PRANDTL * lifts / h.k.max(1e-14) * volume;
                out.made[0][i] += lifts.max(0.0) * h.k;
                out.taken[0][i] += (-lifts).max(0.0);
                out.made[1][i] += h.omega * (t.alpha * lifts.max(0.0) + (-lifts).max(0.0));
            }
        }
        out
    }
}

/// At the faces what spreads a value: the viscosity of the fluid and a part of the added one.
fn spread(a: &Around, sigma: &[f64], viscosity: &[f64]) -> Vec<f64> {
    let of = |i: usize| a.viscosity[i] + sigma[i] * viscosity[i];
    (a.cells.inner())
        .map(|(_, a, b, s)| s.mean(of(a), of(b)))
        .collect()
}

impl Equations for TwoEquations {
    fn carried(&self) -> Vec<&Carried> {
        let mut out = vec![&self.k, &self.omega];
        if let Some(t) = &self.turns {
            out.push(&t.share);
            out.extend(&t.number);
        }
        out
    }

    fn carried_mut(&mut self) -> Vec<&mut Carried> {
        let mut out = vec![&mut self.k, &mut self.omega];
        if let Some(t) = &mut self.turns {
            out.push(&mut t.share);
            out.extend(&mut t.number);
        }
        out
    }

    fn values_of(&self, two: [Vec<f64>; 2]) -> Vec<Vec<f64>> {
        // The others as they are now: walls that move do not ask for them.
        let now = self.carried().into_iter().skip(2).map(|v| v.value.clone());
        two.into_iter().chain(now).collect()
    }

    fn round(&mut self, a: &Around, w: &Layer, viscosity: &mut [f64]) {
        let calm = (self.turns.as_mut())
            .map(|t| t.round(a, w, (&self.k.value, &self.omega.value), viscosity));
        let mut b = self.balance(a, w, viscosity, calm.as_ref());
        for (which, (made, taken)) in b.made.iter_mut().zip(&mut b.taken).enumerate() {
            w.hold(a, which, made, taken);
        }
        let mut fixed = w.omegas();
        let still = w.film(a, &mut fixed);
        let one = |field: &mut Carried, which: usize, fixed: Option<&[Option<f64>]>, least| {
            let mut spreads = spread(a, &b.sigmas[which], viscosity);
            if which == 1 {
                w.steepen(a, &mut spreads);
            }
            let equation = Equation {
                spread: &spreads,
                made: &b.made[which],
                taken: &b.taken[which],
                brings: &a.brings[which],
                fixed,
                at: None,
            };
            // The place moves with what the first order smears by more than the model errs.
            equation.solve_as(field, a, a.relax, calm.is_none());
            field
                .value
                .iter_mut()
                .for_each(|v: &mut f64| *v = v.max(least));
        };
        one(&mut self.k, 0, still.as_deref(), 1e-14);
        one(&mut self.omega, 1, Some(&fixed), 1e-10);
        for i in 0..viscosity.len() {
            let h = self.here(i, a, w, (viscosity[i], 0.0));
            viscosity[i] = self.kind.added(&h);
        }
    }

    fn two(&self) -> [Vec<f64>; 2] {
        [self.k.value.clone(), self.omega.value.clone()]
    }

    fn share(&self) -> Option<&[f64]> {
        self.turns.as_ref().map(|t| &t.share.value[..])
    }

    fn rate(&self) -> &[f64] {
        &self.omega.value
    }

    fn film(&self) -> f64 {
        self.kind.film()
    }

    fn kind(&self) -> Option<Kind> {
        Some(self.kind)
    }
}
