// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frame study (docs/design/frame-case.md): each body as a beam along its line,
//! joined where the analysis bonds them. What it asks for and gives is
//! `kangal_model::analysis::FRAME`. The bars of a Frame feature are known from node to
//! node, with their joints (`given.rs`).

mod bodies;
mod each;
mod given;
mod ground;
mod outcome;
mod pressed;
mod waves;
mod window;

pub(super) use window::WINDOW;

use super::conditions::{welds, OnEach};
use super::sought::{check, settings, Seeks};
use crate::analysis::{bends_far, Item, Load, Study, END_HINGE, FRAME, GROUND};
use crate::engines::{elastic, BodyOf, Job, OnBodies, Outcome};
use kangal_analysis::thin::bars::{
    compute_bars, compute_bars_buckling, compute_bars_far, compute_bars_modes, Asked, BarPart,
    BarShape, FlatEnds, WaveNow,
};
use kangal_analysis::{AnalysisError, Stage, Watch};

struct FrameEngine;

/// Every bar with what holds and loads it.
fn parts<'a>(
    job: &'a Job<'a>,
    bodies: &'a [BodyOf<'a>],
    shapes: &'a [BarShape],
    seeks: Seeks,
) -> Result<Vec<BarPart<'a>>, AnalysisError> {
    let on = OnEach::new(job, bodies);
    let held = on.restraints()?;
    let hinges = bodies::hinges(&on, bodies.len())?;
    let loads = match seeks {
        Seeks::Frequencies(_) => vec![Vec::new(); bodies.len()],
        _ => on.loads(|n, faces| Ok(shapes[n].area_of(faces)))?,
    };
    let conditions = held.into_iter().zip(loads).zip(hinges);
    let each = bodies.iter().zip(shapes).zip(conditions);
    each.map(|((body, shape), ((restraints, loads), hinges))| {
        let own = body.material.as_deref();
        let own = own.ok_or(AnalysisError::BadInput("the material"))?;
        Ok(BarPart {
            name: body.name,
            solid: &body.solid.solid,
            shape,
            material: elastic(own),
            density: own.density,
            restraints,
            loads,
            hinges,
            waves: Vec::new(),
        })
    })
    .collect()
}

impl OnBodies for FrameEngine {
    /// The sections, the equations and, for stresses, those.
    fn stages(&self, study: &Study) -> usize {
        match study.kind.form().map(|f| Seeks::of(&f.settings)) {
            Some(Seeks::Stresses) => 3,
            _ => 2,
        }
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let asked = settings(job, &FRAME)?;
        let seeks = Seeks::of(&asked);
        let grounds = ground::grounds(job, bodies)?;
        // What stands in the ground is held by it.
        if grounds.is_empty() || !job.study.restraints.is_empty() {
            check(job, seeks)?;
        }
        let loads_nothing =
            |l: &Item<Load>| l.what.is_form(GROUND.id) || l.what.is_form(END_HINGE.id);
        if !matches!(seeks, Seeks::Frequencies(_)) && job.study.loads.iter().all(loads_nothing) {
            return Err(AnalysisError::Condition(
                "nothing loads the part: add a load".into(),
            ));
        }
        let ropes = each::ropes(job, bodies);
        let is_far = bends_far(&asked);
        if !is_far && ropes.iter().any(Option::is_some) {
            return Err(AnalysisError::Condition(
                "a rope pulls by its sag, which only stresses with Bends Far follow: switch it on \
                 or take the rope as a bar"
                    .into(),
            ));
        }
        let mut welds = welds(job);
        let flat = match asked.chosen("flat_ends") {
            "nowhere" => FlatEnds::Nowhere,
            "all" => FlatEnds::All,
            _ => FlatEnds::Clamped,
        };
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let shapes = bodies::shapes(job, bodies, watch)?;
        welds.extend(given::joints(job.source, bodies, &shapes));
        let mut parts = parts(job, bodies, &shapes, seeks)?;
        let waves = match seeks {
            Seeks::Frequencies(_) => Vec::new(),
            _ => waves::settled(job, &parts)?,
        };
        let said: Vec<String> = waves.iter().map(WaveNow::told).collect();
        for part in &mut parts {
            part.waves.clone_from(&waves);
        }
        let how = Asked {
            flat,
            pipes: ground::pipes(&asked),
            ground: grounds,
        };
        let found = outcome::Found {
            job,
            bodies,
            shapes: &shapes,
        };
        Ok(match seeks {
            Seeks::Stresses if is_far => {
                let step = asked.get("far_step");
                let mut r = compute_bars_far(&parts, &welds, how, &ropes, step, watch)?;
                r.last.notes.extend(said);
                found.far(r)
            }
            Seeks::Stresses => {
                let mut r = compute_bars(&parts, &welds, how, watch)?;
                r.notes.extend(said);
                r.notes.extend(pressed::told(bodies, &shapes, &r.bars));
                found.stresses(r)
            }
            Seeks::Frequencies(count) => {
                found.modes(compute_bars_modes(&parts, &welds, how, count, watch)?)
            }
            Seeks::Factors(count) => {
                let mut r = compute_bars_buckling(&parts, &welds, how, count, watch)?;
                r.notes.extend(said);
                found.factors(r, count)
            }
        })
    }
}
