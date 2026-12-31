// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rotor turned step by step: flux through the phases, torque from the
//! field in the gap and, on another way, from the voltages of the windings;
//! cogging without current (docs/design/machines.md, "The rotor turns").

use crate::drawing::Machine;
use crate::field::{Against, Field, Solver, State, PHASES};
use crate::losses::{in_iron, IronLosses, Sheets};
use crate::slant::Slant;
use crate::spread::spread;
use crate::MachineError;
use std::f64::consts::{PI, TAU};

/// Rotor angles solved one after the other, each from the field before it.
const IN_A_ROW: usize = 6;

/// A third of a period.
const THIRD: f64 = TAU / 3.0;

/// The two axes of the rotor: `d` along its magnets, `q` ahead of them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Axes {
    pub d: f64,
    pub q: f64,
}

impl Axes {
    /// Of phase values with the magnets `lead` rad before phase A.
    pub fn of([a, b, c]: [f64; PHASES], lead: f64) -> Axes {
        let at = [lead, lead - THIRD, lead + THIRD];
        let sum = |f: fn(f64) -> f64| a * f(at[0]) + b * f(at[1]) + c * f(at[2]);
        Axes {
            d: 2.0 / 3.0 * sum(f64::cos),
            q: -2.0 / 3.0 * sum(f64::sin),
        }
    }

    pub fn phases(self, lead: f64) -> [f64; PHASES] {
        [lead, lead - THIRD, lead + THIRD].map(|x| self.d * x.cos() - self.q * x.sin())
    }

    pub fn size(self) -> f64 {
        self.d.hypot(self.q)
    }

    /// `size` ahead of the `q` axis by `advance` rad, which weakens the field
    /// of the magnets.
    pub fn ahead(size: f64, advance: f64) -> Axes {
        Axes {
            d: -size * advance.sin(),
            q: size * advance.cos(),
        }
    }
}

/// A meshed machine with its length and connection.
pub struct Bench<'a> {
    pub machine: &'a Machine,
    pub field: &'a Field,
    /// Of the iron, mm.
    pub long: f64,
    /// Branches of a phase beside each other.
    pub paths: usize,
    pub slant: Slant,
}

/// Without current.
#[derive(Clone, Debug, Default)]
pub struct Idle {
    /// How far the magnets are ahead of phase A with the rotor as drawn, rad
    /// electrical.
    pub lead: f64,
    /// The largest flux of a phase as a sine, V·s.
    pub linkage: f64,
    /// Over a period from the rotor as drawn: rad electrical, V·s of each
    /// phase, and V at 1 rad/s electrical.
    pub angles: Vec<f64>,
    pub linkages: Vec<[f64; PHASES]>,
    pub voltages: Vec<[f64; PHASES]>,
    /// The waves of the voltage beside the first one, over it.
    pub distortion: f64,
    /// One turn of cogging: rad of the rotor, N·m.
    pub cogging: Vec<[f64; 2]>,
    /// From its lowest to its highest value, N·m.
    pub cogging_swing: f64,
    pub states: Vec<State>,
}

/// With current, over half a period.
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    /// A, the peak of a phase.
    pub current: Axes,
    /// The mean flux of the phases on both axes, V·s.
    pub linkage: Axes,
    /// rad electrical from the rotor as drawn, N·m.
    pub torques: Vec<[f64; 2]>,
    /// The mean of these, from the field in the gap.
    pub torque: f64,
    /// The same from the fluxes of the phases: the work of the voltages.
    pub torque_of_work: f64,
    /// From the lowest to the highest value over the mean.
    pub ripple: f64,
    pub linkages: Vec<[f64; PHASES]>,
    pub against: Against,
    pub iron: IronLosses,
    /// Of the slice in the middle of the length.
    pub states: Vec<State>,
    /// Of the others, when the machine is slanted.
    pub aside: Vec<Vec<State>>,
}

