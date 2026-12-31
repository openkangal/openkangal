// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies with several fields in one element (docs/design/coupled-fields.md).
//! What they ask for and give is `kangal_model::analysis::{PIEZO, SETTLING,
//! MOISTURE}`; `kangal_analysis::coupled` computes them.

mod moisture;
mod moisture_window;
mod piezo;
mod piezo_said;
mod piezo_window;
mod settling;
mod settling_window;

pub(super) use moisture_window::WINDOW as MOIST;
pub(super) use piezo_window::WINDOW as CERAMIC;
pub(super) use settling_window::WINDOW as GROUND;

use super::conditions::OnEach;
use super::room::{meshes, on_bodies};
use crate::analysis::{FormValues, Load as Kept, LoadForm, Settings, Values};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{BodyOf, Computed, Job, Parts};
use kangal_analysis::coupled::{area_of, CoupledBody, CoupledSkin};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;
use std::sync::Arc;

/// The bodies with their meshes and what holds and pushes them.
fn on_each<'a>(
    job: &'a Job<'a>,
    bodies: &'a [BodyOf<'a>],
) -> Result<Vec<CoupledBody<'a>>, AnalysisError> {
    let on = OnEach::new(job, bodies);
    let held = on.restraints()?;
    let loads = on.loads(|n, faces| area_of(&bodies[n].solid.solid, faces))?;
    let each = (bodies.iter().zip(meshes(job, bodies))).zip(held.into_iter().zip(loads));
    let one = |((b, mesh), (restraints, loads)): ((&'a BodyOf<'a>, _), (_, _))| CoupledBody {
        name: b.name.to_owned(),
        solid: &b.solid.solid,
        mesh,
        restraints,
        loads,
    };
    Ok(each.map(one).collect())
}

/// MPa and Poisson's ratio of a body.
fn elastic(b: &BodyOf) -> Result<[f64; 2], AnalysisError> {
    let none = || AnalysisError::Condition(format!("{} has no material", b.name));
    let own = b.material.as_deref().ok_or_else(none)?;
    Ok([own.young_modulus, own.poisson_ratio])
}

/// The loads of the kind `form`: name, settings and faces.
fn given<'a>(
    job: &'a Job,
    bodies: &[BodyOf],
    form: &LoadForm,
) -> Vec<(&'a str, Settings, Vec<BodyFace>)> {
    let own = job.study.loads.iter().filter_map(|l| {
        let Kept::Form(f) = &l.what else { return None };
        let on = || on_bodies(job, bodies, &job.a.with_groups(&l.supports, &l.groups));
        (f.of.id == form.id).then(|| (l.name.as_str(), f.settings, on()))
    });
    own.collect()
}

/// Of each body the values the loads of the kind `form` give it.
fn of_bodies(
    job: &Job,
    bodies: &[BodyOf],
    form: &LoadForm,
) -> Result<Vec<Option<Settings>>, AnalysisError> {
    let mut out: Vec<Option<(&str, Settings)>> = vec![None; bodies.len()];
    let all = given(job, bodies, form);
    for (name, settings, on) in &all {
        for f in on {
            if let Some((other, _)) = out[f.body].filter(|o| o.0 != *name) {
                let body = bodies[f.body].name;
                let text = format!("{body} has values from {other} and from {name}");
                return Err(AnalysisError::Condition(text));
            }
            out[f.body] = Some((*name, *settings));
        }
    }
    Ok(out.into_iter().map(|o| o.map(|(_, s)| s)).collect())
}

fn largest(of: impl IntoIterator<Item = f64>) -> f64 {
    of.into_iter().fold(0.0, kangal_field::larger)
}

/// What the pictures stand on, and what is told beside them.
struct Solved {
    skin: CoupledSkin,
    elements: usize,
    notes: Vec<String>,
}

impl Solved {
    fn with(self, bodies: &[BodyOf], values: FormValues, steps: Vec<Step>) -> Computed {
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
        Computed {
            values: Values::Form(values),
            elements: self.elements,
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved_bodies(&ids, &self.skin.bodies),
                joints: Vec::new(),
                notes: self.notes,
            },
            fields: Fields {
                skin: Arc::new(Skin {
                    nodes: self.skin.nodes,
                    triangles: self.skin.triangles,
                    parabolic: false,
                    faces: self.skin.faces,
                }),
                steps,
            },
        }
    }
}
