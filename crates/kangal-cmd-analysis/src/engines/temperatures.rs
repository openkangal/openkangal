// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures of a study of heat that go into another one
//! (docs/design/study-kinds.md, "Temperatures"): the moment chosen, carried
//! to the meshes of the other, and as the strain they cause in a static
//! case.

use super::{brought, Fed, Job};
use crate::analysis::{Moment, Study, TEMPERATURE};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_brought::{Brought, Travels};
use crate::analysis_fields::Step;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::commands::study_feeds::ROOM;
use crate::material::Material;
use kangal_analysis::structure::Load;
use kangal_analysis::{heat, AnalysisError, Between, Meshed, Watch};
use std::borrow::Cow;
use std::sync::Arc;

impl<'a> Job<'a> {
    /// The study of heat whose temperatures go in.
    pub(crate) fn temperatures(&self) -> Option<&Fed<'a>> {
        self.fed.iter().find(|f| f.input.what == TEMPERATURE)
    }

    /// The fields the temperatures come with and K at each of their nodes, for
    /// a kind that reads them off the skin.
    pub(crate) fn warmth(&self) -> Result<Option<(&Fed<'a>, Vec<f64>)>, AnalysisError> {
        let of = |fed| Ok((fed, chosen(fed)?));
        self.temperatures().map(of).transpose()
    }

    /// Does a field of temperatures strain the bodies as a load?
    pub(super) fn is_warmed_as_a_load(&self) -> bool {
        let warm = |b: &&Brought| b.what == Travels::Temperature;
        let fed = self.temperatures().is_some() && !self.is_by_place();
        fed || self.brought.iter().any(warm)
    }

    /// The study they come from.
    fn heated_by(&self) -> Option<&'a Study> {
        self.a.study(self.temperatures()?.input.from)
    }

    /// The meshes of that study, of several bodies.
    pub(crate) fn heated_meshes(
        &self,
        meshes: &mut BodyMeshes,
        watch: &mut Watch,
    ) -> Result<Vec<Arc<Meshed>>, AnalysisError> {
        match self.heated_by() {
            Some(from) => meshes.make(self.a, from, None, watch),
            None => Ok(Vec::new()),
        }
    }

    /// The mesh of that study, of a single solid.
    pub(crate) fn warmed_from(&self) -> Vec<Arc<Meshed>> {
        let from = self.temperatures().map(|f| f.input.from);
        let own = self.meshes_from.iter().find(|m| Some(m.0) == from);
        own.map(|m| m.1.clone()).into_iter().collect()
    }

    /// The same, borrowed.
    pub(super) fn warmed_mesh(&self) -> Vec<&Meshed> {
        let from = self.temperatures().map(|f| f.input.from);
        from.and_then(|id| self.mesh_from(id)).into_iter().collect()
    }
}

/// K at the nodes, at the moment the input asks for: between two kept ones
/// in proportion to the time.
pub(crate) fn chosen(fed: &Fed) -> Result<Vec<f64>, AnalysisError> {
    const NONE: AnalysisError = AnalysisError::BadInput("the temperatures of the other case");
    let steps = fed.fields.moments();
    let last = steps.last().ok_or(NONE)?;
    let Moment::At(time) = fed.input.moment else {
        return Ok(last.temperature.clone());
    };
    if time > last.at {
        return Err(AnalysisError::Condition(format!(
            "the temperatures are asked for at {time} s, but the case they come from ends at {} s",
            last.at
        )));
    }
    at_time(steps, time).ok_or(NONE)
}

/// K at the nodes at `time`: between two kept steps in proportion, before the
/// first and after the last as there. `None` without steps.
pub(super) fn at_time(steps: &[Step], time: f64) -> Option<Vec<f64>> {
    let next = steps.partition_point(|s| s.at < time);
    let Some(after) = steps.get(next) else {
        return steps.last().map(|s| s.temperature.clone());
    };
    let Some(before) = next.checked_sub(1).map(|i| &steps[i]) else {
        return Some(after.temperature.clone());
    };
    let part = (time - before.at) / (after.at - before.at);
    let both = before.temperature.iter().zip(&after.temperature);
    Some(both.map(|(a, b)| a + part * (b - a)).collect())
}

/// What `of` makes of the body and its temperature (K), at the nodes of each
/// mesh of `to`; the temperatures are at those of `from`.
pub(super) fn carried(
    fed: &Fed,
    from: &[&Meshed],
    to: &[&Meshed],
    of: &dyn Fn(usize, f64) -> Result<f64, String>,
) -> Result<Vec<Vec<f64>>, AnalysisError> {
    heat::warming(from, &chosen(fed)?, to, of, between(fed))
}

/// How the temperatures of `fed` run between the nodes.
pub(super) fn between(fed: &Fed) -> Between {
    match fed.fields.is_heat_over_time() {
        true => Between::Pieces,
        false => Between::Elements,
    }
}

/// The strain body `body` of `materials` wants to take at `kelvin` when it is
/// free of stress at `free` °C.
pub(super) fn free_strain(
    materials: &[Cow<Material>],
    body: usize,
    kelvin: f64,
    free: f64,
) -> Result<f64, String> {
    let own = materials.get(body).ok_or("a body has no material")?;
    let strain = own
        .full_data()
        .thermal_strain_at(kelvin, free + ZERO_CELSIUS);
    strain
        .map(|s| s[0])
        .map_err(|e| format!("{}: {e}", own.name))
}

/// The temperatures as a load of bodies of these `materials`.
fn warmed(
    fed: &Fed,
    from: &[&Meshed],
    to: &[&Meshed],
    materials: &[Cow<Material>],
) -> Result<Load, AnalysisError> {
    let free = fed.input.free_at.unwrap_or(ROOM);
    let strain = |body: usize, kelvin: f64| free_strain(materials, body, kelvin, free);
    let strain = Arc::new(carried(fed, from, to, &strain)?);
    Ok(Load::Warmed { strain })
}

/// `loads` with the temperatures that go into the study, or into the static
/// case it is about, on the meshes `on`; `from` are those of the heat.
pub(super) fn under(
    job: &Job,
    loads: &[Load],
    from: &[&Meshed],
    on: &[&Meshed],
    materials: &[Cow<Material>],
) -> Result<Vec<Load>, AnalysisError> {
    let mut out = loads.to_vec();
    // Bodies by the place have them in their materials.
    if let Some(fed) = job.temperatures().filter(|_| !job.is_by_place()) {
        out.push(warmed(fed, from, on, materials)?);
    }
    brought::add(job, on, materials, &mut out)?;
    Ok(out)
}