impl Loaded {
    pub fn slices(&self) -> Vec<&[State]> {
        let aside = self.aside.iter().map(Vec::as_slice);
        std::iter::once(self.states.as_slice())
            .chain(aside)
            .collect()
    }
}

/// The strength of the odd wave `order` in values over half a period, whose
/// second half is the first one turned over: `[cos, sin]`.
fn wave(values: &[f64], order: usize) -> [f64; 2] {
    let n = values.len() as f64;
    let mut out = [0.0; 2];
    for (i, v) in values.iter().enumerate() {
        let (s, c) = (order as f64 * PI * i as f64 / n).sin_cos();
        out[0] += 2.0 / n * v * c;
        out[1] += 2.0 / n * v * s;
    }
    out
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

type Stop<'a> = &'a (dyn Fn() -> bool + Sync);

impl Bench<'_> {
    fn pairs(&self) -> f64 {
        self.machine.pairs as f64
    }

    /// V·s of the phases as they are connected.
    fn of_phases(&self, s: &State) -> [f64; PHASES] {
        let own = self.field.linkages(s);
        own.map(|l| l * self.long / self.paths as f64)
    }

    /// The field at every angle (rad of the rotor) with the currents of the
    /// phases there.
    pub fn turned(
        &self,
        at: &[(f64, [f64; PHASES])],
        stopped: Stop,
    ) -> Result<Vec<State>, MachineError> {
        let rows: Vec<&[(f64, [f64; PHASES])]> = at.chunks(IN_A_ROW).collect();
        let paths = self.paths as f64;
        let all = spread(&rows, stopped, |row, stopped| {
            let mut solver = Solver::new(self.field);
            let mut out: Vec<State> = Vec::new();
            for (angle, currents) in *row {
                let own = currents.map(|i| i / paths);
                let next = solver.solve(*angle, own, out.last(), stopped)?;
                out.push(next);
            }
            Ok(out)
        })?;
        Ok(all.into_iter().flatten().collect())
    }

    /// Half a period in `steps`, as angles of the rotor.
    fn half(&self, steps: usize) -> impl Iterator<Item = f64> + '_ {
        (0..steps).map(move |i| PI * i as f64 / (steps as f64 * self.pairs()))
    }

    /// Turns it without current: `steps` over half a period, `fine` over one
    /// turn of cogging. Every slice of a slanted machine is as the one that is
    /// computed; `states` are those of this one.
    pub fn idle(&self, steps: usize, fine: usize, stopped: Stop) -> Result<Idle, MachineError> {
        let at: Vec<_> = self.half(steps).map(|a| (a, [0.0; PHASES])).collect();
        let states = self.turned(&at, stopped)?;
        let linkages: Vec<[f64; PHASES]> = states.iter().map(|s| self.of_phases(s)).collect();
        let of = |p: usize| -> Vec<f64> { linkages.iter().map(|l| l[p]).collect() };
        let [c, s] = wave(&of(0), 1);
        // c cos x + s sin x = |.| cos(x + lead)
        let lead = (-s).atan2(c);
        let size = (0..PHASES).map(|p| {
            let [c, s] = wave(&of(p), 1);
            c.hypot(s)
        });
        let linkage = size.sum::<f64>() / PHASES as f64;
        let slanted = |o: usize| self.slant.factor(o as f64 * self.pairs());
        let linkage = linkage * slanted(1).abs();
        // All odd waves the steps can tell apart.
        let orders: Vec<usize> = (1..steps).step_by(2).collect();
        let waves: Vec<Vec<[f64; 2]>> = (0..PHASES)
            .map(|p| {
                let own = |o: &usize| wave(&of(p), *o).map(|v| v * slanted(*o));
                orders.iter().map(own).collect()
            })
            .collect();
        let points = 4 * steps;
        let angles: Vec<f64> = (0..=points)
            .map(|i| TAU * i as f64 / points as f64)
            .collect();
        let sum = |x: f64, p: usize, of: fn(f64, f64, [f64; 2]) -> f64| -> f64 {
            let all = orders.iter().zip(&waves[p]);
            all.map(|(o, w)| of(*o as f64, x, *w)).sum()
        };
        let value = |o: f64, x: f64, [c, s]: [f64; 2]| c * (o * x).cos() + s * (o * x).sin();
        let slope = |o: f64, x: f64, [c, s]: [f64; 2]| o * (s * (o * x).cos() - c * (o * x).sin());
        let over = |of: fn(f64, f64, [f64; 2]) -> f64| -> Vec<[f64; PHASES]> {
            let own = angles.iter();
            own.map(|x| [0, 1, 2].map(|p| sum(*x, p, of))).collect()
        };
        let volts = |k: usize| orders[k] as f64 * waves[0][k][0].hypot(waves[0][k][1]);
        let others = (1..orders.len())
            .map(|k| volts(k).powi(2))
            .sum::<f64>()
            .sqrt();

        let mut cogging = Vec::new();
        let mut swing = 0.0;
        if self.machine.slots > 0 && fine > 0 {
            let (slots, poles) = (self.machine.slots, 2 * self.machine.pairs);
            let turns = slots * poles / gcd(slots, poles);
            let way = TAU / turns as f64;
            let at: Vec<_> = (0..fine)
                .map(|i| (way * i as f64 / fine as f64, [0.0; PHASES]))
                .collect();
            let own = self.turned(&at, stopped)?;
            let torque = |s: &State| self.long * self.field.torque(s);
            let torques: Vec<f64> = own.iter().map(torque).collect();
            let torques = self.slant.mean_of(&torques, turns as f64);
            cogging = own.iter().zip(torques).map(|(s, t)| [s.angle, t]).collect();
            cogging.push([way, cogging[0][1]]);
            swing = between(cogging.iter().map(|c| c[1]));
        }
        Ok(Idle {
            lead,
            linkage,
            voltages: over(slope),
            distortion: if volts(0) > 0.0 {
                others / volts(0)
            } else {
                0.0
            },
            linkages: over(value),
            angles,
            cogging,
            cogging_swing: swing,
            states,
        })
    }

    /// Turns it over half a period with a current that keeps its place to the
    /// magnets (A, peak of a phase).
    pub fn loaded(
        &self,
        idle: &Idle,
        current: Axes,
        steps: usize,
        limit: Option<f64>,
        sheets: Option<&Sheets>,
        stopped: Stop,
    ) -> Result<Loaded, MachineError> {
        let lead = |angle: f64| self.pairs() * angle + idle.lead;
        let angles: Vec<f64> = self.half(steps).collect();
        // The one in the middle first: the pictures are of it.
        let mut offsets = self.slant.offsets();
        let middle = offsets.len() / 2;
        offsets.swap(0, middle);
        let at: Vec<_> = offsets
            .iter()
            .flat_map(|d| angles.iter().map(move |a| (a, d)))
            .map(|(a, d)| (a + d, current.phases(lead(*a))))
            .collect();
        let mut slices: Vec<Vec<State>> = Vec::with_capacity(offsets.len());
        let mut rest = self.turned(&at, stopped)?.into_iter();
        for _ in &offsets {
            slices.push(rest.by_ref().take(steps).collect());
        }
        let share = 1.0 / slices.len() as f64;
        let mut linkages = vec![[0.0; PHASES]; steps];
        let mut torques: Vec<[f64; 2]> = angles.iter().map(|a| [self.pairs() * a, 0.0]).collect();
        let mut against = Against::default();
        for s in &slices {
            for (i, state) in s.iter().enumerate() {
                let own = self.of_phases(state);
                (0..PHASES).for_each(|p| linkages[i][p] += share * own[p]);
                torques[i][1] += share * self.long * self.field.torque(state);
                let own = self.field.against_magnets(state, limit);
                against.strongest = kangal_field::larger(against.strongest, own.strongest);
                against.beyond = kangal_field::larger(against.beyond, own.beyond);
            }
        }
        let mut linkage = Axes::default();
        for (l, angle) in linkages.iter().zip(&angles) {
            let own = Axes::of(*l, lead(*angle));
            linkage.d += own.d / steps as f64;
            linkage.q += own.q / steps as f64;
        }
        let torque = torques.iter().map(|t| t[1]).sum::<f64>() / steps as f64;
        let swing = between(torques.iter().map(|t| t[1]));
        let iron = sheets.map_or_else(IronLosses::default, |own| {
            let all = slices.iter().map(|s| in_iron(self.field, s, own));
            IronLosses::mean(all.collect())
        });
        let mut slices = slices.into_iter();
        let states = slices.next().unwrap_or_default();
        Ok(Loaded {
            current,
            linkage,
            torque,
            torque_of_work: self.torque_of(current, linkage),
            ripple: if torque == 0.0 {
                0.0
            } else {
                swing / torque.abs()
            },
            torques,
            linkages,
            against,
            iron,
            states,
            aside: slices.collect(),
        })
    }

    /// For a small change of the current: that of the linkage in d by the
    /// currents in d and q, then of that in q, H.
    pub fn inductance(
        &self,
        idle: &Idle,
        at: &Loaded,
        steps: usize,
        stopped: Stop,
    ) -> Result<[[f64; 2]; 2], MachineError> {
        let by = 0.02 * at.current.size();
        if !(by > 0.0) {
            return MachineError::refuse("the switches need a current above 0");
        }
        let moved = |d: f64, q: f64| -> Result<[f64; 2], MachineError> {
            let current = Axes {
                d: at.current.d + d,
                q: at.current.q + q,
            };
            let own = self.loaded(idle, current, steps, None, None, stopped)?;
            Ok([
                (own.linkage.d - at.linkage.d) / by,
                (own.linkage.q - at.linkage.q) / by,
            ])
        };
        let (d, q) = (moved(by, 0.0)?, moved(0.0, by)?);
        Ok([[d[0], q[0]], [d[1], q[1]]])
    }

    /// The mean torque by the work of the voltages: over a whole turn of the
    /// field nothing of it stays in the field.
    pub fn torque_of(&self, current: Axes, linkage: Axes) -> f64 {
        1.5 * self.pairs() * (linkage.d * current.q - linkage.q * current.d)
    }
}

