// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solves for the weights of the balances under which the result that is looked at does
//! not change with any unknown: the transposed equations of the settled flow. No round of
//! the flow has to be kept for it.
//!
//! Each step is a round of the flow gone through backwards: first the pressure, then the
//! velocity, with the simple equations of first order that hold a round back. Conjugate
//! residuals make them fast and carry them to the full equations of second order.
//!
//! In a turbulent flow a step goes on with `k` and `omega`, each by its own transposed
//! equation of first order, for what the step of the flow leaves of them. Friction there
//! grows faster than the shear, since the eddies grow with it: the step counts them twice,
//! which is their share in a layer whose viscosity follows its own shear.

use super::back::{Each, Seeds};
use super::eddies::Eddies;
use super::settled::Settled;
use crate::linear::{gcr, sweep, Goal, Matrix, Multigrid, Pattern};
use crate::solve::{Meets, Mirrors};
use crate::{FlowError, Round, Watch};
use glam::DVec3;

/// The settled equations hold when this part of the start is left.
const ENOUGH: f64 = 1e-6;
const ROUNDS: usize = 600;
/// Steps kept against each other: numbers for as many as fit into this, but not fewer
/// than the least.
const ROOM: usize = 60_000_000;
const KEPT: [usize; 2] = [12, 40];
/// See `Forces::relax`, `CELLS_A_ROUND`.
const RELAX: f64 = 0.8;
const FRICTION_RELAX: f64 = 0.2;
const CELLS_A_ROUND: f64 = 6.0;
const LEAST_PULL: f64 = 0.01;
const SWEEPS: usize = 6;

/// One round backwards.
struct Simple<'a> {
    of: &'a Settled<'a>,
    /// Of the velocity, transposed.
    momentum: Matrix,
    mirrors: Mirrors,
    pressure: Multigrid,
    /// How easily a cell moves with its neighbours, over its volume.
    together: Vec<f64>,
    /// Of `k` and `omega`, transposed; empty in a laminar flow.
    stirs: Vec<Matrix>,
}

/// The matrices of `k` and `omega`, transposed.
fn stirred(of: &Settled, e: &Eddies, pattern: &std::sync::Arc<Pattern>) -> Vec<Matrix> {
    let cells = of.cells;
    let one = |which: usize| {
        let mut m = Matrix::zero(pattern);
        let held = &e.held[which];
        for (i, a, b, s) in cells.inner() {
            let wide = s.size / s.apart;
            let spreads = s.mean(e.spread(which, a), e.spread(which, b)) * wide;
            let [seen_a, seen_b] = of.seen(i);
            let [ab, ba] = pattern.pairs[i];
            // Rows and columns changed, as for the velocity; a given value feels nothing.
            if !held[a] {
                let feels = spreads + (-seen_a).max(0.0);
                m.values[ba as usize] -= feels;
                m.add_diag(a, feels);
            }
            if !held[b] {
                let feels = spreads + seen_b.max(0.0);
                m.values[ab as usize] -= feels;
                m.add_diag(b, feels);
            }
        }
        for (i, c, _) in cells.outer() {
            if !held[c] {
                m.add_diag(c, of.passes_in(i));
            }
        }
        for (c, held) in held.iter().enumerate() {
            let own = match held {
                true => 1.0,
                false => e.dies(which, c) * cells.volume[c],
            };
            m.add_diag(c, own);
        }
        m
    };
    vec![one(0), one(1)]
}

