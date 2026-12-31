// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rounds of what burns: the gases, then heat (`heat.rs`), then density.

use super::blend::{Blend, Parts};
use super::glow::Glow;
use super::speed::{Burns, Chemistry, Here, Speeds};
use super::walls::behind;
use super::{Behind, Burning};
use crate::linear::Goal;
use crate::parallel;
use crate::scheme::{Carried, Cells, Edge, Means, Pace, Transport};
use crate::solve::{Edges, Medium, Passing, State};
use crate::turbulence::{temperature_law, Model};
use crate::{Case, FlowError, Gas as Air, Start};
use glam::DVec3;
use kangal_burn::Mixture;

/// Momentum over heat and over gases in spreading, for the gas itself and for eddies:
/// usual values of jets and flames.
const PRANDTL: f64 = 0.7;
const TURBULENT_PRANDTL: f64 = 0.7;
/// The flow and what it burns change each other.
pub(super) const TOGETHER: Pace = Pace {
    relax: 0.7,
    follow: 1.0,
    stands: false,
};
/// The part of a new density that is taken in a round.
const DENSITY_RELAX: f64 = 0.3;
/// So many rounds the gases burn as soon as they mix, whatever they are asked to do
/// later: the flame is lit.
const LIT: usize = 200;
/// Rounds a flame has after that to go out, or to stay.
const FREE: usize = 50;

/// What carries the gases.
pub(crate) struct Moves<'a> {
    pub state: &'a State,
    pub edges: &'a Edges,
    /// The flow as each cell sees it.
    pub passing: Passing,
    pub cells: &'a Cells<'a>,
    pub turbulence: Option<&'a Model>,
}

pub(crate) struct BurningField {
    pub(super) burning: Burning,
    pub(super) blend: Blend,
    pub(super) chemistry: Chemistry,
    pub(super) behind: Vec<Behind>,
    pub(super) stream: Carried,
    pub(super) unburnt: Carried,
    pub(super) monoxide: Carried,
    /// J/kg, with the heat of formation.
    pub(super) enthalpy: Carried,
    pub(super) glow: Option<Glow>,
    /// K, in the cells and on the boundary.
    pub(super) t: Vec<f64>,
    pub(super) t_at: Vec<f64>,
    /// Those of the case.
    pub(super) shown: Vec<f64>,
    pub(super) shown_at: Vec<f64>,
    /// W/m² into the gas at each piece, by touch and by light together, and by how
    /// much more for each K the wall is warmer.
    pub(super) entering: Vec<f64>,
    pub(super) films: Vec<f64>,
    /// W/m³ that burning gives.
    pub(super) released: Vec<f64>,
    /// Of what enters at each piece.
    pub(super) brings: Vec<(Parts, f64)>,
    entering_density: Vec<f64>,
    /// Of the air that stands around, kg/m³: against it hot gas rises.
    around: f64,
    rounds: usize,
}

/// J/kg.
pub(super) fn enthalpy(m: &Mixture, t: f64) -> f64 {
    m.enthalpy(t) / m.mass()
}

