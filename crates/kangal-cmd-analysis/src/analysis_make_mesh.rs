// SPDX-License-Identifier: AGPL-3.0-or-later
//! Makes the mesh of a study without computing it, kept for Compute and
//! looked at in Mesh Quality (docs/design/analysis-options.md, "Mesh"); with
//! several bodies those of all or of one (docs/design/analysis-bodies.md).

use crate::analysis::{Analysis, ItemId, Study};
use crate::analysis_bodies::{is_structure, mesh_with_groups};
use crate::analysis_body_meshes::{plan, BodyMeshes, Kept};
use crate::analysis_case::mesh_spec_of;
use crate::analysis_source::Source;
use crate::analysis_state::mesh_stamp;
use crate::command::Cx;
use crate::doc::FeatureId;
use crate::i18n::tr;
use crate::options::computing::threads;
use crate::progress;
use crate::told_before::single;
use crate::worked_out;
use kangal_analysis::{AnalysisError, Meshed, Watch};
use std::sync::Arc;

/// Why there is no mesh, and of which body when there are several.
pub(crate) struct NoMesh {
    pub body: Option<FeatureId>,
    pub why: AnalysisError,
}

impl From<AnalysisError> for NoMesh {
    fn from(why: AnalysisError) -> NoMesh {
        NoMesh { body: None, why }
    }
}

const GONE: AnalysisError = AnalysisError::BadInput("the part");

/// Makes the mesh of `study`, of several bodies those that are missing, or
/// that of the body `only`. A long operation, as computing is.
pub(crate) fn make_mesh(cx: &mut Cx, study: ItemId, only: Option<ItemId>) -> Result<(), NoMesh> {
    let a = cx.doc.analysis().ok_or(GONE)?;
    let study = a.study(study).ok_or(GONE)?;
    let source = cx.analysis.source.as_ref().ok_or(GONE)?;
    let line = tr(cx.options.language, "ana_stage_mesh");
    let mut index = 0;
    let mut watch = Watch {
        stage: &mut |_| {
            index += 1;
            progress::feature(index - 1, line)
        },
        stopped: progress::cancelled,
    };
    let name = &cx.doc.state.name;
    let mut made: Vec<(String, Arc<Meshed>)> = Vec::new();
    let done = if is_structure(a) {
        let kept = &cx.analysis.body_meshes;
        let (now, done) = of_bodies(a, study, source, kept, only, name, &mut watch);
        let new = now.iter().filter(|(stamp, _)| !kept.contains_key(*stamp));
        made.extend(new.map(|(stamp, mesh)| (stamp.clone(), mesh.clone())));
        cx.analysis.body_meshes = now;
        done
    } else {
        progress::begin_work(name, "progress_work", Some(1));
        let one = of_solid(a, study, source, &mut watch);
        one.map(|(stamp, mesh)| {
            made.push((stamp.clone(), mesh.clone()));
            cx.analysis.mesh = Some((stamp, mesh));
        })
        .map_err(NoMesh::from)
    };
    // The next one is foretold from it.
    let took: Vec<(usize, f64)> = (made.iter())
        .map(|(stamp, mesh)| {
            let about = foreseen(a, study, source, stamp);
            (about.unwrap_or(mesh.elements()), mesh.seconds())
        })
        .collect();
    let mut list = cx.runs.list();
    for (elements, seconds) in took {
        (list.past).add_mesh(&source.link.id, elements, threads(), seconds);
    }
    drop(list);
    if matches!(&done, Err(e) if e.why == AnalysisError::Stopped) {
        progress::stopped_inside();
    }
    done
}

/// About how many elements the mesh with `stamp` was to have.
///
/// Decision: the time is kept for each element foreseen and not for each made.
/// The next one is asked for with an estimate too, and a part with thin blades
/// gets more than twice as many as that says, every time.
fn foreseen(a: &Analysis, study: &Study, source: &Source, stamp: &str) -> Option<usize> {
    if is_structure(a) {
        let plan = plan(a, study, source).ok()?;
        return plan.iter().find(|p| p.stamp == stamp)?.elements();
    }
    let (solid, spec) = single(a, study, source)?;
    worked_out::elements(solid, &spec)
}

fn of_solid(
    a: &Analysis,
    study: &Study,
    source: &Source,
    watch: &mut Watch,
) -> Result<(String, Arc<Meshed>), AnalysisError> {
    let solid = source.solid(a.mesh_of(study).body).ok_or(GONE)?;
    let mesh = mesh_with_groups(a, a.mesh_of(study));
    let spec = mesh_spec_of(a, study, &mesh, solid, source);
    let mesh = kangal_analysis::mesh(&solid.solid, &spec, watch)?;
    Ok((mesh_stamp(a, study, source), Arc::new(mesh)))
}

/// The meshes to keep from now on, also when one of them failed.
fn of_bodies(
    a: &Analysis,
    study: &Study,
    source: &Source,
    kept: &Kept,
    only: Option<ItemId>,
    name: &str,
    watch: &mut Watch,
) -> (Kept, Result<(), NoMesh>) {
    let mut meshes = BodyMeshes::new(a, source, kept);
    let lacking = meshes.lacking(a, std::iter::once(study));
    let count = if only.is_some() { 1 } else { lacking };
    progress::begin_work(name, "progress_work", Some(count));
    let made = meshes.make(a, study, only, watch).map(drop);
    let body = meshes.failed(a, study).map(|p| p.shown);
    let done = made.map_err(|why| NoMesh { body, why });
    (meshes.kept(), done)
}