impl<'a> Simple<'a> {
    fn new(of: &'a Settled<'a>) -> Simple<'a> {
        let cells = of.cells;
        // What the eddies add counts twice: see above.
        let doubled = |whole: f64| 2.0 * whole - of.fluid.viscosity;
        let n = cells.count();
        let pattern = Pattern::new(n, cells.faces.iter().map(|f| (f.from, f.to)));
        let mut momentum = Matrix::zero(&pattern);
        let mut mirrors = Mirrors::default();
        let mut carried = vec![0.0; n];
        let mut rubbed = vec![0.0; n];
        // What is left of a row when the neighbours move along.
        let mut alone = vec![0.0; n];
        for (i, a, b, s) in cells.inner() {
            let rub = doubled(of.viscosity[i]) * s.size / s.apart;
            let seen = of.seen(i);
            let enters = [(-seen[0]).max(0.0), seen[1].max(0.0)];
            // Rows and columns changed: what a feels of b stands in the row of b.
            let [ab, ba] = pattern.pairs[i];
            momentum.values[ba as usize] -= rub + enters[0];
            momentum.values[ab as usize] -= rub + enters[1];
            momentum.add_diag(a, rub + enters[0]);
            momentum.add_diag(b, rub + enters[1]);
            carried[a] += enters[0].max(0.5 * seen[0].abs());
            carried[b] += enters[1].max(0.5 * seen[1].abs());
            rubbed[a] += rub;
            rubbed[b] += rub;
        }
        for (i, c, s) in cells.outer() {
            let whole = match of.eddies.as_ref().and_then(|e| e.rubs[i].as_ref()) {
                // By how much more the friction of a wall grows than the speed past it.
                Some(r) => r.law.viscosity[0] + r.speed * r.law.viscosity[1],
                None => doubled(of.viscosity_at[i]),
            };
            let rub = whole * s.size / s.apart;
            let own = match of.edges.meets[i] {
                Meets::Wall(_) | Meets::Velocity(_) => rub,
                Meets::Slip => {
                    mirrors.add(c, s.unit, 2.0 * rub);
                    0.0
                }
                Meets::Pressure(_) | Meets::Open(_) => 0.0,
            };
            let enters = of.enters(i);
            rubbed[c] += own.min(rub);
            carried[c] += enters;
            alone[c] += own + enters;
        }
        let speeds = of.state.u.iter().map(|u| u.length());
        let fastest = speeds.fold(0.0, kangal_field::larger);
        let mut together = vec![0.0; n];
        for i in 0..n {
            let volume = cells.volume[i];
            let mut held = (1.0 / RELAX - 1.0) * (carried[i] + FRICTION_RELAX * rubbed[i])
                + of.fluid.density * volume * fastest / (CELLS_A_ROUND * volume.cbrt());
            if let Some(p) = of.pulls.get(i) {
                let own = p.x_axis.x.abs().max(p.y_axis.y.abs()).max(p.z_axis.z.abs());
                held += own * volume;
            }
            alone[i] += held;
            momentum.add_diag(i, alone[i]);
            together[i] = 1.0 / alone[i].max(LEAST_PULL * momentum.diag(i));
        }
        let mut pressure = Matrix::zero(&pattern);
        for (i, a, b, s) in cells.inner() {
            let eases = [a, b].map(|c| together[c] * cells.volume[c]);
            let eases = of.fluid.density * s.mean(eases[0], eases[1]) * s.size / s.apart;
            pressure.add_pair(i, a as u32, b as u32, eases, eases);
        }
        for (i, c, s) in cells.outer() {
            if of.edges.meets[i].is_free() {
                let eases = together[c] * cells.volume[c];
                pressure.add_diag(c, of.fluid.density * eases * s.size / s.apart);
            }
        }
        Simple {
            of,
            momentum,
            mirrors,
            pressure: Multigrid::new(pressure),
            together,
            stirs: (of.eddies.as_ref()).map_or(Vec::new(), |e| stirred(of, e, &pattern)),
        }
    }

    /// About the weights of `k` and `omega` that make up for what is left.
    fn step_stirs(&self, left: [Vec<f64>; 2]) -> [Vec<f64>; 2] {
        let mut out = left;
        let Some(e) = &self.of.eddies else { return out };
        for ((out, m), values) in out.iter_mut().zip(&self.stirs).zip(&e.values) {
            // What is left is told for changes as parts of the value.
            let load: Vec<f64> = out.iter().zip(values).map(|(l, v)| l / v).collect();
            out.fill(0.0);
            for _ in 0..SWEEPS {
                sweep(m, &load, out);
            }
        }
        out
    }

    /// A step for all that is unknown.
    fn whole_step(&self, left: &Each) -> Each {
        let mut out = self.step(left);
        if self.stirs.is_empty() {
            return out;
        }
        out.stirs = [0, 1].map(|w| vec![0.0; left.stirs[w].len()]);
        let made = self.of.back(&out, None).0;
        let rest = [0, 1].map(|w| {
            let both = left.stirs[w].iter().zip(&made.stirs[w]);
            both.map(|(l, m)| l - m).collect()
        });
        out.stirs = self.step_stirs(rest);
        out
    }

    /// About the weights that make up for what is left.
    fn step(&self, left: &Each) -> Each {
        let (of, cells) = (self.of, self.of.cells);
        let density = of.fluid.density;
        let (mut u, mut p, q) = (left.u.clone(), left.p.clone(), &left.q);
        for (i, c, s) in cells.outer() {
            if of.edges.meets[i].is_free() {
                u[c] += cells.bounds[i].area * (density * q[i]);
                p[c] += density * of.ease[c] * s.size / s.apart * q[i];
            }
        }
        // The velocity a change of the pressure brings, backwards.
        let pushed: Vec<DVec3> = (u.iter().zip(&self.together))
            .map(|(u, t)| *u * *t)
            .collect();
        for (i, a, b, s) in cells.inner() {
            let c = cells.faces[i].area.dot(pushed[a] - pushed[b]);
            p[a] -= c * (1.0 - s.second);
            p[b] -= c * s.second;
        }
        for (i, b) in cells.bounds.iter().enumerate() {
            if !of.edges.meets[i].is_free() {
                p[b.cell as usize] -= b.area.dot(pushed[b.cell as usize]);
            }
        }
        if !of.edges.any_free() {
            level(&mut p);
        }
        let mut out = Each::none(cells.count(), cells.bounds.len());
        let goal = Goal {
            part: 0.05,
            rounds: 12,
        };
        gcr(&self.pressure, &p, &mut out.p, goal);
        for (i, a, b, s) in cells.inner() {
            let c = cells.faces[i].area * (density * (out.p[a] - out.p[b]));
            u[a] -= c * (1.0 - s.second);
            u[b] -= c * s.second;
        }
        for (i, b) in cells.bounds.iter().enumerate() {
            if of.edges.meets[i].is_free() {
                let c = b.cell as usize;
                u[c] -= b.area * (density * out.p[c]);
                out.q[i] = q[i] - out.p[c];
            }
        }
        if self.mirrors.is_empty() {
            (0..SWEEPS).for_each(|_| sweep(&self.momentum, &u, &mut out.u));
        } else {
            let until = (0.0, SWEEPS, false);
            self.mirrors.solve(&self.momentum, &u, &mut out.u, until);
        }
        out
    }
}

