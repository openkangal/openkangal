// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat in the sheets of iron from the flux density of every triangle over
//! half a period, and the resistance of the windings
//! (docs/design/machines.md, "Losses").

use crate::cut_edges::{nearness, CutEdges};
use crate::drawing::Machine;
use crate::field::{Field, State, PHASES};
use crate::plane::{dot, length, sub, P};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// V·s/mm² in a T.
const TESLA: f64 = 1e-6;

/// The sheets the iron is stacked of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheets {
    /// W/kg at 1.5 T and 50 Hz, as the grades of electrical steel are named
    /// after (EN 10106).
    pub at_50_hz: f64,
    /// mm.
    pub thickness: f64,
    /// Ohm mm.
    pub resistivity: f64,
    /// kg/m³.
    pub density: f64,
    /// The part of the length of the stack that is iron.
    pub filled: f64,
    /// `None`: the edges lose no more than the rest.
    pub cut: Option<CutEdges>,
}

/// W/mm³ of iron in a field of `size` V·s/mm²: the first times Hz, the second
/// times Hz².
impl Sheets {
    /// The currents in a sheet, for each `(d size/dt)²`: `σ d² / 12`, in
    /// W/mm³ over (V/mm²)².
    fn currents(&self) -> f64 {
        self.thickness * self.thickness / (12.0 * self.resistivity)
    }

    /// The rest of the loss at 50 Hz, taken to grow with the frequency and
    /// the square of the flux density: W/mm³ for 1 Hz and 1 V·s/mm².
    fn turning(&self) -> f64 {
        let peak = 1.5 * TESLA;
        let all = self.at_50_hz * self.density * 1e-9;
        let currents = self.currents() * 0.5 * (TAU * 50.0 * peak).powi(2);
        ((all - currents) / (50.0 * peak * peak)).max(0.0)
    }

    /// W for each mm³ of the iron, over Hz and over Hz², where the flux density
    /// swings as a sine with these peaks along both axes, V·s/mm².
    pub(crate) fn swinging(&self, peaks: P) -> [f64; 2] {
        let square = dot(peaks, peaks);
        [
            self.turning() * square,
            self.currents() * 0.5 * TAU * TAU * square,
        ]
    }

    /// Does the named loss leave room for that of the currents?
    pub fn fits(&self) -> bool {
        self.turning() > 0.0
    }

    /// W/kg of a sine of `tesla` at `hertz`.
    pub fn of_sine(&self, tesla: f64, hertz: f64) -> f64 {
        let b = tesla * TESLA;
        let all =
            self.turning() * hertz * b * b + self.currents() * 0.5 * (TAU * hertz * b).powi(2);
        all / (self.density * 1e-9)
    }
}

/// The heat in each triangle for each mm³ of the stack: the first times the
/// frequency, the second times its square.
#[derive(Clone, Debug, Default)]
pub struct IronLosses {
    pub by_triangle: Vec<[f64; 2]>,
    /// W for each mm of length, whole machine, standing and turning side.
    pub standing: [f64; 2],
    pub turning: [f64; 2],
}

impl IronLosses {
    /// Of slices of one length each.
    pub(crate) fn mean(all: Vec<IronLosses>) -> IronLosses {
        let share = 1.0 / all.len().max(1) as f64;
        let mut own = all.into_iter();
        let mut out = own.next().unwrap_or_default();
        let add = |to: &mut [f64; 2], of: [f64; 2]| (0..2).for_each(|k| to[k] += of[k]);
        for one in own {
            for (to, of) in out.by_triangle.iter_mut().zip(one.by_triangle) {
                add(to, of);
            }
            add(&mut out.standing, one.standing);
            add(&mut out.turning, one.turning);
        }
        let all = out.by_triangle.iter_mut();
        for v in all.chain([&mut out.standing, &mut out.turning]) {
            *v = v.map(|p| share * p);
        }
        out
    }
}

