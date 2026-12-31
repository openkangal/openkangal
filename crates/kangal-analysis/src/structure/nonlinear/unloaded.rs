// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shape bodies must have before they are loaded, so that the loads bring
//! them into the drawn one (docs/design/nonlinear.md, "The shape before the
//! load"). In rounds: the whole study is run from a guessed shape, and what it
//! misses the drawn one by is put on the guess (M. Bols and others 2013). Every
//! law, contact and stage holds as in any run, and the last run is the proof.

use super::{
    check_nonlinear, check_start_shape, compute_nonlinear_on, Ending, Nonlinear, NonlinearResult,
    Progress,
};
use crate::structure::{Load, Structure};
use crate::{AnalysisError, Meshed, Watch};
use glam::DVec3;

/// When the shape is good enough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    /// No node ends further than this from its drawn place, mm; 0: a ten
    /// thousandth of the size.
    pub tolerance: f64,
    /// So many runs at most for each way of trying.
    pub rounds: usize,
}

impl Default for Drawn {
    fn default() -> Drawn {
        Drawn {
            tolerance: 0.0,
            rounds: 15,
        }
    }
}

/// The shape before the load.
#[derive(Clone, Debug)]
pub struct FreeShape {
    /// The run from it into the drawn shape. The nodes of its fields are the
    /// drawn ones; the displacements count from the free shape.
    pub result: NonlinearResult,
    /// How far each node of all bodies is from its drawn place, free of load.
    pub away: Vec<DVec3>,
    /// What each run of the last way of trying missed the drawn shape by, mm.
    pub misses: Vec<f64>,
}

impl FreeShape {
    /// What the shape misses the drawn one by after the loads.
    pub fn miss(&self) -> f64 {
        self.misses.last().copied().unwrap_or(0.0)
    }
}

/// A ten thousandth of the size is no miss.
const CLOSE: f64 = 1e-4;
/// Parts of the loads are answered less closely.
const LOOSER: f64 = 10.0;
/// So many rounds in a row that make it worse end a way of trying.
const WORSE: usize = 2;
/// How it is tried, one after the other: the parts of the loads, and how much
/// of a miss is put on the guess.
const WAYS: [(&[f64], f64); 3] = [(&[1.0], 1.0), (&[1.0], 0.5), (&[0.25, 0.5, 1.0], 0.5)];

