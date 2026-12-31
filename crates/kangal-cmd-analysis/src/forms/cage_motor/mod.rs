// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cage Motor study (docs/design/machines.md, "Cage motors"): what the
//! settings, the materials and the loads say, as a case of
//! `kangal_analysis::machine::compute_cage`. What it asks for and gives is
//! `kangal_model::analysis::CAGE_MOTOR`.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::machine::asked::{axis_of, turns_of, Read};
use super::room::on_bodies;
use crate::analysis::{Load, Settings, Study, CAGE_MOTOR};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use kangal_analysis::machine::{compute_cage, Asked, CageCase, CopperOf, Magnetised};
use kangal_analysis::{AnalysisError, Watch};

struct CageEngine;

/// What the sentences need beside the case.
struct Told {
    by_name: Option<String>,
    is_without_loss: bool,
    stacked: f64,
}

fn case<'a>(
    job: &Job,
    all: &'a [BodyOf<'a>],
    s: &Settings,
) -> Result<(CageCase<'a>, Told), AnalysisError> {
    let some = |id: &str| Some(s.get(id)).filter(|v| *v > 0.0);
    let stacked = s.get("stacked");
    let mut read = Read::of(all, job.kelvin(), stacked)?;
    for l in &job.study.loads {
        let Load::Form(f) = &l.what else { continue };
        if f.of.id != CAGE_MOTOR.loads[0].id {
            continue;
        }
        let turns = turns_of(&f.settings);
        for on in on_bodies(job, all, &job.a.with_groups(&l.supports, &l.groups)) {
            let own = &mut read.bodies[on.body];
            if own.turns.is_some_and(|t| t != turns) {
                return Err(AnalysisError::Condition(format!(
                    "{}: {} has a phase already",
                    l.name, own.name
                )));
            }
            own.turns = Some(turns);
        }
    }
    let sheets = read.sheets(s)?;
    let named = some("loss").is_none() && sheets.is_some();
    let told = Told {
        by_name: read.by_name.map(|n| n.0).filter(|_| named),
        is_without_loss: s.is_on("iron_heat") && sheets.is_none(),
        stacked,
    };
    let case = CageCase {
        bodies: read.bodies,
        axis: axis_of(s),
        off_middle: s.get("off"),
        asked: Asked {
            pairs: s.count("pairs") as usize,
            drawn: s.count("drawn") as usize,
            magnetised: Magnetised::default(),
            span: Some(s.count("span") as usize).filter(|n| *n > 0),
            two_layers: s.chosen("layers") != "one",
            in_slot: s.get("in_slot"),
            size: some("size"),
            off: 0.0,
            whole: false,
        },
        long: some("long"),
        copper: CopperOf {
            filled: s.get("filled"),
            around_end: some("end"),
            paths: s.count("paths") as usize,
        },
        sheets,
        is_inside: s.chosen("place") != "outside",
        ring: s.get("ring"),
        ring_radius: some("ring_radius"),
        voltage: s.get("voltage"),
        is_delta: s.chosen("joined") == "delta",
        hertz: s.get("frequency"),
        speed: s.get("speed"),
        pictures: 12,
    };
    Ok((case, told))
}

impl OnBodies for CageEngine {
    fn stages(&self, _study: &Study) -> usize {
        // The mesh, the slips and the end.
        3
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let own = job.study.kind.form().filter(|f| f.of.id == CAGE_MOTOR.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the motor"))?;
        let (case, told) = case(job, bodies, &own.settings)?;
        let found = compute_cage(&case, watch)?;
        Ok(outcome::computed(found, &case, &told))
    }
}
