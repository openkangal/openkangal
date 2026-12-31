// SPDX-License-Identifier: AGPL-3.0-or-later
//! The result, read from the solver when it is done.

use super::edges::Meets;
use super::friction::slip;
use super::passing::Passing;
use super::reach::hold;
use super::rounds::Solver;
use crate::turbulence::{bent_share, Goes, Model};
use crate::{
    Condition, Flow, Motion, OpeningValue, Place, Turbulence, TurbulentFields, WallValue, GASES,
};
use glam::DVec3;
use std::collections::BTreeMap;

/// Heat that would warm what passes by less than this, K, is no loss but rounding: where all is
/// equally warm no other heat is on its way to measure it by.
const ROUNDING: f64 = 1e-5;

impl Solver<'_> {
    /// As the flow is now.
    pub fn outcome(&mut self) -> Flow {
        self.state
            .follow_velocity(&self.cells, &self.edges, &self.medium);
        let mut slope = self
            .slopes
            .pressure(&self.cells, &self.state.p, &self.state.p_at);
        hold(&mut slope, &self.rises);
        self.state
            .follow_pressure(&self.cells, &self.edges, &slope, &self.medium);
        let openings = self.openings();
        let burnt = (self.burning.as_ref()).map(|b| b.outcome(&self.burns(), &self.medium.density));
        // Of a gas that swells the mass is what stays.
        let passes: Vec<f64> = match &burnt {
            Some(b) => b.openings.iter().map(|o| o.mass_flow).collect(),
            None if self.fluids.changes() || self.fluids.kinds.len() > 1 || self.feels_gases() => {
                openings.iter().map(|o| o.mass_flow).collect()
            }
            None => openings.iter().map(|o| o.volume_flow).collect(),
        };
        let enters: f64 = passes.iter().map(|p| p.max(0.0)).sum();
        let net: f64 = passes.iter().sum();
        Flow {
            walls: self.walls(),
            discs: self.rotors.seen(&self.state.u),
            mass_error: if enters > 0.0 { net / enters } else { 0.0 },
            heat_error: self.heat_left(&openings),
            openings,
            temperature: self
                .warmth()
                .map_or(Vec::new(), |h| h.temperature().to_vec()),
            substance: match (&self.substance, &self.burning) {
                (Some(s), _) => s.amount().to_vec(),
                (None, Some(b)) => b.stream().to_vec(),
                (None, None) => Vec::new(),
            },
            gases: self.gases.as_ref().map_or(Vec::new(), |g| g.amounts()),
            clipped: self.gases.as_ref().and_then(|g| g.clipped()),
            age: (self.age.as_ref()).map_or(Vec::new(), |a| a.amount().to_vec()),
            dew: (self.gases.as_ref()).map_or(Vec::new(), |g| g.settled(&self.cells)),
            burnt,
            burnt_start: (self.burning.as_ref()).map_or(Vec::new(), |b| b.as_start()),
            turbulence: self.stirred.as_ref().map(|t| self.stirs(&t.model)),
            unseen: (self.unseen.as_ref()).map_or(Vec::new(), |s| s.energy.clone()),
            velocity: self.state.u.clone(),
            pressure: self.state.p.clone(),
            rounds: self.rounds.clone(),
            converged: self.converged,
            choked: None,
            pressed: self.pressed,
            shone: self.heat.as_ref().and_then(|h| h.shone(&self.cells)),
        }
    }

    /// The turbulence with how much bends would matter where they are left out.
    fn stirs(&self, model: &Model) -> TurbulentFields {
        let mut out = model.fields();
        if self.case.corrections.bends || self.case.turbulence == Turbulence::Stresses {
            return out;
        }
        let (s, medium) = (&self.state, &self.medium);
        let frames = self.zones.frames();
        let passing = Passing::new(s, &self.edges, medium, &self.zones);
        let goes = Goes {
            cells: &self.cells,
            turn: &self.slopes.velocity(&self.cells, s),
            density: &medium.density,
            flux: &s.flux,
            seen: &passing.seen,
            frames,
        };
        let stirs = out.viscosity.iter().zip(&medium.viscosity);
        let stirs: Vec<f64> = stirs.map(|(added, own)| added / own).collect();
        out.bent = bent_share(&goes, &out.omega, &stirs);
        out
    }

    pub fn walls(&self) -> Vec<WallValue> {
        let turn = self.slopes.velocity(&self.cells, &self.state);
        let warmth = self.warmth();
        let mut out = Vec::new();
        for (i, c, s) in self.cells.outer() {
            let velocity = match self.edges.meets[i] {
                Meets::Wall(v) => Some(v),
                Meets::Slip => None,
                // A wall that blows: the pressure acts on it, nothing rubs.
                Meets::Velocity(_) if matches!(self.cells.bounds[i].place, Place::Wall(_)) => {
                    out.push(self.blowing(i, c));
                    continue;
                }
                _ => continue,
            };
            let b = &self.cells.bounds[i];
            let (density, viscosity) = (self.medium.density[c], self.medium.viscosity[c]);
            let shear = velocity.map_or(DVec3::ZERO, |v| {
                let law = self.stirred.is_some();
                slip(s, self.state.u[c], &turn[c], v, law) * (self.viscosity_at[i] / s.apart)
                    - s.unit.cross(self.spin(b.place)) * viscosity
            });
            let friction = (shear.length() / density).sqrt();
            out.push(WallValue {
                place: b.place,
                cell: c as u32,
                centre: self.cells.centre[c] + b.offset,
                area: b.area,
                pressure: self.state.p_at[i],
                shear,
                temperature: warmth.map_or(f64::NAN, |h| h.at()[i]),
                fluid_temperature: warmth
                    .map_or(f64::NAN, |h| h.at()[i] - h.entering()[i] / h.films()[i]),
                heat: warmth.map_or(0.0, |h| h.entering()[i]),
                film: warmth.map_or(0.0, |h| h.films()[i]),
                shine: self.heat.as_ref().map_or(0.0, |h| h.shine_at(i)),
                y_plus: density * friction * s.apart / viscosity,
            });
        }
        out
    }

    fn blowing(&self, i: usize, c: usize) -> WallValue {
        let b = &self.cells.bounds[i];
        let warm = (self.warmth()).map_or(f64::NAN, |_| self.edges.entering[i].temperature);
        WallValue {
            place: b.place,
            cell: c as u32,
            centre: self.cells.centre[c] + b.offset,
            area: b.area,
            pressure: self.state.p_at[i],
            shear: DVec3::ZERO,
            temperature: warm,
            fluid_temperature: warm,
            heat: 0.0,
            film: 0.0,
            shine: 0.0,
            y_plus: 0.0,
        }
    }

    /// How fast a wall turns, rad/s. The fluid at it is sheared by the turning
    /// too, not only by the change of its velocity away from the wall.
    fn spin(&self, place: Place) -> DVec3 {
        match self.case.condition(place) {
            Some(Condition::Wall(w)) => match w.motion {
                Motion::Turning(axis) => axis.rate,
                _ => DVec3::ZERO,
            },
            _ => DVec3::ZERO,
        }
    }

    pub fn openings(&self) -> Vec<OpeningValue> {
        let warmth = self.warmth();
        // With the mass that passes, kg/s into the region.
        let mut out: BTreeMap<_, (OpeningValue, f64)> = BTreeMap::new();
        for (i, c, s) in self.cells.outer() {
            if !self.edges.meets[i].is_opening() {
                continue;
            }
            let place = self.cells.bounds[i].place;
            let empty = OpeningValue {
                place,
                area: 0.0,
                volume_flow: 0.0,
                mass_flow: 0.0,
                pressure: 0.0,
                total_pressure: 0.0,
                temperature: 0.0,
                heat: 0.0,
                substance: [0.0; 2],
                gases: [0.0; GASES],
                age: 0.0,
            };
            let (o, mass) = out.entry(place).or_insert((empty, 0.0));
            let density = self.medium.density_at[i];
            let (out_of, p) = (self.state.flux_out[i], self.state.p_at[i]);
            let temperature = match warmth {
                None => f64::NAN,
                Some(_) if out_of < 0.0 => self.edges.entering[i].temperature,
                Some(h) => h.temperature()[c],
            };
            o.area += s.size;
            o.volume_flow -= out_of / density;
            o.pressure += p * s.size;
            // Summed over what passes, divided below.
            let motion = 0.5 * density * self.state.u_at[i].length_squared();
            o.total_pressure -= out_of / density * (p + motion);
            *mass -= out_of;
            o.temperature -= out_of * temperature;
            o.heat -= out_of
                * match &self.burning {
                    None => self.fluids.of(c).enthalpy(temperature),
                    Some(b) => b.holds(i, c, out_of < 0.0),
                };
            let share = match (&self.substance, &self.burning) {
                (None, None) => 0.0,
                _ if out_of < 0.0 => self.edges.entering[i].substance,
                (Some(s), _) => s.amount()[c],
                (None, Some(b)) => b.stream()[c],
            };
            o.substance[0] -= out_of * share;
            o.substance[1] -= out_of * share * share;
            if let Some(g) = &self.gases {
                let there = match out_of < 0.0 {
                    true => self.edges.entering[i].gases,
                    false => g.in_cell(c),
                };
                for (sum, y) in o.gases.iter_mut().zip(there) {
                    *sum -= out_of * y;
                }
            }
            // What comes in is new.
            if let (Some(a), true) = (&self.age, out_of > 0.0) {
                o.age -= out_of * a.amount()[c];
            }
        }
        (out.into_values())
            .map(|(mut o, mass)| {
                o.pressure /= o.area;
                if o.volume_flow == 0.0 {
                    o.total_pressure = o.pressure;
                } else {
                    o.total_pressure /= o.volume_flow;
                }
                o.temperature /= mass;
                o.mass_flow = mass;
                if mass != 0.0 {
                    let [mean, square] = o.substance.map(|s| s / mass);
                    o.substance = [mean, (square - mean * mean).max(0.0).sqrt()];
                    o.gases = o.gases.map(|s| s / mass);
                    o.age /= mass;
                }
                o
            })
            .collect()
    }

    /// What enters by openings and walls and is made inside, less what leaves.
    fn heat_left(&self, openings: &[OpeningValue]) -> f64 {
        let Some(h) = self.warmth() else { return 0.0 };
        let sizes: Vec<f64> = self.cells.bound.iter().map(|b| b.size).collect();
        let walls: f64 = h.through_skin(&sizes);
        let left = openings.iter().map(|o| o.heat).sum::<f64>() + walls;
        let t = h.temperature();
        // W for each degree of what passes through the openings.
        let passing: f64 = (self.cells.outer())
            .filter(|(i, ..)| self.edges.meets[*i].is_opening())
            .map(|(i, c, _)| {
                let capacity = self.fluids.of(c).heat_capacity(t[c]);
                0.5 * (self.state.flux_out[i] * capacity).abs()
            })
            .sum();
        match left.abs() < ROUNDING * passing {
            true => 0.0,
            false => left,
        }
    }
}