impl BurningField {
    pub fn new(
        cells: &Cells,
        edges: &Edges,
        case: &Case,
        burning: &Burning,
        start: &Start,
        medium: &mut Medium,
    ) -> Result<BurningField, FlowError> {
        if !edges.any_free() {
            return Err(FlowError::BadInput(
                "the way out: hot gas needs an opening of known pressure",
            ));
        }
        let blend = Blend::new(burning);
        let places: Vec<_> = (cells.bounds.iter())
            .map(|b| (b.place, cells.centre[b.cell as usize] + b.offset))
            .collect();
        let behind = behind(&places, edges, case, burning.zero);
        let n = cells.count();
        let none = vec![Edge::Enters(0.0); behind.len()];
        let brings: Vec<(Parts, f64)> = (edges.entering.iter())
            .map(|e| {
                let stream = e.substance.clamp(0.0, 1.0);
                let parts = Parts {
                    stream,
                    unburnt: blend.supplied(stream),
                    monoxide: 0.0,
                };
                (parts, e.temperature + burning.zero)
            })
            .collect();
        // Before anything burns the room is full of what enters with the least fuel.
        let first = (0..behind.len())
            .filter(|i| edges.meets[*i].is_opening())
            .min_by(|a, b| brings[*a].0.stream.total_cmp(&brings[*b].0.stream))
            .ok_or(FlowError::BadInput("the ways in and out"))?;
        let fresh = brings[first].1;
        let known = |list: &[f64], usual: f64| match list.len() == n {
            true => list.to_vec(),
            false => vec![usual; n],
        };
        let t: Vec<f64> = known(&start.temperature, fresh - burning.zero)
            .iter()
            .map(|t| t + burning.zero)
            .collect();
        let [stream, unburnt, monoxide] = [0, 1, 2].map(|k| {
            let list: Vec<f64> = start.burnt.iter().map(|b| b[k]).collect();
            known(&list, 0.0)
        });
        let parts = |i: usize| Parts {
            stream: stream[i],
            unburnt: unburnt[i],
            monoxide: monoxide[i],
        };
        let holds = (0..n).map(|i| enthalpy(&blend.mixture(&parts(i)), t[i]));
        let holds: Vec<f64> = holds.collect();
        let heat_edges: Vec<Edge> = (behind.iter())
            .map(|b| match b {
                Behind::Holds(_) => Edge::Value(0.0),
                Behind::Loses { .. } => Edge::Film(0.0, 0.0),
                Behind::Gives(_) | Behind::Open(_) => Edge::Enters(0.0),
            })
            .collect();
        let entering_density = (brings.iter())
            .map(|(p, t)| blend.mixture(p).density(*t, burning.pressure))
            .collect();
        let around = Mixture::air().density(fresh, burning.pressure);
        let count = behind.len();
        let mut out = BurningField {
            chemistry: Chemistry::new(burning, &blend),
            glow: burning.shine.map(|s| Glow::new(cells, &behind, s, fresh)),
            t_at: cells.bounds.iter().map(|b| t[b.cell as usize]).collect(),
            stream: Carried::new(cells, &none, stream),
            unburnt: Carried::new(cells, &none, unburnt),
            monoxide: Carried::new(cells, &none, monoxide),
            enthalpy: Carried::new(cells, &heat_edges, holds),
            shown: Vec::new(),
            shown_at: Vec::new(),
            entering: vec![0.0; count],
            films: vec![1.0; count],
            released: vec![0.0; n],
            // One that begins from another flame is lit already.
            rounds: if start.burnt.len() == n { LIT } else { 0 },
            burning: *burning,
            blend,
            behind,
            t,
            brings,
            entering_density,
            around,
        };
        let new = out.densities(cells);
        medium.density = new;
        out.settle(cells, None, medium);
        Ok(out)
    }

    pub(super) fn parts(&self, i: usize) -> Parts {
        Parts {
            stream: self.stream.value[i],
            unburnt: self.unburnt.value[i],
            monoxide: self.monoxide.value[i],
        }
    }

    pub(super) fn mixture(&self, i: usize) -> Mixture {
        self.blend.mixture(&self.parts(i))
    }

    fn densities(&self, cells: &Cells) -> Vec<f64> {
        parallel::collect(cells.count(), 300, |i| {
            self.mixture(i).density(self.t[i], self.burning.pressure)
        })
    }

    /// Whether the flame has been left to itself for a while.
    pub fn is_free(&self) -> bool {
        self.burning.steps.is_none() || self.rounds > LIT + FREE
    }

    /// One round; gives how far off the last one was, over what enters.
    pub fn round(&mut self, flow: &Moves, medium: &mut Medium) -> f64 {
        self.rounds += 1;
        let off = self.gases(flow, medium);
        let off = off.max(self.heat(flow, medium));
        self.temperatures(flow.cells);
        for (old, new) in medium.density.iter_mut().zip(self.densities(flow.cells)) {
            *old += DENSITY_RELAX * (new - *old);
        }
        self.settle(flow.cells, Some(flow), medium);
        off
    }

    /// kg/(m s) at the faces and on the boundary, for heat and gases alike.
    pub(super) fn spreads(&self, flow: &Moves, medium: &Medium) -> (Vec<f64>, Vec<f64>) {
        let mut inner: Vec<f64> = medium.viscosity_face.iter().map(|v| v / PRANDTL).collect();
        let mut outer: Vec<f64> = medium.viscosity_at.iter().map(|v| v / PRANDTL).collect();
        let Some(t) = flow.turbulence else {
            return (inner, outer);
        };
        for (i, a, b, s) in flow.cells.inner() {
            inner[i] += s.mean(t.viscosity[a], t.viscosity[b]) / TURBULENT_PRANDTL;
        }
        for (i, _, s) in flow.cells.outer() {
            if flow.edges.meets[i].is_wall() {
                let y = medium.density_at[i] * t.friction[i] * s.apart / medium.viscosity_at[i];
                if y > 1e-6 {
                    outer[i] *= (PRANDTL * y / temperature_law(y, PRANDTL)).max(1.0);
                }
            }
        }
        (inner, outer)
    }

    fn speeds(&self, flow: &Moves, medium: &Medium) -> Vec<Speeds> {
        let omega = flow.turbulence.map(|t| t.rate());
        parallel::collect(flow.cells.count(), 400, |i| {
            let parts = self.parts(i);
            let here = Here {
                parts: &parts,
                mixture: &self.blend.mixture(&parts),
                oxygen: self.blend.oxygen_left(&parts),
                t: self.t[i],
                density: medium.density[i],
                omega: omega.map(|o| o[i]),
            };
            self.chemistry.speeds(&here, self.rounds <= LIT)
        })
    }