/// From the lowest to the highest of `values`.
fn between(values: impl Iterator<Item = f64>) -> f64 {
    let [mut low, mut high] = [f64::INFINITY, f64::NEG_INFINITY];
    for v in values {
        low = low.min(v);
        high = high.max(v);
    }
    if high >= low {
        high - low
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_axes_and_back() {
        let a = Axes { d: -3.0, q: 7.0 };
        for lead in [0.0, 0.7, 2.9, -1.3] {
            let b = Axes::of(a.phases(lead), lead);
            assert!((a.d - b.d).abs() < 1e-12 && (a.q - b.q).abs() < 1e-12);
        }
        let ahead = Axes::ahead(2.0, 0.5);
        assert!(ahead.d < 0.0 && (ahead.size() - 2.0).abs() < 1e-12);
    }

    #[test]
    fn waves_come_from_half_a_period() {
        let f = |x: f64| 2.0 * (x + 0.4).cos() + 0.3 * (3.0 * x).sin();
        let v: Vec<f64> = (0..12).map(|i| f(PI * f64::from(i) / 12.0)).collect();
        let [c, s] = wave(&v, 1);
        assert!((c.hypot(s) - 2.0).abs() < 1e-12 && ((-s).atan2(c) - 0.4).abs() < 1e-12);
        assert!((wave(&v, 3)[1] - 0.3).abs() < 1e-12);
    }
}
