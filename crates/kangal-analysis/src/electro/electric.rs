// SPDX-License-Identifier: AGPL-3.0-or-later
//! From a case to its result: mesh, equations, what they say of the bodies.

use super::conductors::Charged;
use super::leaking;
use super::result::{electric_result, ElectricResult};
use super::space::{on_spaces, Space};
use super::{ElectricCase, Insulator, MadeOf, Stands};
use crate::field_finer::{of_forces, of_matrix, OnMesh};
use crate::finer::Followed;
use crate::{AnalysisError, Refine, Stage, Watch};
use kangal_electro::electric::{electric_mistakes, solve, ElectricModel, Permittivity};
use kangal_electro::{ElectroError, Order, SolveOptions};

pub(super) fn electro_error(e: ElectroError) -> AnalysisError {
    match e {
        ElectroError::Stopped => AnalysisError::Stopped,
        ElectroError::Solve(why) => AnalysisError::Solve(why),
        e => AnalysisError::Condition(e.to_string()),
    }
}

fn check(name: &str, i: &Insulator) -> Result<(), AnalysisError> {
    let good = |v: f64| v > 0.0 && v.is_finite();
    let all = |v: Option<[f64; 3]>| v.is_none_or(|v| v.into_iter().all(good));
    let what = if !good(i.permittivity) || !all(i.along) {
        "permittivity"
    } else if !i.strength.is_none_or(good) {
        "dielectric strength"
    } else if !all(i.resistivity) {
        "resistivity"
    } else if !(i.loss >= 0.0 && i.loss.is_finite()) {
        let text = format!("{name}: the loss tangent is below 0");
        return Err(AnalysisError::Condition(text));
    } else {
        return Ok(());
    };
    let text = format!("{name}: the {what} is not above 0");
    Err(AnalysisError::Condition(text))
}

/// The field of `case`.
pub fn compute_electric(
    case: &ElectricCase,
    watch: &mut Watch,
) -> Result<ElectricResult, AnalysisError> {
    electric(case, None, watch)
}

/// The same on finer meshes until the capacitances, or what leaks, the forces
/// and the energy stand still.
pub fn compute_electric_finer(
    case: &ElectricCase,
    refine: Refine,
    watch: &mut Watch,
) -> Result<ElectricResult, AnalysisError> {
    electric(case, Some(refine), watch)
}

fn electric(
    case: &ElectricCase,
    refine: Option<Refine>,
    watch: &mut Watch,
) -> Result<ElectricResult, AnalysisError> {
    check("the room", &case.around)?;
    for b in &case.bodies {
        if let MadeOf::Insulator(i) = &b.made_of {
            check(&b.name, i)?;
        }
    }
    case.check_stands()?;
    let bodies: Vec<_> = (case.bodies.iter())
        .map(|b| (b.name.as_str(), b.solid, &b.mesh))
        .collect();
    let mut run = |space: &Space, judging: bool, watch: &mut Watch| {
        let (result, mistakes) = on_space(case, space, judging, watch)?;
        Ok(OnMesh {
            followed: followed(&result, 2.0 * space.outside.radius),
            result,
            mistakes,
        })
    };
    let on = (bodies.as_slice(), &case.room);
    let found = on_spaces(on, case.second_order, refine, watch, &mut run)?;
    let mut out = found.result;
    out.finer = found.finer;
    Ok(out)
}

/// What has to stand still from mesh to mesh. `span`: of the room, mm.
fn followed(r: &ElectricResult, span: f64) -> Vec<Followed> {
    let still = |row: &Vec<f64>| row.iter().map(|c| [*c, 0.0]).collect();
    let pairs = match &r.leak {
        Some(l) => of_matrix(&l.admittance),
        None => of_matrix(&r.capacitance.iter().map(still).collect::<Vec<_>>()),
    };
    let forces = r.of_bodies.iter().map(|b| b.force);
    let mut out = vec![Followed::itself(r.energy)];
    out.extend(pairs);
    out.extend(of_forces(forces, r.energy, span));
    out
}

/// The field on one mesh; `judging`: also where it is wrong.
fn on_space(
    case: &ElectricCase,
    space: &Space,
    judging: bool,
    watch: &mut Watch,
) -> Result<(ElectricResult, Option<Vec<f64>>), AnalysisError> {
    let charged = Charged::of(case, space)?;
    // Inside a conductor there is no field: any value will do.
    let of_body = case.bodies.iter().map(|b| match b.made_of {
        MadeOf::Conductor => Permittivity::Same(1.0),
        MadeOf::Insulator(i) => i.tensor(),
    });
    let model = ElectricModel {
        mesh: &space.mesh,
        permittivity: std::iter::once(Permittivity::Same(case.around.permittivity))
            .chain(of_body)
            .collect(),
        conductors: charged.conductors,
        charges: charged.charges,
        outside: space.outside,
    };
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let options = SolveOptions {
        order: match case.second_order {
            true => Order::Second,
            false => Order::First,
        },
        stopped: &watch.stopped,
        ..SolveOptions::default()
    };
    let (mut out, mistakes) = match case.stands {
        Stands::AtOnce => {
            let state = solve(&model, &options).map_err(electro_error)?;
            let out = electric_result(case, space, &model.conductors, &state, None);
            (out, judging.then(|| electric_mistakes(&model, &state)))
        }
        _ => leaking::compute(case, space, model, judging, &options)?,
    };
    out.notes = space.notes.clone();
    out.floating = charged.floating;
    Ok((out, mistakes))
}
