// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insulators that leak: a direct voltage that has settled, and one that
//! alternates (docs/design/electro.md, "Insulators that leak").

use super::electric::electro_error;
use super::losses::KeptLosses;
use super::result::{electric_result, ElectricResult};
use super::space::Space;
use super::{ElectricCase, Gives, Insulator, MadeOf};
use crate::AnalysisError;
use kangal_electro::electric::{
    leaking_mistakes, solve_leaking, ElectricModel, ElectricState, LeakingModel, LeakingState,
    Permittivity, Swings,
};
use kangal_electro::{SolveOptions, EPSILON_0};
use kangal_linsolve::c64;
use std::f64::consts::{SQRT_2, TAU};

/// What the voltages do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Stands {
    /// Just switched on: insulators do not leak yet.
    #[default]
    AtOnce,
    /// For so long that the currents through the insulators no longer change.
    Settled,
    /// Hz; the voltages are effective ones.
    Alternating(f64),
}

/// What leaks and what is lost.
#[derive(Clone, Debug, Default)]
pub struct LeakResult {
    /// A through each electrode, effective, with the part of it (0 to 1) that
    /// makes heat.
    pub currents: Vec<(f64, f64)>,
    /// S by rows, `[in step, a quarter ahead]`.
    pub admittance: Vec<Vec<[f64; 2]>>,
    /// W in each body and in all.
    pub losses: Vec<f64>,
    pub loss: f64,
    pub kept: KeptLosses,
    /// s: the longest time in which a charge on a body of the case leaks away
    /// (`ε ρ`), of those that leak.
    pub slowest: Option<f64>,
    /// How far the heat and what the electrodes put in are apart.
    pub balance: f64,
    /// The bodies that have come to one voltage, reached by no electrode.
    pub level: Vec<String>,
}

fn by_axes(v: [f64; 3]) -> Permittivity {
    match v[0] == v[1] && v[1] == v[2] {
        true => Permittivity::Same(v[0]),
        false => Permittivity::Tensor([[v[0], 0.0, 0.0], [0.0, v[1], 0.0], [0.0, 0.0, v[2]]]),
    }
}

impl Insulator {
    pub(super) fn tensor(&self) -> Permittivity {
        by_axes(self.along.unwrap_or([self.permittivity; 3]))
    }

    fn conductivity(&self) -> Permittivity {
        by_axes(self.resistivity.map_or([0.0; 3], |r| r.map(|r| 1.0 / r)))
    }

    /// s: how long a charge in it takes to fall to 1/e.
    pub fn forgets(&self) -> Option<f64> {
        let along = self.along.unwrap_or([self.permittivity; 3]);
        let own = self.resistivity?.into_iter().zip(along);
        let all = own.map(|(r, e)| r * EPSILON_0 * e);
        all.reduce(f64::max)
    }
}

impl ElectricCase<'_> {
    fn insulator(&self, body: usize) -> Option<&Insulator> {
        match &self.bodies[body].made_of {
            MadeOf::Insulator(i) => Some(i),
            MadeOf::Conductor => None,
        }
    }

    /// Why its voltages cannot stand as they are said to.
    pub(super) fn check_stands(&self) -> Result<(), AnalysisError> {
        let refuse = |text: String| Err(AnalysisError::Condition(text));
        let turned = self.sources.iter().find(|s| s.ahead != 0.0);
        if let (Some(s), false) = (turned, matches!(self.stands, Stands::Alternating(_))) {
            return refuse(format!(
                "{}: only a voltage that alternates runs ahead; set its degrees to 0",
                s.name
            ));
        }
        if self.stands == Stands::AtOnce {
            return Ok(());
        }
        if let Some(s) = (self.sources.iter()).find(|s| !matches!(s.gives, Gives::Voltage(_))) {
            return refuse(format!(
                "{}: a charge leaks away in time and does not alternate; give voltages here, or \
                 look at the field at once",
                s.name
            ));
        }
        if !self.sources.iter().any(|s| s.gives != Gives::Voltage(0.0)) {
            return refuse("no electrode has a voltage other than 0".into());
        }
        if self.stands != Stands::Settled {
            return Ok(());
        }
        // One that is said not to leak may be, but not one that is not known.
        let unknown = (0..self.bodies.len())
            .find(|b| self.insulator(*b).is_some_and(|i| i.resistivity.is_none()));
        if let Some(b) = unknown {
            return refuse(format!(
                "{}: a direct voltage parts as the insulators leak, and the resistivity of this \
                 one is not known. Give it in its material, or with Insulator Values",
                self.bodies[b].name
            ));
        }
        Ok(())
    }
}

