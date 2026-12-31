// SPDX-License-Identifier: AGPL-3.0-or-later
//! The result, read from the solver when it is done.

use super::edges::Meets;
use super::rounds::Solver;
use super::{GasFlow, GasOpening};
use crate::{Place, WallValue};
use std::collections::BTreeMap;

impl Solver<'_> {
    /// The rounds go with it.
    pub fn outcome(&mut self) -> GasFlow {
        let openings = self.openings();
        let enters: f64 = openings.iter().map(|o| o.mass_flow.max(0.0)).sum();
        let net: f64 = openings.iter().map(|o| o.mass_flow).sum();
        let (work, heat) = self.of_walls();
        let carried: f64 = openings.iter().map(|o| o.energy).sum();
        GasFlow {
            walls: self.walls(),
            mass_error: if enters > 0.0 { net / enters } else { 0.0 },
            choked: self.choked(),
            jets: self.jets.seen(&self.case.gas, &self.now),
            openings,
            work,
            heat,
            energy_error: carried + work + heat,
            velocity: self.now.iter().map(|q| q.velocity).collect(),
            pressure: self.now.iter().map(|q| q.pressure).collect(),
            temperature: self.now.iter().map(|q| q.temperature).collect(),
            density: self.now.iter().map(|q| q.density(&self.case.gas)).collect(),
            turbulence: self.stirred.as_ref().map(|s| s.model.fields()),
            rounds: std::mem::take(&mut self.rounds),
            converged: self.converged,
        }
    }

    /// Work and heat into the gas, W.
    fn of_walls(&self) -> (f64, f64) {
        let (mut work, mut heat) = (0.0, 0.0);
        for (i, _, s) in self.cells.outer() {
            if matches!(self.edges.meets[i], Meets::Wall { .. }) {
                let warms = self.touch[i].heat * s.size;
                heat += warms;
                work -= self.flux_out[i].energy + warms;
            }
        }
        (work, heat)
    }

    pub(super) fn walls(&self) -> Vec<WallValue> {
        let gas = &self.case.gas;
        let mut out = Vec::new();
        for (i, c, s) in self.cells.outer() {
            // The pressure acts on a wall that blows too.
            if !matches!(self.edges.meets[i], Meets::Wall { .. } | Meets::Blows(..)) {
                continue;
            }
            let (b, q, touch) = (&self.cells.bounds[i], &self.at[i], &self.touch[i]);
            let density = self.now[c].density(gas);
            let friction = (touch.shear.length() / density).sqrt();
            let own = gas.viscosity_at(self.now[c].temperature);
            let sticks = touch.film > 0.0;
            let of_wall = if sticks {
                touch.around + touch.heat / touch.film
            } else {
                q.temperature
            };
            out.push(WallValue {
                place: b.place,
                cell: c as u32,
                centre: self.cells.centre[c] + b.offset,
                area: b.area,
                pressure: q.pressure,
                shear: touch.shear,
                temperature: of_wall,
                fluid_temperature: if sticks { touch.around } else { q.temperature },
                film: touch.film,
                heat: touch.heat,
                shine: 0.0,
                y_plus: if sticks {
                    density * friction * s.apart / own
                } else {
                    0.0
                },
            });
        }
        out
    }

    pub(super) fn openings(&self) -> Vec<GasOpening> {
        let gas = &self.case.gas;
        let mut out: BTreeMap<Place, GasOpening> = BTreeMap::new();
        for (i, _, s) in self.cells.outer() {
            if matches!(self.edges.meets[i], Meets::Wall { .. }) {
                continue;
            }
            let place = self.cells.bounds[i].place;
            let (q, passes) = (&self.at[i], &self.flux_out[i]);
            let (rest, warm) = gas.at_rest(q);
            let o = out.entry(place).or_insert(GasOpening {
                place,
                area: 0.0,
                mass_flow: 0.0,
                pressure: 0.0,
                total_pressure: 0.0,
                temperature: 0.0,
                total_temperature: 0.0,
                mach: 0.0,
                energy: 0.0,
            });
            o.area += s.size;
            o.mass_flow -= passes.mass;
            o.energy -= passes.energy;
            o.pressure += q.pressure * s.size;
            o.temperature += q.temperature * s.size;
            o.mach += q.velocity.length() / q.sound(gas) * s.size;
            // Summed over what passes, divided below.
            o.total_pressure -= passes.mass * rest;
            o.total_temperature -= passes.mass * warm;
        }
        (out.into_values())
            .map(|mut o| {
                for v in [&mut o.pressure, &mut o.temperature, &mut o.mach] {
                    *v /= o.area;
                }
                if o.mass_flow == 0.0 {
                    (o.total_pressure, o.total_temperature) = (o.pressure, o.temperature);
                } else {
                    o.total_pressure /= o.mass_flow;
                    o.total_temperature /= o.mass_flow;
                }
                o
            })
            .chain(self.jets.openings(gas, &self.now))
            .collect()
    }
}
