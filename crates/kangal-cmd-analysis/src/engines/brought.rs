// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results of other analyses as loads of a static or nonlinear case
//! (docs/design/design-loop.md, "Results that travel").

use super::temperatures::free_strain;
use super::Job;
use crate::analysis_brought::{Brought, Travels};
use crate::commands::study_feeds::ROOM;
use crate::material::Material;
use crate::progress;
use kangal_analysis::structure::{Load, Pressed};
use kangal_analysis::{heat, AnalysisError, Meshed};
use std::borrow::Cow;
use std::sync::Arc;

/// Is there something among `loads` a study of this job is given from
/// elsewhere? Added to `out` for bodies of `materials` on the meshes `on`.
pub(super) fn add(
    job: &Job,
    on: &[&Meshed],
    materials: &[Cow<Material>],
    out: &mut Vec<Load>,
) -> Result<(), AnalysisError> {
    let warm = |b: &&Brought| b.what == Travels::Temperature;
    if job.is_by_place() && job.brought.iter().any(warm) {
        return Err(AnalysisError::Condition(
            "its temperatures come from a study beside it and from another analysis: take one \
             of them"
                .into(),
        ));
    }
    for b in &job.brought {
        let load = match b.what {
            Travels::Temperature => warmed(b, on, materials),
            Travels::Pressure => Ok(pressed(b)),
        };
        out.push(load.map_err(|e| of(b, e))?);
    }
    Ok(())
}

/// `why` with the study the result comes from.
fn of(b: &Brought, why: AnalysisError) -> AnalysisError {
    match why {
        AnalysisError::Condition(why) => AnalysisError::Condition(format!("{}: {why}", b.of)),
        why => why,
    }
}

fn warmed(b: &Brought, on: &[&Meshed], materials: &[Cow<Material>]) -> Result<Load, AnalysisError> {
    let from: Vec<&Meshed> = b.meshes.iter().map(|m| &**m).collect();
    let mut strain = Vec::with_capacity(on.len());
    for (body, mesh) in on.iter().enumerate() {
        // A flow has temperatures only on its walls: inside they settle.
        let kelvin = match from.is_empty() {
            true => inside(b, mesh)?,
            false => heat::values_from(&from, &b.values, mesh, &|p| b.place.point(p))?,
        };
        let own = kelvin
            .iter()
            .map(|t| free_strain(materials, body, *t, ROOM));
        let own: Result<Vec<f64>, String> = own.collect();
        strain.push(own.map_err(AnalysisError::Condition)?);
    }
    Ok(Load::Warmed {
        strain: Arc::new(strain),
    })
}

/// The temperatures at the nodes of `mesh` under those `b` has on its skin.
fn inside(b: &Brought, mesh: &Meshed) -> Result<Vec<f64>, AnalysisError> {
    let back = b.place.inverse();
    let skin = &b.fields.skin;
    let nodes: Vec<_> = skin.nodes.iter().map(|n| back.point(*n)).collect();
    let skin = heat::WarmSkin {
        nodes: &nodes,
        triangles: &skin.triangles,
        kelvin: &b.values,
    };
    let stopped: fn() -> bool = progress::cancelled;
    heat::from_walls(skin, mesh, &stopped)
}

/// The skin of the other analysis where the bodies of this one are.
fn pressed(b: &Brought) -> Load {
    let back = b.place.inverse();
    let skin = &b.fields.skin;
    Load::Pressed(Arc::new(Pressed {
        nodes: skin.nodes.iter().map(|n| back.point(*n)).collect(),
        triangles: skin.triangles.clone(),
        pressure: b.values.clone(),
    }))
}
