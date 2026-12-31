// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow and Structure study (docs/design/flow-structure.md): parts that bend in the flow
//! they stand in. What it asks for and gives is `kangal_model::analysis::FLOW_STRUCTURE`.

mod asked;
mod help;
mod outcome;
mod swung;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Item, ItemId, Load as Kept, Settings, Study, Support};
use crate::analysis_bodies::{face_among, taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_state::face_of;
use crate::analysis_structure::case_of;
use crate::build::Shape;
use crate::engines::loaded::single;
use crate::engines::{on_faces, Job, OnMesh, Outcome};
use kangal_analysis::flow::{End, FlowCase, FlowTime};
use kangal_analysis::flow_structure::{over_time, steady, FlowStructure};
use kangal_analysis::structure::{self, BodyFace, Load, Structure};
use kangal_analysis::{AnalysisError, Meshed, Watch};

struct FlowStructureEngine;

fn settings(study: &Study) -> Result<Settings, AnalysisError> {
    let own = study.kind.form().map(|f| f.settings);
    own.ok_or(AnalysisError::BadInput("the settings of the flow"))
}

/// Where fluid enters and leaves, on the faces `on` finds.
fn ends(job: &Job, on: &dyn Fn(&Support) -> Option<BodyFace>) -> Vec<End> {
    let of = |l: &Item<Kept>| {
        let mut faces: Vec<BodyFace> = Vec::new();
        for f in (job.a.with_groups(&l.supports, &l.groups).iter()).filter_map(on) {
            if !faces.contains(&f) {
                faces.push(f);
            }
        }
        asked::end(&l.what, faces)
    };
    job.study.loads.iter().filter_map(of).collect()
}

/// The bodies as the engine takes them, by their numbers in the document; none for a single
/// solid.
struct Bodies<'a> {
    structure: &'a Structure<'a>,
    meshed: &'a [&'a Meshed],
    ids: &'a [ItemId],
}

fn computed(
    job: &Job,
    on: &Bodies,
    loads: Vec<Load>,
    ends: Vec<End>,
    watch: &mut Watch,
) -> Outcome {
    let s = settings(job.study)?;
    // Openings load nothing by themselves.
    let idle = |l: &Load| matches!(l, Load::Gravity { pull } if pull.length() == 0.0);
    let loads: Vec<Load> = loads.into_iter().filter(|l| !idle(l)).collect();
    structure::check_structure(on.structure, &loads)?;
    let solids = on.structure.bodies.iter().map(|b| b.solid).collect();
    let flow: FlowCase = asked::case(&s, solids, ends)?;
    let case = FlowStructure {
        flow,
        structure: on.structure,
        meshed: on.meshed.to_vec(),
        loads,
        rounds: s.count("rounds"),
    };
    let mut out = if s.is_on("over_time") {
        let time = FlowTime {
            runs: s.get("time"),
            steps: s.count("steps"),
            kept: s.count("kept"),
            from_rest: false,
            ..FlowTime::USUAL
        };
        let found = over_time(&case, time, watch)?;
        swung::computed(found, job, on.ids)
    } else {
        let found = outcome::Found {
            density: case.flow.fluid.density,
            bent: steady(&case, watch)?,
        };
        found.computed(&s, job, on.ids)
    };
    out.fields = on_faces(out.fields, on.meshed);
    Ok(out)
}

impl OnMesh for FlowStructureEngine {
    /// A round is a flow with the bodies in it, or a step in time.
    fn stages(&self, study: &Study) -> usize {
        settings(study).map_or(1, |s| match s.is_on("over_time") {
            true => 1 + s.count("steps"),
            false => s.count("rounds"),
        })
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let (structure, loads) = single(job, job.study, solid)?;
        let face = |s: &Support| face_of(solid, s).map(|face| BodyFace { body: 0, face });
        let on = Bodies {
            structure: &structure,
            meshed: &[meshed],
            ids: &[],
        };
        computed(job, &on, loads, ends(job, &face), watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let taken = taking(job.a, job.source);
        let case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let meshed: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let face = |s: &Support| face_among(&taken, s).map(|(body, face)| BodyFace { body, face });
        let on = Bodies {
            structure: &case.structure,
            meshed: &meshed,
            ids: &case.bodies,
        };
        computed(job, &on, case.loads, ends(job, &face), watch)
    }
}
