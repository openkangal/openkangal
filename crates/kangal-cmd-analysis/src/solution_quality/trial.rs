// SPDX-License-Identifier: AGPL-3.0-or-later
//! Is this peak real? The study is computed again on two meshes made finer
//! only around a place, and the three stresses there are judged
//! (docs/design/solution-quality.md, "Is this peak real?"). The document
//! keeps its own mesh and solution.

use super::peaks::Stretch;
use crate::analysis::{
    Analysis, HighPlace, Item, ItemId, LocalSize, PeakTrial, Region, SolvedBody, Tried,
};
use crate::analysis_fields::Fields;
use crate::analysis_run::apart;
use crate::command::Cx;
use glam::DVec3;
use kangal_analysis::{judge_peak, Peak};

/// Each mesh has elements this part as large as the one before.
const FINER: f64 = 0.5;
/// How often, and how far around the place, in elements of the first mesh.
const TIMES: i32 = 2;
const REACH: f64 = 3.0;

/// The studies whose meshes `study` stands on: itself, or those it adds up.
fn meshing(a: &Analysis, study: ItemId) -> Vec<ItemId> {
    let Some(own) = a.study(study) else {
        return Vec::new();
    };
    if own.needs_bodies() {
        return vec![study];
    }
    // A checked document has no circle.
    let from = own.inputs.iter();
    from.flat_map(|i| meshing(a, i.from)).collect()
}

/// Adds a ball of elements of `size` around `at` to the mesh of `study`; one
/// that adds others up stands on theirs.
pub(crate) fn add_ball(
    a: &mut Analysis,
    study: ItemId,
    at: DVec3,
    radius: f64,
    size: f64,
) -> Option<()> {
    let mut meshes: Vec<ItemId> = meshing(a, study)
        .into_iter()
        .filter_map(|s| Some(a.study(s)?.mesh))
        .collect();
    meshes.sort_unstable();
    meshes.dedup();
    let what = LocalSize {
        region: Some(Region::Ball {
            center: at.to_array(),
            radius,
        }),
        ..LocalSize::of(size)
    };
    for mesh in &meshes {
        let (id, name) = a.name_new(what.base());
        a.mesh_mut(*mesh)?.local_sizes.push(Item {
            id,
            name,
            supports: Vec::new(),
            groups: Vec::new(),
            what,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
    }
    (!meshes.is_empty()).then_some(())
}

/// Computes `study` of the open analysis on finer meshes around `place`;
/// `fields` are those it has. The text key of why it cannot be told.
pub(crate) fn try_place(
    cx: &Cx,
    study: ItemId,
    place: &HighPlace,
    fields: &Fields,
) -> Result<PeakTrial, &'static str> {
    const FAILED: &str = "err_ana_peak_failed";
    let a = cx.doc.analysis().ok_or("err_ana_only")?;
    let at = DVec3::from(place.at);
    let known = a.study(study).and_then(|s| s.solution.as_ref());
    let bodies = &known.ok_or(FAILED)?.bodies;
    let own = Stretch::of(fields, bodies, place.body).ok_or(FAILED)?;
    let first = own.size_at(fields, at).filter(|h| *h > 0.0);
    let first = first.ok_or(FAILED)?;
    // The same stretch of the part on every mesh.
    let read = |fields: &Fields, bodies: &[SolvedBody]| {
        let own = Stretch::of(fields, bodies, place.body)?;
        let size = own.size_at(fields, at)?;
        let value = own.largest_near(fields, at, first)?;
        (size.is_finite() && value.is_finite()).then_some([size, value])
    };
    let mut next = a.clone();
    // The meshes a refinement went through are not made again: then the
    // first one is made here too, so that all three differ at the place only.
    let mut refined = false;
    for id in meshing(a, study) {
        let own = next.study_mut(id).and_then(|s| s.refine.take());
        refined |= own.is_some();
    }
    let mut meshes = Vec::new();
    if !refined {
        meshes.push(read(fields, bodies).ok_or(FAILED)?);
    }
    for k in i32::from(!refined)..=TIMES {
        // Each ball lies within the one before.
        let radius = REACH * first * 0.75f64.powi(k);
        add_ball(&mut next, study, at, radius, first * FINER.powi(k)).ok_or(FAILED)?;
        let (solution, found) = apart(cx, &next, study)?;
        meshes.push(read(&found, &solution.bodies).ok_or(FAILED)?);
    }
    let found = match judge_peak(&meshes, place.false_by.is_some()) {
        Peak::Settled { value, band } => Tried::Settled { value, band },
        Peak::Changing => Tried::Changing,
        Peak::Endless => Tried::Endless,
        Peak::Unknown => Tried::Unknown,
    };
    Ok(PeakTrial { meshes, found })
}
