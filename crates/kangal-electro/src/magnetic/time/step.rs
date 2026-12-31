// SPDX-License-Identifier: AGPL-3.0-or-later
//! One step after the other. A step looks back at two moments; at one only
//! after the start and after a jump. Only what is told of the metal and the
//! linkages of the coils is kept from moment to moment.

use super::model::{Fed, TimedModel};
use super::newton::{dot, product, CoilNow, Flow, Kept, Problem, Ready};
use super::push::push;
use crate::magnetic::equations::Equations;
use crate::magnetic::gauge::Metal;
use crate::magnetic::potential::gradients;
use crate::magnetic::{MagneticModel, MagneticState, Remanence, Winding};
use crate::{ElectroError, Order, SolveOptions};
use kangal_field::edge::EdgeOrder;
use kangal_field::vec3::{add, V3};
use kangal_linsolve::Csr;

/// So many moments are kept: the third judges the step.
const KEPT: usize = 3;

struct Held {
    t: f64,
    x: Vec<f64>,
    linkages: Vec<f64>,
}

/// A coil in one turn: the product of its current with every function.
struct Unit {
    all: Vec<f64>,
    free: Vec<f64>,
}

pub struct Running<'a> {
    model: &'a TimedModel<'a>,
    options: SolveOptions<'a>,
    order: EdgeOrder,
    is_metal: Vec<bool>,
    /// Where the bodies are drawn.
    base: Equations<'a>,
    metal: Csr,
    units: Vec<Unit>,
    /// The last moment first.
    past: Vec<Held>,
    start: Vec<f64>,
    /// The largest change of the metal and linkage there was.
    largest: [f64; 2],
    /// The equations of the last step, and the way of the body in it.
    ready: Option<Ready>,
    ready_at: f64,
}

/// What a step came to; it counts once it is given to [`Running::accept`].
#[derive(Clone, Debug, Default)]
pub struct Moment {
    /// s.
    pub t: f64,
    /// mm.
    pub way: f64,
    /// A, in one turn of each coil.
    pub currents: Vec<f64>,
    /// V·s, through all turns of each coil.
    pub linkages: Vec<f64>,
    /// N along its way, on the body that moves.
    pub force: f64,
    /// W, of the currents in metal.
    pub heat: f64,
    /// How far the step may be off, as a part of the largest change; none
    /// until enough moments are known.
    pub error: Option<f64>,
    x: Vec<f64>,
    /// `dA/dt` at the free unknowns.
    pace: Vec<f64>,
}

/// The field at a moment.
#[derive(Clone, Debug, Default)]
pub struct TimedField {
    pub state: MagneticState,
    /// A/mm² at the corners of each element of metal.
    pub eddy: Vec<(u32, [V3; 4])>,
}

/// The step from the moments before it: how much the new one counts, and
/// from what it starts, as sums of the known ones.
fn back(h: f64, past: &[Held]) -> (f64, Vec<f64>) {
    let [first, second, ..] = past else {
        return (1.0, vec![1.0]);
    };
    let r = h / (first.t - second.t);
    let a0 = (1.0 + 2.0 * r) / (1.0 + r);
    (a0, vec![(1.0 + r) / a0, -r * r / (1.0 + r) / a0])
}

fn sum(parts: &[f64], of: impl Fn(usize) -> Vec<f64>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        let own = of(k);
        out.resize(own.len(), 0.0);
        out.iter_mut().zip(own).for_each(|(o, v)| *o += part * v);
    }
    out
}

