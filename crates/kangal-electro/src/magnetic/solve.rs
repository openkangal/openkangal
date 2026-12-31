// SPDX-License-Identifier: AGPL-3.0-or-later
//! The field of a model by Newton's method. The equations are those of the
//! lowest place of a bowl, so a step that is too long is halved until it
//! leads down.

use super::boundary::close;
use super::equations::Equations;
use super::gauge::Metal;
use super::given::Given;
use super::model::MagneticModel;
use super::ready::Lead;
use super::result::MagneticState;
use crate::{ElectroError, Order, SolveOptions};
use kangal_field::edge::EdgeOrder;
use kangal_linsolve::Csr;

const STEPS: usize = 60;
const HALVINGS: usize = 30;
/// The field has settled when a step changes this part of it.
const SETTLED: f64 = 1e-6;

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// The field of `model`.
pub fn solve(model: &MagneticModel, options: &SolveOptions) -> Result<MagneticState, ElectroError> {
    solve_from(model, &Given::default(), options)
}

/// The same from what is `given`.
pub fn solve_from(
    model: &MagneticModel,
    given: &Given,
    options: &SolveOptions,
) -> Result<MagneticState, ElectroError> {
    model.check()?;
    given.check(model)?;
    let mut model = model.clone();
    let mut closed = Vec::new();
    for w in &mut model.windings {
        if close(model.mesh, &model.outside, w, options)? {
            closed.push(w.name.clone());
        }
    }
    let order = match options.order {
        Order::Second => EdgeOrder::Second,
        Order::First => EdgeOrder::First,
    };
    let mut equations = Equations::new(&model, order, Metal::default())?;
    equations.start(given);
    let equations = equations;
    let numbers = &equations.numbers;
    let units: Vec<Vec<f64>> = (model.windings.iter())
        .map(|w| equations.current(w))
        .collect::<Result<_, _>>()?;
    let mut side = vec![0.0; equations.space.size()];
    for (w, unit) in model.windings.iter().zip(&units) {
        let whole = w.current * w.turns;
        side.iter_mut().zip(unit).for_each(|(s, u)| *s += whole * u);
    }

    let nothing = vec![0.0; equations.space.size()];
    let mut a = nothing.clone();
    let mut left = equations.left(&a, &side)?;
    let first = dot(&numbers.free(&left.side), &numbers.free(&left.side)).sqrt();
    let (mut steps, mut change) = (0, 0.0);
    let ready = |a: &[f64]| -> Result<(Csr, Option<Lead>), ElectroError> {
        let slope = equations.slope(a)?;
        let lead = Lead::new(&slope, equations.are_edges(), options)?;
        Ok((slope, lead))
    };
    let (mut slope, mut lead) = ready(&a)?;
    while let Some(own) = &lead {
        if (options.stopped)() {
            return Err(ElectroError::Stopped);
        }
        if steps > 0 && (!model.is_curved() || change <= SETTLED) {
            break;
        }
        if steps == STEPS {
            return Err(ElectroError::NotSettled(change));
        }
        let free = numbers.free(&left.side);
        let step = own.solve(
            equations.joined(&slope),
            std::slice::from_ref(&free),
            options,
        )?;
        let step = numbers.all(&step[0], &nothing);
        let down = dot(&numbers.free(&step), &free);
        let mut part = 1.0;
        let mut halvings = 0;
        let next = loop {
            let next: Vec<f64> = a.iter().zip(&step).map(|(a, s)| a + part * s).collect();
            let found = equations.left(&next, &side)?;
            // As good as level counts too: near the end all is rounding.
            let level = 1e-12 * left.energy.abs().max(found.energy.abs());
            if found.energy <= left.energy - 1e-4 * part * down + level {
                left = found;
                break next;
            }
            halvings += 1;
            part *= 0.5;
            if halvings == HALVINGS {
                return Err(ElectroError::NotSettled(change));
            }
        };
        let size = energy_of(&slope, &numbers.free(&next));
        let moved = part * part * energy_of(&slope, &numbers.free(&step));
        change = change_of(moved, size, left.energy);
        a = next;
        steps += 1;
        if model.is_curved() {
            (slope, lead) = ready(&a)?;
        }
    }

    let sides: Vec<Vec<f64>> = units.iter().map(|u| numbers.free(u)).collect();
    let answers = match &lead {
        Some(lead) => lead.solve(equations.joined(&slope), &sides, options)?,
        None => sides.clone(),
    };
    let turns: Vec<f64> = model.windings.iter().map(|w| w.turns).collect();
    let mut inductance: Vec<Vec<f64>> = (sides.iter().zip(&turns))
        .map(|(s, n)| {
            let one = |(x, m): (&Vec<f64>, &f64)| n * m * dot(s, x);
            answers.iter().zip(&turns).map(one).collect()
        })
        .collect();
    for i in 0..inductance.len() {
        for j in 0..i {
            let mean = 0.5 * (inductance[i][j] + inductance[j][i]);
            (inductance[i][j], inductance[j][i]) = (mean, mean);
        }
    }
    let linkages = (units.iter().zip(&model.windings))
        .map(|(u, w)| w.turns * dot(u, &a) + given.linkage(&model, w));
    let rest = numbers.free(&left.side);
    let remainder = match first > 0.0 {
        true => dot(&rest, &rest).sqrt() / first,
        false => 0.0,
    };
    let mut out = MagneticState::of(&equations, &a)?;
    out.linkages = linkages.collect();
    out.inductance = inductance;
    out.energy = match given.even == [0.0; 3] {
        true => left.energy + dot(&a, &side),
        false => out.energies.iter().sum(),
    };
    out.steps = steps;
    out.remainder = remainder;
    out.closed = closed;
    Ok(out)
}

/// The change of a step, measured with the energy of the field. Where a magnet
/// is shut in there is hardly a field, and the steps are rounding: they count
/// against the energy its material holds.
pub(super) fn change_of(moved: f64, field: f64, whole: f64) -> f64 {
    let size = kangal_field::larger(field, whole.abs());
    match size > 0.0 {
        true => (moved / size).sqrt(),
        false => 0.0,
    }
}

fn energy_of(slope: &Csr, x: &[f64]) -> f64 {
    let mut y = vec![0.0; x.len()];
    slope.matvec(x, &mut y);
    dot(x, &y)
}