/// Goes through the triangles of iron and sums them. `of`: what one gives off, of
/// iron alone; `None`: it is not counted.
pub(crate) fn over_iron(
    field: &Field,
    sheets: &Sheets,
    of: impl Fn(usize) -> Option<[f64; 2]>,
) -> IronLosses {
    let areas = field.triangle_areas();
    let mut out = IronLosses {
        by_triangle: vec![[0.0; 2]; areas.len()],
        ..IronLosses::default()
    };
    let is_iron = |t: usize| {
        let own = field.region_of(t);
        own.is_some_and(|r| matches!(field.region(r).filling.law, crate::Law::Curve(_)))
    };
    let near = sheets
        .cut
        .map(|c| (c.more, nearness(field, is_iron, c.depth)));
    for (t, area) in areas.iter().enumerate() {
        let Some(mut own) = of(t).filter(|_| is_iron(t)) else {
            continue;
        };
        if let Some((more, near)) = &near {
            own[0] *= 1.0 + more * near[t];
        }
        let own = own.map(|p| p / sheets.filled);
        out.by_triangle[t] = own;
        let side = if field.is_turning(t) {
            &mut out.turning
        } else {
            &mut out.standing
        };
        for k in 0..2 {
            side[k] += own[k] * area * field.plan.sectors as f64;
        }
    }
    out
}

/// `states`: the rotor turned evenly over half a period, its end left out.
pub fn in_iron(field: &Field, states: &[State], sheets: &Sheets) -> IronLosses {
    let flux: Vec<Vec<P>> = states.iter().map(|s| field.flux(s)).collect();
    let (per_hertz, by_change) = (sheets.turning(), sheets.currents());
    let steps = states.len() as f64;
    over_iron(field, sheets, |t| {
        let turns = field.is_turning(t);
        let at = |i: usize| flux[i][t];
        let mut most = [0.0_f64; 2];
        let mut change = 0.0;
        for i in 0..states.len() {
            (0..2).for_each(|k| most[k] = most[k].max(at(i)[k].abs()));
            if i + 1 < states.len() {
                let d = sub(at(i + 1), at(i));
                change += dot(d, d);
            }
        }
        let count = if turns {
            // After half a period another pole stands where it was.
            steps - 1.0
        } else {
            let d = [0, 1].map(|k| -at(0)[k] - at(states.len() - 1)[k]);
            change += dot(d, d);
            steps
        };
        // A step is 1 / (2 f steps) long.
        let mean = change / count.max(1.0) * (2.0 * steps).powi(2);
        // In the rotor the flux only trembles about a mean.
        let swings = if turns { 0.0 } else { dot(most, most) };
        Some([per_hertz * swings, by_change * mean])
    })
}

/// How the winding is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Copper {
    /// Ohm mm.
    pub resistivity: f64,
    /// The part of the drawn conductors that is metal.
    pub filled: f64,
    /// From one slot to the next one of the coil at one end, mm; `None`: half a
    /// circle over that way.
    pub around_end: Option<f64>,
    /// Branches of a phase beside each other.
    pub paths: usize,
}

impl Copper {
    /// The length of one conductor outside the iron at one end, mm.
    pub fn end(&self, machine: &Machine) -> f64 {
        self.around_end.unwrap_or_else(|| {
            let regions = machine.plan.inner.iter().chain(&machine.plan.outer);
            let (mut sum, mut all) = (0.0, 0.0);
            for r in regions.filter(|r| r.filling.turns.iter().any(|t| *t != 0.0)) {
                let (area, middle) = r.outline.area();
                sum += area * length(middle);
                all += area;
            }
            let radius = sum / all;
            let span = match &machine.winding {
                Some(w) => TAU * w.span as f64 / w.slots() as f64,
                None => PI / machine.pairs as f64,
            };
            FRAC_PI_2 * radius * span
        })
    }

    /// Of one phase, ohm; `long`: the length of the iron, mm.
    pub fn resistance(&self, machine: &Machine, long: f64) -> f64 {
        let regions = machine.plan.inner.iter().chain(&machine.plan.outer);
        let mut sum = [0.0; PHASES];
        for r in regions {
            let turns = r.filling.turns.map(f64::abs);
            let all: f64 = turns.iter().sum();
            let area = r.outline.area().0 * self.filled;
            for (s, t) in sum.iter_mut().zip(turns) {
                *s += t * all / area;
            }
        }
        let mean = sum.iter().sum::<f64>() / PHASES as f64 * machine.drawn as f64;
        let paths = self.paths as f64;
        self.resistivity * (long + self.end(machine)) * mean / (paths * paths)
    }
}

#[cfg(test)]
#[path = "losses_tests.rs"]
pub(crate) mod tests;
