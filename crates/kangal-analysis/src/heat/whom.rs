// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who warms whom (docs/design/cooling-items.md): how much warmer each heat of
//! a steady state makes the warm places of a structure, for each W of it.
//!
//! Each heat in turn is made a little larger and the state computed again. So
//! the answer holds for the state as it is, also where films and materials
//! follow the temperature; one more state without any of these heats and one
//! with half of each tell whether it holds away from it too.

use super::compute::compute_heat_on;
use super::input::{HeatCondition, HeatSource, HeatStructure};
use super::result::HeatResult;
use crate::structure::BodyFace;
use crate::supports::set;
use crate::{AnalysisError, Meshed, Watch};
use kangal_heat::{Amount, FaceAction, Strength};

/// A heat is made larger by this part of all heats together.
const MORE: f64 = 0.02;
/// Temperatures away from the state go astray by less than this part of the
/// largest rise: all grows evenly with the heat.
const EVEN: f64 = 1e-3;

/// Which heat of a [`HeatStructure`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeatOf {
    /// Its number among the sources.
    Source(usize),
    /// Its number among the conditions.
    Condition(usize),
}

#[derive(Clone, Debug)]
pub struct WarmedBy {
    /// The state as it is.
    pub state: HeatResult,
    /// What heats: made in bodies or given through faces.
    pub heats: Vec<HeatOf>,
    /// mW of each.
    pub power: Vec<f64>,
    /// The number of the warmest node of each body, then of the place each heat
    /// enters.
    pub places: Vec<usize>,
    /// K for each mW: by place, then by heat.
    pub by: Vec<Vec<f64>>,
    /// K at the places without any of the heats.
    pub without: Vec<f64>,
    /// Does it hold for other heats too?
    pub is_even: bool,
}

/// The heats of `structure` that are given as such.
fn heats(structure: &HeatStructure) -> Vec<HeatOf> {
    let made = 0..structure.sources.len();
    let through = structure.conditions.iter().enumerate();
    let through =
        through.filter(|(_, c)| matches!(c.action, FaceAction::Flow(_) | FaceAction::Flux(_)));
    let through = through.map(|(i, _)| HeatOf::Condition(i));
    made.map(HeatOf::Source).chain(through).collect()
}

/// `structure` with `more` mW beside heat `of`, at the same places.
fn with_more<'a>(structure: &HeatStructure<'a>, of: HeatOf, more: f64) -> HeatStructure<'a> {
    let mut out = structure.clone();
    match of {
        HeatOf::Source(i) => {
            let bodies = out.sources[i].bodies.clone();
            out.sources.push(HeatSource {
                name: out.sources[i].name.clone(),
                bodies,
                strength: Strength::Total(Amount::Constant(more)),
            });
        }
        HeatOf::Condition(i) => {
            let new = out.conditions.len();
            // On thin layers it enters where the other does.
            for coat in &mut out.coats {
                if coat.conditions.contains(&i) {
                    coat.conditions.push(new);
                }
            }
            out.conditions.push(HeatCondition {
                name: out.conditions[i].name.clone(),
                faces: out.conditions[i].faces.clone(),
                action: FaceAction::Flow(Amount::Constant(more)),
            });
        }
    }
    out
}

/// `structure` without any of `heats`.
fn cold<'a>(structure: &HeatStructure<'a>, heats: &[HeatOf]) -> HeatStructure<'a> {
    let mut out = structure.clone();
    out.sources.clear();
    for of in heats {
        if let HeatOf::Condition(i) = of {
            out.conditions[*i].action = FaceAction::Flow(Amount::Constant(0.0));
        }
    }
    out
}

/// The nodes of `faces` in the field of all bodies.
fn nodes_on(meshed: &[&Meshed], state: &HeatResult, faces: &[BodyFace]) -> Option<Vec<usize>> {
    let mut out = Vec::new();
    for f in faces {
        let mesh = &meshed.get(f.body)?.mesh;
        let from = state.bodies.get(f.body)?.nodes.start;
        for &(element, side) in mesh.side_sets.get(&set(f.face))? {
            let (ty, conn) = mesh.find_element(element as usize)?;
            let own = ty.faces().get(side as usize)?.iter();
            out.extend(own.map(|i| from + conn[*i] as usize));
        }
    }
    Some(out)
}

