// SPDX-License-Identifier: AGPL-3.0-or-later
//! The potential of a model: one solution for each conductor, then the
//! voltages that fit the charges asked for.

use super::equations::Equations;
use super::model::{Drive, ElectricModel};
use super::result::ElectricState;
use crate::beyond::Joined;
use crate::direct::{Numbering, Ready};
use crate::{small, ElectroError, Order, SolveOptions};
use kangal_linsolve::{Csr, Operator};

/// A field with its charges: the sum of the rows of `a` that belong to each
/// conductor, less what sits in insulators there.
pub(super) fn charges_of(
    a: &Joined,
    x: &[f64],
    given: &[f64],
    of: &[Option<u32>],
    count: usize,
) -> Vec<f64> {
    let mut flow = vec![0.0; x.len()];
    a.apply(x, &mut flow);
    let mut out = vec![0.0; count];
    for ((f, g), c) in flow.iter().zip(given).zip(of) {
        if let Some(c) = c {
            out[*c as usize] += f - g;
        }
    }
    out
}

/// The potential at every unknown and what the conductors have.
pub(super) struct Solved {
    pub potential: Vec<f64>,
    pub voltages: Vec<f64>,
    pub charges: Vec<f64>,
    pub capacitance: Vec<Vec<f64>>,
    pub energy: f64,
    pub remainder: f64,
}

/// The field of `model`.
pub fn solve(model: &ElectricModel, options: &SolveOptions) -> Result<ElectricState, ElectroError> {
    model.check()?;
    let equations = Equations::new(model, options.order == Order::Second);
    let s = solved(&equations, options)?;
    Ok(ElectricState::of(
        &equations,
        s.potential,
        s.voltages,
        s.charges,
        s.capacitance,
        s.energy,
        s.remainder,
    ))
}

/// The conductor of each unknown, and the unknowns with an equation.
pub(super) fn asked(
    equations: &Equations,
    matrix: &Csr,
) -> Result<(Vec<Option<u32>>, Numbering), ElectroError> {
    let model = equations.model;
    let of = equations.conductors()?;
    let grounded = equations.grounded()?;
    if let Some(i) = (0..of.len()).find(|i| grounded[*i] && of[*i].is_some()) {
        let c = of[i].map_or(0, |c| c as usize);
        if model.conductors[c].drive != Drive::Voltage(0.0) {
            return Err(ElectroError::Touching(
                model.conductors[c].name.clone(),
                "the grounded side of the room".into(),
            ));
        }
    }
    // Unknowns inside a conductor have no equation of their own.
    let free = (0..of.len())
        .map(|i| of[i].is_none() && !grounded[i] && matrix.indptr[i + 1] > matrix.indptr[i]);
    let numbers = Numbering::of(free);
    let levelled = model.outside.round == crate::RoundEdge::Open && model.outside.dimensions() == 3;
    let any_grounded = grounded.iter().any(|g| *g);
    let fixed = |d: &Drive| matches!(d, Drive::Voltage(_));
    if !levelled && !any_grounded && !model.conductors.iter().any(|c| fixed(&c.drive)) {
        return Err(ElectroError::NoVoltage);
    }
    Ok((of, numbers))
}

