// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Who Warms Whom study (forms/who_warms/) needs of a study of heat:
//! its structure, solved once for each of its heats
//! (docs/design/cooling-items.md, "Who warms whom").

use super::heat::{structure_of, On};
use super::heat_loads::{refused, MILLI};
use super::{on_faces, Job};
use crate::analysis::Study;
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_fields::{Fields, Skin, Step};
use crate::build::Shape;
use kangal_analysis::heat::{who_warms_whom, HeatOf};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use std::sync::Arc;

/// A warm place: the warmest of a body, or of where a heat enters.
pub(crate) struct WarmPlace {
    pub name: String,
    /// K, as it is and without any of the heats.
    pub warm: f64,
    pub without: f64,
    /// K/W of each heat.
    pub by: Vec<f64>,
}

pub(crate) struct OneHeat {
    pub name: String,
    /// W.
    pub power: f64,
    /// The only body it is made in.
    pub inside: Option<usize>,
}

/// Everything in K and W.
pub(crate) struct Whom {
    /// Of the bodies in their order.
    pub bodies: Vec<WarmPlace>,
    /// Of the heats in their order.
    pub entries: Vec<WarmPlace>,
    pub heats: Vec<OneHeat>,
    /// Does it hold for other heats too?
    pub is_even: bool,
    pub elements: usize,
    pub fields: Fields,
}

/// On the mesh of a single solid.
pub(crate) fn of_solid(
    job: &Job,
    heat: &Study,
    solid: &Shape,
    meshed: &Meshed,
    watch: &mut Watch,
) -> Result<Whom, AnalysisError> {
    of(job, heat, On::Single(solid, meshed), watch)
}

pub(crate) fn of_bodies(
    job: &Job,
    heat: &Study,
    meshes: &mut BodyMeshes,
    watch: &mut Watch,
) -> Result<Whom, AnalysisError> {
    of(job, heat, On::Several(meshes), watch)
}

fn of(job: &Job, heat: &Study, on: On, watch: &mut Watch) -> Result<Whom, AnalysisError> {
    if let Some(input) = heat.inputs.first() {
        let from = job.a.study(input.from).map_or("", |s| s.name.as_str());
        return refused(
            &heat.name,
            &format!("it takes something from {from}: who warms whom is told of loads of its own"),
        );
    }
    let own = job.about(heat);
    let parabolic = own.parabolic();
    let single = job.source.link.name.as_str();
    let is_single = matches!(on, On::Single(..));
    structure_of(&own, on, watch, |structure, meshed, watch| {
        let r = who_warms_whom(structure, meshed, watch)?;
        let heats = r.heats.iter().zip(&r.power).map(|(of, power)| match of {
            HeatOf::Source(i) => {
                let s = &structure.sources[*i];
                let inside = match (&s.bodies[..], structure.bodies.len()) {
                    ([one], _) => Some(*one),
                    ([], 1) => Some(0),
                    _ => None,
                };
                OneHeat {
                    name: s.name.clone(),
                    power: power / MILLI,
                    inside,
                }
            }
            HeatOf::Condition(i) => OneHeat {
                name: structure.conditions[*i].name.clone(),
                power: power / MILLI,
                inside: None,
            },
        });
        let heats: Vec<OneHeat> = heats.collect();
        let bodies = structure.bodies.iter().map(|b| match is_single {
            true => single.to_owned(),
            false => b.name.clone(),
        });
        let names = bodies.chain(heats.iter().map(|h| h.name.clone()));
        let mut all: Vec<WarmPlace> = (names.enumerate())
            .map(|(n, name)| WarmPlace {
                name,
                warm: r.state.temperature[r.places[n]],
                without: r.without[n],
                // K/mW to K/W.
                by: r.by[n].iter().map(|w| w * MILLI).collect(),
            })
            .collect();
        let entries = all.split_off(structure.bodies.len());
        let fields = Fields {
            skin: Arc::new(Skin {
                nodes: r.state.nodes,
                triangles: r.state.skin,
                parabolic,
                faces: Vec::new(),
            }),
            steps: vec![Step {
                temperature: r.state.temperature,
                ..Step::default()
            }],
        };
        Ok(Whom {
            bodies: all,
            entries,
            heats,
            is_even: r.is_even,
            elements: r.state.elements,
            fields: on_faces(fields, meshed),
        })
    })
}