    fn gases(&mut self, flow: &Moves, medium: &Medium) -> f64 {
        let cells = flow.cells;
        let (n, volume) = (cells.count(), cells.volume);
        let (spread, spread_out) = self.spreads(flow, medium);
        let speeds = self.speeds(flow, medium);
        let edges = vec![Edge::Enters(0.0); spread_out.len()];
        let passes: f64 = flow.passing.out.iter().map(|f| 0.5 * f.abs()).sum();
        let carry = |field: &mut Carried, of: fn(&Parts) -> f64, made: &[f64], taken: &[f64]| {
            let brings: Vec<f64> = self.brings.iter().map(|b| of(&b.0)).collect();
            let transport = Transport {
                flux: &flow.state.flux,
                seen: &flow.passing.seen,
                flux_out: &flow.passing.out,
                spread: &spread,
                spread_out: &spread_out,
                edges: &edges,
                lit: &[],
                brings: &brings,
                made,
                taken,
                fixed: None,
                pace: TOGETHER,
                first_order: false,
            };
            let goal = Goal {
                part: 1e-2,
                rounds: 15,
            };
            let off = field.round(cells, &transport, Means::Grid(goal));
            // Linear solves leave a little below nothing.
            field.value.iter_mut().for_each(|v| *v = v.clamp(0.0, 1.0));
            off / passes.max(f64::MIN_POSITIVE)
        };
        let nothing = vec![0.0; n];
        let mut off = carry(&mut self.stream, |p| p.stream, &nothing, &nothing);

        let sinks = |of: fn(&Speeds) -> Burns| -> (Vec<f64>, Vec<f64>) {
            let of = |(s, v): (&Speeds, &f64)| {
                let b = of(s);
                (b.by * b.floor * v, b.by * v)
            };
            speeds.iter().zip(volume).map(of).unzip()
        };
        let (made, taken) = sinks(|s| s.fuel);
        off = kangal_field::larger(off, carry(&mut self.unburnt, |p| p.unburnt, &made, &taken));
        let burnt: Vec<f64> = (speeds.iter().zip(&self.unburnt.value))
            .map(|(s, left)| s.fuel.of(*left))
            .collect();
        if self.chemistry.two {
            let (mut made, taken) = sinks(|s| s.monoxide);
            for i in 0..n {
                made[i] += (burnt[i] * self.chemistry.makes + speeds[i].back) * volume[i];
            }
            off = kangal_field::larger(
                off,
                carry(&mut self.monoxide, |p| p.monoxide, &made, &taken),
            );
        }
        let [whole, monoxide] = self.chemistry.heat;
        self.released = (0..n)
            .map(|i| {
                let second = speeds[i].monoxide.of(self.monoxide.value[i]) - speeds[i].back;
                burnt[i] * (whole - self.chemistry.makes * monoxide) + second * monoxide
            })
            .collect();
        off
    }

    /// Viscosity follows the temperature as that of air does, and the density on the
    /// boundary what passes there.
    fn settle(&mut self, cells: &Cells, flow: Option<&Moves>, medium: &mut Medium) {
        for (v, t) in medium.viscosity.iter_mut().zip(&self.t) {
            *v = Air::AIR.viscosity_at(*t);
        }
        medium.spread(cells);
        for (i, c, _) in cells.outer() {
            medium.viscosity_at[i] = medium.viscosity[c];
            let enters = match (flow, self.behind[i]) {
                (_, Behind::Gives(_) | Behind::Holds(_) | Behind::Loses { .. }) => false,
                (None, Behind::Open(_)) => true,
                (Some(f), Behind::Open(_)) => {
                    f.state.flux_out[i] < 0.0 || !f.edges.meets[i].is_free()
                }
            };
            medium.density_at[i] = if enters {
                self.entering_density[i]
            } else {
                medium.density[c]
            };
        }
        let zero = self.burning.zero;
        self.shown = self.t.iter().map(|t| t - zero).collect();
        self.shown_at = self.t_at.iter().map(|t| t - zero).collect();
    }

    /// What lifts the hot gas, N/m³, added to `force`.
    pub fn rises(&self, medium: &Medium, force: &mut [DVec3]) {
        for (f, density) in force.iter_mut().zip(&medium.density) {
            *f += self.burning.gravity * (density - self.around);
        }
    }

    /// Heat, J/kg, of what enters at a piece.
    pub(super) fn brought(&self, bound: usize) -> f64 {
        let (parts, t) = &self.brings[bound];
        enthalpy(&self.blend.mixture(parts), *t)
    }

    /// Heat, J/kg, of what passes an opening beside cell `c`.
    pub fn holds(&self, bound: usize, c: usize, enters: bool) -> f64 {
        if enters {
            self.brought(bound)
        } else {
            self.enthalpy.value[c]
        }
    }
}