/// The field of `field` with leaking insulators; `judging`: also where it is
/// wrong.
pub(super) fn compute(
    case: &ElectricCase,
    space: &Space,
    field: ElectricModel,
    judging: bool,
    options: &SolveOptions,
) -> Result<(ElectricResult, Option<Vec<f64>>), AnalysisError> {
    let nothing = Permittivity::Same(0.0);
    let of = |b: usize| case.insulator(b);
    let bodies = 0..case.bodies.len();
    let conductors = field.conductors.clone();
    let swings = match case.stands {
        Stands::Alternating(frequency) => {
            // The electrodes come in the order of their sources, free metal
            // after them.
            let given = case.sources.iter().map(|s| match s.gives {
                Gives::Voltage(v) => {
                    let angle = s.ahead.to_radians();
                    Some(c64::new(v * angle.cos(), v * angle.sin()))
                }
                _ => None,
            });
            let free = std::iter::repeat(None);
            Some(Swings {
                frequency,
                voltages: given.chain(free).take(conductors.len()).collect(),
            })
        }
        _ => None,
    };
    let is_swinging = swings.is_some();
    let model = LeakingModel {
        conductivity: std::iter::once(nothing)
            .chain((bodies.clone()).map(|b| of(b).map_or(nothing, Insulator::conductivity)))
            .collect(),
        loss: std::iter::once(0.0)
            .chain((bodies.clone()).map(|b| of(b).map_or(0.0, |i| i.loss)))
            .collect(),
        field,
        swings,
    };
    let s = solve_leaking(&model, options).map_err(electro_error)?;
    let mistakes = judging.then(|| leaking_mistakes(&model, &s));
    // Peaks are what an insulator has to stand.
    let peak = if is_swinging { SQRT_2 } else { 1.0 };
    let mut out = seen(case, space, &conductors, &s, peak);
    if let Stands::Alternating(frequency) = case.stands {
        // The part that takes no power, as a capacitance.
        out.capacitance = (s.admittance.iter())
            .map(|row| row.iter().map(|y| y.im / (TAU * frequency)).collect())
            .collect();
    }
    let mut losses = vec![0.0; case.bodies.len()];
    for (t, heat) in s.heat.iter().enumerate() {
        if let Some(b) = (space.mesh.region[t] as usize).checked_sub(1) {
            losses[b] += heat * space.mesh.volume(t);
        }
    }
    let elements = (0..s.heat.len())
        .filter(|t| space.mesh.region[*t] > 0)
        .map(|t| (space.mesh.tets[t], space.mesh.region[t] - 1, s.heat[t]));
    let forgets = bodies.filter_map(|b| of(b)?.forgets());
    out.leak = Some(LeakResult {
        currents: (s.currents.iter().zip(&s.voltages))
            .map(|(i, v)| {
                let (size, volts) = (i.norm_sqr().sqrt(), v.norm_sqr().sqrt());
                let power = v.re * i.re + v.im * i.im;
                let both = size * volts;
                (size, if both > 0.0 { power / both } else { 0.0 })
            })
            .collect(),
        admittance: (s.admittance.iter())
            .map(|row| row.iter().map(|y| [y.re, y.im]).collect())
            .collect(),
        loss: losses.iter().sum(),
        losses,
        kept: KeptLosses::of(&space.mesh.nodes, elements),
        slowest: forgets.reduce(f64::max),
        balance: s.balance,
        level: (s.level.iter())
            .map(|r| case.bodies[*r as usize - 1].name.clone())
            .collect(),
    });
    Ok((out, mistakes))
}

/// The state as the bodies see it, with fields and voltages `peak` times as
/// large.
fn seen(
    case: &ElectricCase,
    space: &Space,
    conductors: &[kangal_electro::electric::Conductor],
    s: &LeakingState,
    peak: f64,
) -> ElectricResult {
    let [re, im] = [0, 1].map(|p| {
        let field = |e: &[f64; 3]| e.map(|v| peak * v);
        ElectricState {
            potential: s.potential[p].iter().map(|v| peak * v).collect(),
            field: s.field[p].iter().map(field).collect(),
            corner_field: (s.corner_field[p].iter())
                .map(|c| c.each_ref().map(field))
                .collect(),
            ..ElectricState::default()
        }
    });
    let size = |v: &c64| match v.im == 0.0 {
        true => v.re,
        false => v.norm_sqr().sqrt(),
    };
    let state = ElectricState {
        voltages: s.voltages.iter().map(size).collect(),
        charges: s.charges.iter().map(size).collect(),
        energy: s.energy,
        forces: s.forces.clone(),
        ..re
    };
    electric_result(case, space, conductors, &state, Some(&im))
}