fn refuse(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// The largest length in `all`; no number when one is none.
fn largest(all: &[DVec3]) -> f64 {
    let lengths = all.iter().map(|d| d.length());
    lengths.fold(0.0, kangal_field::larger)
}

/// The diagonal of the box around the meshes.
fn size(meshed: &[&Meshed]) -> f64 {
    let mut all = meshed.iter().flat_map(|m| m.places());
    let first = all.next().unwrap_or_default();
    let (lo, hi) = all.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
    lo.distance(hi)
}

/// `how` with its loads and given motions at `part` of their size.
fn scaled(how: &Nonlinear, loads: usize, part: f64) -> Nonlinear {
    let mut out = how.clone();
    if out.stages.is_empty() {
        out.stages = vec![super::Stage::all("Loading", loads, 1.0)];
    }
    for s in &mut out.stages {
        s.loads.iter_mut().for_each(|f| *f *= part);
        s.moved *= part;
    }
    out
}

/// Looks for the free shape on the meshes of the drawn bodies.
///
/// `how` holds the study from the free shape to the drawn one, which is what
/// its last stage ends in; it begins at no other shape or state.
pub fn compute_free_shape_on(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: &[Load],
    (how, drawn): (&Nonlinear, &Drawn),
    watch: &mut Watch,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<FreeShape, AnalysisError> {
    check_nonlinear(structure, loads, how)?;
    check_start_shape(meshed, how)?;
    let sound = drawn.tolerance.is_finite() && drawn.tolerance >= 0.0 && drawn.rounds > 0;
    let own = how.start_shape.is_empty() && how.from.is_none();
    let looks = how.stages.iter().any(|s| s.follow.is_some());
    if !sound || !own || looks {
        return Err(AnalysisError::BadInput("the way back to the free shape"));
    }
    if !how.present.is_empty() {
        return Err(refuse(
            "the shape before the load is looked for only when all bodies are there all the time",
        ));
    }
    let tolerance = match drawn.tolerance > 0.0 {
        true => drawn.tolerance,
        false => CLOSE * size(meshed),
    };
    let nodes: usize = meshed.iter().map(|m| m.mesh.nodes.len()).sum();
    let mut run = |away: &[DVec3], part: f64| {
        let mut own = scaled(how, loads.len(), part);
        own.start_shape = away.to_vec();
        compute_nonlinear_on(structure, meshed, loads, &own, &mut *watch, &mut *progress)
    };
    let mut why = String::new();
    for (parts, take) in WAYS {
        let mut away = vec![DVec3::ZERO; nodes];
        let mut last = None;
        for &part in parts {
            let close = if part < 1.0 { LOOSER } else { 1.0 } * tolerance;
            let of = |away: &[DVec3]| run(away, part);
            match rounds(of, away, take, (close, drawn.rounds))? {
                Ok(found) => {
                    away = found.away.clone();
                    last = Some(found);
                }
                Err(gone) => {
                    why = gone;
                    last = None;
                    break;
                }
            }
        }
        if let Some(found) = last {
            return Ok(found);
        }
    }
    Err(refuse(format!(
        "no shape was found that the loads bring into the drawn one: {why}"
    )))
}

/// Puts what a run misses on the guess, until it is `close`. In words why it
/// does not come there.
fn rounds(
    mut run: impl FnMut(&[DVec3]) -> Result<NonlinearResult, AnalysisError>,
    mut away: Vec<DVec3>,
    take: f64,
    (close, most): (f64, usize),
) -> Result<Result<FreeShape, String>, AnalysisError> {
    let mut misses: Vec<f64> = Vec::new();
    let mut worse = 0;
    for _ in 0..most {
        let result = match run(&away) {
            Ok(r) => r,
            // A guess that turns elements over, for example.
            Err(AnalysisError::Condition(why)) if !misses.is_empty() => return Ok(Err(why)),
            Err(e) => return Err(e),
        };
        match &result.ending {
            Ending::Complete => {}
            Ending::Stopped => return Err(AnalysisError::Stopped),
            Ending::Limit(limit) => return Ok(Err(limit.to_string())),
        }
        let step = result.steps.last();
        let step = step.ok_or(AnalysisError::BadInput("the way of the loads"))?;
        // The drawn place less where the node ends.
        let moved = &step.field.displacement;
        let off: Vec<DVec3> = away.iter().zip(moved).map(|(a, u)| -(*a + *u)).collect();
        let miss = largest(&off);
        if !miss.is_finite() {
            return Ok(Err("a run gave no numbers".into()));
        }
        worse = match misses.last() {
            Some(before) if miss > *before => worse + 1,
            _ => 0,
        };
        misses.push(miss);
        if miss <= close {
            return Ok(Ok(FreeShape {
                result,
                away,
                misses,
            }));
        }
        if worse >= WORSE {
            break;
        }
        away.iter_mut().zip(&off).for_each(|(a, d)| *a += take * *d);
    }
    let least = misses.iter().copied().fold(f64::INFINITY, f64::min);
    Ok(Err(format!(
        "after {} rounds the nearest still missed it by {least:.3e} mm where {close:.3e} mm were \
         asked for; near the load it buckles at, and where it yields far, there may be none",
        misses.len()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts grow to the whole load, which the last run has.
    #[test]
    fn every_way_ends_with_the_whole_load() {
        for (parts, take) in WAYS {
            assert_eq!(parts.last(), Some(&1.0));
            assert!(parts.windows(2).all(|w| w[1] > w[0]) && take > 0.0);
        }
    }

    #[test]
    fn a_part_of_the_loads_is_that_of_every_stage() {
        let how = Nonlinear {
            stages: vec![super::super::Stage::all("Up", 2, 3.0)],
            ..Nonlinear::default()
        };
        let own = scaled(&how, 2, 0.5);
        assert_eq!((own.stages[0].loads[1], own.stages[0].moved), (1.5, 1.5));
        assert_eq!(
            scaled(&Nonlinear::default(), 1, 0.25).stages[0].loads,
            [0.25]
        );
    }
}
