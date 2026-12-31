// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Part Blow study (docs/design/walls-in-a-blow.md): each body as the middle
//! of its walls, as a bar, a rope or the solid it is, flying against a wall or struck by a block. What it asks for and
//! gives is `kangal_model::analysis::THIN_BLOW`; `kangal-impact` follows it.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::conditions::{welds, OnEach};
use super::list::Entry;
use super::sought::settings;
use super::thin::bodies::{asked_of, Taken};
use super::thin::sizes;
use super::thin::walls::BodyWalls;
use crate::analysis::{Settings, Study, THIN_BLOW};
use crate::analysis_source::Source;
use crate::engines::behaviour::behaviour;
use crate::engines::{elastic, BodyOf, Job, OnBodies, Outcome};
use crate::progress;
use glam::DVec3;
use kangal_analysis::structure::impact::Progress;
use kangal_analysis::structure::nonlinear::{Behaviour, Hardening};
use kangal_analysis::thin::bars::bar_of;
use kangal_analysis::thin::{compute_thin_blow, mesh_thin, BlowAsked, Cells, Striker, Thin, Wall};
use kangal_analysis::{AnalysisError, Watch};
use kangal_matdata::Property;

struct BlowEngine;

/// Points of the history.
const SAMPLES: usize = 400;

/// The bodies there are, for the list in the dialog.
fn entries(source: &Source) -> Vec<Entry> {
    let own = source.solids().map(|s| Entry {
        id: s.feature.0.to_string(),
        name: source.name(s.feature),
        asks: vec!["taken"],
    });
    own.collect()
}

/// A body as walls. Pairs of triangles would lean one way, and these bend rightly
/// where they are nearly even.
fn as_walls(job: &Job, body: &BodyOf, watch: &mut Watch) -> Result<Taken, AnalysisError> {
    let own = body.material.as_deref();
    let own = own.ok_or(AnalysisError::BadInput("the material"))?;
    let thin = Thin {
        cells: Cells::Triangles,
        ..Thin::default()
    };
    let mesh = mesh_thin(&body.solid.solid, &sizes(job, body), &thin, watch);
    let mesh = mesh.map_err(|e| match e {
        AnalysisError::Condition(why) => AnalysisError::Condition(format!(
            "{}: {why}. A body that is not thin can be taken as a solid beside the others; alone \
             it belongs into an Impact study",
            body.name
        )),
        e => e,
    })?;
    Ok(Taken::Wall {
        walls: BodyWalls {
            mesh,
            wall: Wall::Even {
                material: elastic(own),
            },
            density: own.density,
            plies: None,
        },
        joint: None,
    })
}

/// All bodies made ready.
fn taken(job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Result<Vec<Taken>, AnalysisError> {
    let make = |body: &BodyOf, watch: &mut Watch| match asked_of(job, body).chosen("taken") {
        "solid" => Taken::solid(job, body, watch),
        "bar" | "rope" => bar_of(&body.solid.solid, watch.stopped)
            .map(Taken::Bar)
            .map_err(|e| match e {
                AnalysisError::Condition(why) => {
                    AnalysisError::Condition(format!("{}: {why}", body.name))
                }
                e => e,
            }),
        _ => as_walls(job, body, watch),
    };
    let mut out = Vec::with_capacity(bodies.len());
    for (n, body) in bodies.iter().enumerate() {
        out.push(if n == 0 {
            make(body, watch)?
        } else {
            // The progress has one step for all meshes.
            let mut own = Watch {
                stage: &mut |_| true,
                stopped: watch.stopped,
            };
            make(body, &mut own)?
        });
    }
    if out.iter().all(|t| matches!(t, Taken::Solid(_))) {
        return Err(AnalysisError::Condition(
            "no body is taken as thin walls or as a bar: solids alone belong into an Impact study"
                .into(),
        ));
    }
    Ok(out)
}

/// By which curve each body yields, and what is to be said of it.
fn yields(
    job: &Job,
    bodies: &[BodyOf],
    asked: &Settings,
) -> Result<(Vec<Option<Hardening>>, Vec<String>), AnalysisError> {
    let (mut out, mut notes) = (Vec::with_capacity(bodies.len()), Vec::new());
    for body in bodies {
        let own = body.material.as_deref();
        let own = own.ok_or(AnalysisError::BadInput("the material"))?;
        if own.full_data().has(Property::Rubber) {
            return Err(AnalysisError::Condition(format!(
                "{}: rubber is not followed in this study: compute the body in an \
                 Impact study",
                body.name
            )));
        }
        if !asked.is_on("yields") {
            out.push(None);
            continue;
        }
        let (answer, note) = behaviour(own, [true, false], job.kelvin());
        notes.extend(note);
        out.push(match answer {
            Behaviour::Plastic(hardening) => Some(hardening),
            _ => None,
        });
        if own.full_data().has(Property::FastFlow) {
            notes.push(format!(
                "{} carries more when it flows fast; this study does not count that yet, so the \
                 forces are too low and the folds too deep",
                own.name
            ));
        }
    }
    Ok((out, notes))
}

impl OnBodies for BlowEngine {
    fn stages(&self, _study: &Study) -> usize {
        3
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let asked = settings(job, &THIN_BLOW)?;
        let is_block = asked.chosen("hits") == "block";
        if !is_block && !job.study.restraints.is_empty() {
            return Err(AnalysisError::Condition(
                "parts that fly against a wall cannot be held: take the restraints away, or let a \
                 block strike them"
                    .into(),
            ));
        }
        let welds = welds(job);
        let (yields, mut notes) = yields(job, bodies, &asked)?;
        let all = taken(job, bodies, watch)?;
        let is_rope = |b: &BodyOf| asked_of(job, b).chosen("taken") == "rope";
        let ropes: Vec<bool> = bodies.iter().map(is_rope).collect();
        let held = OnEach::new(job, bodies).restraints()?;
        let each = all.iter().zip(bodies).zip(held);
        let parts: Result<Vec<_>, AnalysisError> =
            (each.map(|((own, body), held)| own.part(body, held, Vec::new()))).collect();
        let parts = parts?;
        let striker = match is_block {
            true => Striker::Block {
                mass: asked.get("mass"),
            },
            false => Striker::Wall,
        };
        let how = BlowAsked {
            striker,
            toward: DVec3::new(asked.get("way_x"), asked.get("way_y"), asked.get("way_z")),
            speed: asked.get("speed"),
            friction: asked.get("friction"),
            yields,
            ropes: ropes.clone(),
            points: asked.count("points"),
            time: asked.get("time"),
            samples: SAMPLES,
            frames: asked.count("pictures"),
        };
        // A body without a strength says nothing of whether it yields.
        let judged = how.yields.iter().all(Option::is_some);
        let mut go_on = |p: &Progress| {
            progress::percent(p.time / p.end);
            true
        };
        let r = compute_thin_blow(&parts, &welds, &how, watch, &mut go_on)?;
        notes.extend(r.notes.iter().cloned());
        outcome::computed((bodies, &all, &ropes), r, (is_block, judged), notes)
    }
}