/// What the squares of what is left are multiplied with, so that velocity, pressure and
/// flow count alike: the squares of their usual size.
fn scales(of: &Settled) -> [f64; 3] {
    let n = of.cells.count() as f64;
    let speed = (of.state.u.iter().map(|u| u.length_squared()).sum::<f64>() / n).sqrt();
    let size = (of.cells.volume.iter().sum::<f64>() / n).cbrt();
    let pressure = of.fluid.density * speed * speed + of.fluid.viscosity * speed / size;
    let flow = of.fluid.density * speed * size * size;
    [speed, pressure, flow].map(|v| v * v)
}

/// Takes the mean away: where every flow through the boundary is known, the level of the
/// pressure is free.
fn level(p: &mut [f64]) {
    let mean = p.iter().sum::<f64>() / p.len() as f64;
    p.iter_mut().for_each(|v| *v -= mean);
}

/// The weights, and what is left over the start.
pub(super) fn weights(
    of: &Settled,
    seeds: &Seeds,
    watch: &mut Watch,
) -> Result<(Each, f64), FlowError> {
    let (n, m) = (of.cells.count(), of.cells.bounds.len());
    let free = of.edges.any_free();
    let mut out = match of.eddies {
        Some(_) => Each::stirred(n, m),
        None => Each::none(n, m),
    };
    let mut left = of.back(&out, Some(seeds)).0;
    left.add(-2.0, &left.clone());
    if !free {
        level(&mut left.p);
    }
    let by = scales(of);
    let first = left.dot(&left, by).sqrt();
    if first == 0.0 {
        return Ok((out, 0.0));
    }
    let simple = Simple::new(of);
    let each = if of.eddies.is_some() { 12 } else { 8 };
    let most = (ROOM / (each * n)).clamp(KEPT[0], KEPT[1]);
    let mut kept: Vec<(Each, Each)> = Vec::new();
    let mut size = first;
    for round in 1..=ROUNDS {
        if (watch.stopped)() {
            return Err(FlowError::Stopped);
        }
        let mut step = simple.whole_step(&left);
        let mut made = of.back(&step, None).0;
        if !free {
            level(&mut made.p);
        }
        for (s, q) in &kept {
            let f = made.dot(q, by);
            step.add(-f, s);
            made.add(-f, q);
        }
        let long = made.dot(&made, by).sqrt();
        if !(long.is_finite() && long > 0.0) {
            break;
        }
        step.add(1.0 / long - 1.0, &step.clone());
        made.add(1.0 / long - 1.0, &made.clone());
        let f = left.dot(&made, by);
        out.add(f, &step);
        left.add(-f, &made);
        size = left.dot(&left, by).sqrt();
        (watch.round)(&Round {
            round,
            momentum: size / first,
            ..Round::default()
        });
        if size <= ENOUGH * first {
            break;
        }
        if kept.len() == most {
            kept.clear();
        }
        kept.push((step, made));
    }
    Ok((out, size / first))
}