impl<'a> Running<'a> {
    /// All at rest at 0 s: no current flows, and the magnets have their
    /// field.
    pub fn new(
        model: &'a TimedModel<'a>,
        options: SolveOptions<'a>,
    ) -> Result<Running<'a>, ElectroError> {
        model.check()?;
        let mesh = model.field.mesh;
        let order = match options.order {
            Order::Second => EdgeOrder::SecondWithGradients,
            Order::First => EdgeOrder::First,
        };
        let is_metal: Vec<bool> = (mesh.region.iter())
            .map(|r| model.conductivity[*r as usize] > 0.0)
            .collect();
        let own = Metal {
            is: &is_metal,
            ..Metal::default()
        };
        let base = Equations::new(&model.field, order, own)?;
        let metal = base.metal(&|r| model.conductivity[r as usize])?;
        let mut units = Vec::new();
        for c in &model.coils {
            let mut all = base.current(&Winding {
                name: c.name.clone(),
                current: 1.0,
                turns: c.turns,
                density: c.density.clone(),
            })?;
            all.iter_mut().for_each(|v| *v *= c.turns);
            // It leaves no charge at a node.
            let first = all.len() - base.gradients();
            all[first..].fill(0.0);
            units.push(Unit {
                free: base.numbers.free(&all),
                all,
            });
        }
        let mut out = Running {
            model,
            options,
            order,
            is_metal,
            base,
            metal,
            units,
            past: Vec::new(),
            start: Vec::new(),
            largest: [0.0; 2],
            ready: None,
            ready_at: f64::NAN,
        };
        let a = out.at_rest()?;
        let x = out.base.numbers.free(&a);
        out.start.clone_from(&x);
        out.past.push(Held {
            t: 0.0,
            linkages: out.units.iter().map(|u| dot(&u.all, &a)).collect(),
            x,
        });
        Ok(out)
    }

    /// The field of the magnets alone, at every unknown.
    fn at_rest(&self) -> Result<Vec<f64>, ElectroError> {
        let nothing = vec![0.0; self.base.space.size()];
        let materials = &self.model.field.materials;
        if materials.iter().all(|m| m.remanence == Remanence::None) {
            return Ok(nothing);
        }
        // Steady, so metal is as all else; how its potential is chosen does
        // not count, for only changes of it drive currents.
        let equations = Equations::new(&self.model.field, self.order, Metal::default())?;
        let problem = Problem {
            equations: &equations,
            kept: None,
            coils: Vec::new(),
        };
        let first = equations.numbers.free(&nothing);
        let (x, _) = problem.solve(&first, &mut None, false, &self.options)?;
        Ok(equations.numbers.all(&x, &nothing))
    }

    pub fn time(&self) -> f64 {
        self.past.first().map_or(0.0, |p| p.t)
    }

    /// V·s, of each coil at the last moment.
    pub fn linkages(&self) -> &[f64] {
        self.past.first().map_or(&[], |p| &p.linkages)
    }

    /// The ways between which the room can follow the body, mm.
    pub fn reach(&self) -> [f64; 2] {
        self.model.stretch.map_or([0.0; 2], |s| s.range())
    }

    /// Calls `with` with the equations where the body is at `way`.
    fn placed<T>(
        &self,
        way: f64,
        with: impl FnOnce(&Equations) -> Result<T, ElectroError>,
    ) -> Result<T, ElectroError> {
        let Some(stretch) = self.model.stretch.filter(|_| way != 0.0) else {
            return with(&self.base);
        };
        let mesh = stretch.at(self.model.field.mesh, way);
        let mut field = MagneticModel {
            mesh: &mesh,
            ..self.model.field.clone()
        };
        for (r, material) in (0u32..).zip(&mut field.materials) {
            // The axis of a round magnet goes with it.
            if let (true, Remanence::Radial { point, .. }) =
                (stretch.is_own(r), &mut material.remanence)
            {
                add(point, way, stretch.direction());
            }
        }
        let own = Metal {
            is: &self.is_metal,
            ..Metal::default()
        };
        with(&Equations::new(&field, self.order, own)?)
    }

    /// The moment `h` later with these values of the coils and the body at
    /// `way`. It may be asked for again with others.
    pub fn after(&mut self, h: f64, values: &[f64], way: f64) -> Result<Moment, ElectroError> {
        if !(h > 0.0 && h.is_finite()) || values.len() != self.units.len() {
            return Err(ElectroError::BadValue("a step in time".into()));
        }
        let (a0, parts) = back(h, &self.past);
        let rate = a0 / h;
        let from = sum(&parts, |k| self.past[k].x.clone());
        let linked = sum(&parts, |k| self.past[k].linkages.clone());
        let mut ready = self.ready.take();
        let is_same = self.ready_at == way;
        self.ready_at = way;
        let found = self.placed(way, |equations| {
            let coils = self.units.iter().zip(&self.model.coils).enumerate();
            let coils = coils.map(|(k, (unit, coil))| CoilNow {
                all: &unit.all,
                free: &unit.free,
                flow: match coil.fed {
                    Fed::Current => Flow::Given(values[k]),
                    Fed::Voltage(r) => Flow::Voltage {
                        u: values[k],
                        r,
                        from: linked[k],
                    },
                },
            });
            let problem = Problem {
                equations,
                coils: coils.collect(),
                kept: Some(Kept {
                    rate,
                    metal: &self.metal,
                    from: from.clone(),
                }),
            };
            let first = &self.past[0].x;
            let (x, currents) = problem.solve(first, &mut ready, is_same, &self.options)?;
            let pace: Vec<f64> = x.iter().zip(&from).map(|(a, b)| rate * (a - b)).collect();
            let force = match self.model.stretch {
                Some(s) => {
                    let nothing = vec![0.0; equations.space.size()];
                    let a = equations.numbers.all(&x, &nothing);
                    let paces = equations.numbers.all(&pace, &nothing);
                    push(self.model, s, equations, &a, &paces, &currents)?
                }
                None => 0.0,
            };
            Ok((x, pace, currents, force))
        });
        self.ready = ready;
        let (x, pace, currents, force) = found?;
        let mut out = Moment {
            t: self.time() + h,
            way,
            currents,
            linkages: self.units.iter().map(|u| dot(&u.free, &x)).collect(),
            force,
            heat: dot(&pace, &product(&self.metal, &pace)),
            error: None,
            x,
            pace,
        };
        out.error = self.error(h, a0, &out);
        Ok(out)
    }

    fn size(&self, x: &[f64]) -> f64 {
        dot(x, &product(&self.metal, x)).max(0.0).sqrt()
    }

    fn changes(&self, x: &[f64], linkages: &[f64]) -> [f64; 2] {
        let off: Vec<f64> = x.iter().zip(&self.start).map(|(a, b)| a - b).collect();
        let most = linkages.iter().map(|v| v.abs());
        [self.size(&off), kangal_field::largest(most)]
    }

    /// From how far the moment lies off the line or bow through those before.
    fn error(&self, h: f64, a0: f64, m: &Moment) -> Option<f64> {
        let steps: Vec<f64> = self.past.windows(2).map(|w| w[0].t - w[1].t).collect();
        let (parts, share) = match steps[..] {
            [] => return None,
            [r] => (vec![1.0 + h / r, -h / r], h / (2.0 * h + r)),
            [r, s, ..] => {
                // The bow through 0, -r and -r - s, at h.
                let (p, q) = (h + r, h + r + s);
                let parts = vec![
                    p * q / (r * (r + s)),
                    -h * q / (r * s),
                    h * p / (s * (r + s)),
                ];
                (parts, (h / a0) / (q + h / a0))
            }
        };
        let line = sum(&parts, |k| self.past[k].x.clone());
        let linked = sum(&parts, |k| self.past[k].linkages.clone());
        let off: Vec<f64> = m.x.iter().zip(&line).map(|(a, b)| a - b).collect();
        let off = [
            self.size(&off),
            kangal_field::largest(m.linkages.iter().zip(&linked).map(|(a, b)| (a - b).abs())),
        ];
        let now = self.changes(&m.x, &m.linkages);
        let part = |k: usize| {
            let size = kangal_field::larger(self.largest[k], now[k]);
            if size > 0.0 {
                share * off[k] / size
            } else {
                0.0
            }
        };
        Some(kangal_field::larger(part(0), part(1)))
    }

    pub fn accept(&mut self, m: &Moment) {
        let now = self.changes(&m.x, &m.linkages);
        for (l, n) in self.largest.iter_mut().zip(now) {
            *l = kangal_field::larger(*l, n);
        }
        let held = Held {
            t: m.t,
            x: m.x.clone(),
            linkages: m.linkages.clone(),
        };
        self.past.insert(0, held);
        self.past.truncate(KEPT);
    }

    /// Something jumps now: the next step looks back at this moment only.
    pub fn jump(&mut self) {
        self.past.truncate(1);
    }

    /// The field at a moment.
    pub fn field(&self, m: &Moment) -> Result<TimedField, ElectroError> {
        self.placed(m.way, |equations| {
            let nothing = vec![0.0; equations.space.size()];
            let a = equations.numbers.all(&m.x, &nothing);
            let mut state = MagneticState::of(equations, &a)?;
            state.linkages.clone_from(&m.linkages);
            state.energy = state.energies.iter().sum();
            let pace = equations.numbers.all(&m.pace, &nothing);
            let mesh = equations.model.mesh;
            let mut eddy = Vec::new();
            for t in (0..mesh.tets.len()).filter(|t| self.is_metal[*t]) {
                let (g, _) = gradients(mesh, t)?;
                let own = equations.space.of_tet(t);
                let conductivity = self.model.conductivity[mesh.region[t] as usize];
                let at = |k: usize| {
                    let l = std::array::from_fn(|i| f64::from(u8::from(i == k)));
                    let value = equations.functions(t, &g, &l).value;
                    let mut j = [0.0; 3];
                    for (i, n) in own.iter().zip(&value).take(self.order.count()) {
                        add(&mut j, -conductivity * pace[*i], *n);
                    }
                    j
                };
                eddy.push((t as u32, std::array::from_fn(at)));
            }
            Ok(TimedField { state, eddy })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(t: f64, v: f64) -> Held {
        Held {
            t,
            x: vec![v],
            linkages: Vec::new(),
        }
    }

    /// A bow is followed exactly by steps of any length.
    #[test]
    fn a_step_that_looks_back_twice_knows_the_slope_of_a_bow() {
        let y = |t: f64| 3.0 - 2.0 * t + 0.5 * t * t;
        let past = [held(1.0, y(1.0)), held(0.7, y(0.7))];
        let h = 0.45;
        let (a0, parts) = back(h, &past);
        let from = sum(&parts, |k| past[k].x.clone());
        let slope = a0 / h * (y(1.45) - from[0]);
        assert!((slope - (-2.0 + 1.45)).abs() < 1e-12, "{slope}");
        let (a0, parts) = back(h, &past[..1]);
        assert_eq!((a0, parts), (1.0, vec![1.0]));
    }
}