/// The potential of the model of `equations`, which is checked.
pub(super) fn solved(
    equations: &Equations,
    options: &SolveOptions,
) -> Result<Solved, ElectroError> {
    let model = equations.model;
    let count = model.conductors.len();
    let matrix = equations.matrix()?;
    let beyond = equations.beyond()?;
    let a = Joined {
        matrix: &matrix,
        beyond: &beyond,
    };
    let (of, numbers) = asked(equations, &matrix)?;

    // The charges in insulators with all conductors at 0, then each conductor
    // alone at 1.
    let given = equations.charges()?;
    let bases: Vec<Vec<f64>> = (0..count as u32)
        .map(|c| {
            of.iter()
                .map(|o| f64::from(u8::from(*o == Some(c))))
                .collect()
        })
        .collect();
    let nothing = vec![0.0; equations.size];
    let mut sides = vec![numbers.free(&given)];
    for b in &bases {
        let mut flow = vec![0.0; equations.size];
        a.apply(b, &mut flow);
        flow.iter_mut().for_each(|f| *f = -*f);
        sides.push(numbers.free(&flow));
    }
    let ready = Ready::new(numbers.inner(&matrix), beyond.inner(&numbers), options)?;
    let solved = ready.solve(&sides, options)?;
    let own = numbers.all(&solved[0], &nothing);
    let alone: Vec<Vec<f64>> = (bases.iter().zip(&solved[1..]))
        .map(|(b, s)| numbers.all(s, b))
        .collect();

    let first = charges_of(&a, &own, &given, &of, count);
    // By columns: the charges everywhere with one conductor at 1 V.
    let columns: Vec<Vec<f64>> = (alone.iter())
        .map(|x| charges_of(&a, x, &nothing, &of, count))
        .collect();
    let capacitance: Vec<Vec<f64>> = (0..count)
        .map(|i| {
            (0..count)
                .map(|j| 0.5 * (columns[j][i] + columns[i][j]))
                .collect()
        })
        .collect();
    let voltages = voltages(model, &capacitance, &first)?;

    let mut potential = own;
    for (x, v) in alone.iter().zip(&voltages) {
        for (p, x) in potential.iter_mut().zip(x) {
            *p += v * x;
        }
    }
    let charges = (0..count)
        .map(|i| {
            first[i]
                + (0..count)
                    .map(|j| capacitance[i][j] * voltages[j])
                    .sum::<f64>()
        })
        .collect();
    let mut flow = vec![0.0; equations.size];
    a.apply(&potential, &mut flow);
    let energy = 0.5 * flow.iter().zip(&potential).map(|(f, p)| f * p).sum::<f64>();
    let left = remainder(&flow, &given, &numbers);
    if !left.is_finite() {
        return Err(ElectroError::Solve(
            "the voltages come out as no numbers".into(),
        ));
    }
    Ok(Solved {
        potential,
        voltages,
        charges,
        capacitance,
        energy,
        remainder: left,
    })
}

/// What is left of the equations as a part of the largest charge at an
/// unknown.
fn remainder(flow: &[f64], given: &[f64], numbers: &Numbering) -> f64 {
    let largest = kangal_field::largest(flow.iter().map(|f| f.abs()));
    let off = |((f, g), p): ((&f64, &f64), &Option<u32>)| p.map_or(0.0, |_| (f - g).abs());
    let worst = flow
        .iter()
        .zip(given)
        .zip(&numbers.place)
        .map(off)
        .fold(0.0, kangal_field::larger);
    // What is given may be no number where nothing flows.
    if largest == 0.0 && worst == 0.0 {
        0.0
    } else {
        worst / largest
    }
}

/// The voltages with which every conductor has the charge asked for, where
/// one is.
fn voltages(
    model: &ElectricModel,
    capacitance: &[Vec<f64>],
    first: &[f64],
) -> Result<Vec<f64>, ElectroError> {
    let voltage = |i: usize| match model.conductors[i].drive {
        Drive::Voltage(v) => v,
        Drive::Charge(_) => 0.0,
    };
    let mut out: Vec<f64> = (0..model.conductors.len()).map(voltage).collect();
    let charged: Vec<(usize, f64)> = (model.conductors.iter().enumerate())
        .filter_map(|(i, c)| match c.drive {
            Drive::Charge(q) => Some((i, q)),
            Drive::Voltage(_) => None,
        })
        .collect();
    let rows = (charged.iter())
        .map(|(i, _)| charged.iter().map(|(j, _)| capacitance[*i][*j]).collect())
        .collect();
    let sides = (charged.iter())
        .map(|(i, q)| {
            let others: f64 = capacitance[*i].iter().zip(&out).map(|(c, v)| c * v).sum();
            q - first[*i] - others
        })
        .collect();
    let found = small::solve(rows, sides).ok_or(ElectroError::NoVoltage)?;
    for ((i, _), v) in charged.iter().zip(found) {
        out[*i] = v;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_no_number_is_left_over() {
        let numbers = Numbering::of([true, true, false].into_iter());
        let left = |flow: [f64; 3]| remainder(&flow, &[1.0, 2.0, 0.0], &numbers);
        assert_eq!(left([1.0, 2.0, 4.0]), 0.0);
        assert_eq!(left([1.0, 1.0, 4.0]), 0.25);
        for at in 0..3 {
            let mut flow = [1.0, 2.0, 4.0];
            flow[at] = f64::NAN;
            assert!(left(flow).is_nan(), "at {at}");
        }
        assert_eq!(remainder(&[0.0; 3], &[0.0; 3], &numbers), 0.0);
        let given = [0.0, f64::NAN, 0.0];
        assert!(remainder(&[0.0; 3], &given, &numbers).is_nan());
        assert!(!remainder(&[0.0; 3], &[0.0, 1.0, 0.0], &numbers).is_finite());
    }
}