fn warmest(state: &HeatResult, nodes: impl Iterator<Item = usize>) -> Option<usize> {
    nodes.max_by(|a, b| state.temperature[*a].total_cmp(&state.temperature[*b]))
}

/// The warmest place of each body, then of where each heat enters.
fn places(
    structure: &HeatStructure,
    meshed: &[&Meshed],
    state: &HeatResult,
    heats: &[HeatOf],
) -> Option<Vec<usize>> {
    let of_body = |b: usize| warmest(state, state.bodies.get(b)?.nodes.clone());
    let mut out: Vec<usize> = (0..state.bodies.len())
        .map(of_body)
        .collect::<Option<_>>()?;
    for heat in heats {
        out.push(match heat {
            HeatOf::Source(i) => {
                let on = &structure.sources[*i].bodies;
                let all: Vec<usize> = match on.is_empty() {
                    true => (0..state.bodies.len()).collect(),
                    false => on.clone(),
                };
                warmest(state, all.into_iter().filter_map(of_body))?
            }
            HeatOf::Condition(i) => {
                let own = nodes_on(meshed, state, &structure.conditions[*i].faces)?;
                warmest(state, own.into_iter())?
            }
        });
    }
    Some(out)
}

/// The steady state of `structure` and what each of its heats does to it: one
/// computation for each, and three more. Heats that are regulated are refused.
pub fn who_warms_whom(
    structure: &HeatStructure,
    meshed: &[&Meshed],
    watch: &mut Watch,
) -> Result<WarmedBy, AnalysisError> {
    if let Some(s) = structure.switches.first() {
        return Err(AnalysisError::Condition(format!(
            "{} is regulated: what another heat adds it takes away again, so no share of it can \
             be told; give it the power it has then",
            s.name
        )));
    }
    let heats = heats(structure);
    if heats.is_empty() {
        return Err(AnalysisError::Condition(
            "nothing in it heats: add a heat source or a heat flow".into(),
        ));
    }
    let state = compute_heat_on(structure, meshed, watch)?;
    let power: Vec<f64> = (heats.iter())
        .map(|of| match of {
            HeatOf::Source(i) => state.flows.sources[*i],
            HeatOf::Condition(i) => state.flows.conditions[*i],
        })
        .collect();
    let all: f64 = power.iter().map(|p| p.abs()).sum();
    // 1 W where nothing heats yet.
    let more = match all > 0.0 {
        true => MORE * all,
        false => 1e3,
    };
    let places = places(structure, meshed, &state, &heats);
    let places = places.ok_or(AnalysisError::BadInput("the faces of a heat"))?;
    let mut by = vec![Vec::with_capacity(heats.len()); places.len()];
    for of in &heats {
        let next = compute_heat_on(&with_more(structure, *of, more), meshed, watch)?;
        for (row, at) in by.iter_mut().zip(&places) {
            row.push((next.temperature[*at] - state.temperature[*at]) / more);
        }
    }
    let rest = compute_heat_on(&cold(structure, &heats), meshed, watch)?;
    let without: Vec<f64> = places.iter().map(|at| rest.temperature[*at]).collect();
    // Three states can lie on one line by chance, as where a film no longer grows beyond the end
    // of its curve: the one in the middle tells it.
    let halved = (heats.iter().zip(&power))
        .fold(structure.clone(), |s, (of, p)| with_more(&s, *of, -0.5 * p));
    let halved = compute_heat_on(&halved, meshed, watch)?;
    let (mut astray, mut rise) = (0.0f64, 0.0f64);
    for ((at, row), cold) in places.iter().zip(&by).zip(&without) {
        let warms: f64 = row.iter().zip(&power).map(|(w, p)| w * p).sum();
        astray = kangal_field::larger(astray, (cold + warms - state.temperature[*at]).abs());
        let middle = cold + 0.5 * warms - halved.temperature[*at];
        astray = kangal_field::larger(astray, middle.abs());
        rise = kangal_field::larger(rise, (state.temperature[*at] - cold).abs());
    }
    Ok(WarmedBy {
        state,
        heats,
        power,
        places,
        by,
        without,
        is_even: astray <= EVEN * rise,
    })
}
