// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optimise Heat Path (docs/design/optimise-shape.md, "Heat"): the body of the
//! study is the room a conductor may fill between where heat comes in and
//! where it leaves. What it asks for and gives is
//! `kangal_model::analysis::HEAT_PATH`.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::on_voxels::{of_space, refuse, stage, OneBody};
use super::shape::made::Made;
use super::shape::{full_answers, of_topology};
use crate::analysis::{Item, Load, Study, HEAT_PATH};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::build::Shape;
use crate::engines::{Job, OnMesh, Outcome};
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::{Action, AnalysisError, Meshed, Stage, Watch};
use kangal_generate::Space;
use kangal_matdata::{Property, ROOM_TEMPERATURE};
use kangal_topology::{heat, optimise, Cell, Goal, Over, Problem};
use outcome::{Found, RoundSeen};

/// W to mW.
const MILLI: f64 = 1e3;
/// W/m² to mW/mm².
const PER_AREA: f64 = 1e-3;

struct HeatPathEngine;

/// Faces that stay material, to this depth, mm.
struct Keep {
    faces: Vec<usize>,
    depth: f64,
}

struct Asked {
    /// The part of the material that is left.
    volume: f64,
    made: Made,
}

impl Asked {
    fn of(study: &Study) -> Result<Asked, AnalysisError> {
        let own = study.kind.form().filter(|f| f.of.id == HEAT_PATH.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the heat path"))?;
        Ok(Asked {
            volume: own.settings.get("volume") / 100.0,
            made: Made::read(&own.settings),
        })
    }
}

/// What `m` conducts at room temperature, mW/(mm K).
fn conductivity(m: &Material) -> Result<f64, AnalysisError> {
    let data = m.full_data();
    if data.is_directional(Property::Conductivity) {
        return Err(refuse(format!(
            "{} conducts differently in each direction; a heat path is found for a material \
             that conducts the same in all",
            m.name
        )));
    }
    let known = data.conductivity_at(ROOM_TEMPERATURE);
    let known = known.map_err(|_| AnalysisError::BadInput("the thermal conductivity"))?;
    Ok(known[0])
}

/// The one temperature the heat leaves at, °C.
fn cold(loads: &[Item<Load>]) -> Result<f64, AnalysisError> {
    let mut all = loads.iter().filter_map(|l| match l.what {
        Load::FixedTemperature(t) => Some((&l.name, t)),
        _ => None,
    });
    let (_, first) = all
        .next()
        .ok_or_else(|| refuse("nothing takes the heat away: give faces a temperature"))?;
    match all.find(|(_, t)| *t != first) {
        None => Ok(first),
        Some((name, _)) => Err(refuse(format!(
            "{name}: all faces with a temperature need the same one here, as heat between two \
             of them has nothing to do with the shape that is looked for"
        ))),
    }
}

/// The study on its one body.
struct Case<'a> {
    asked: Asked,
    one: OneBody<'a>,
    keeps: Vec<Keep>,
    /// mW/(mm K).
    conductivity: f64,
    /// °C.
    cold: f64,
}

impl<'a> Case<'a> {
    fn new(job: &Job, one: OneBody<'a>, m: &Material) -> Result<Case<'a>, AnalysisError> {
        let keep = |faces, s: &crate::analysis::Settings| Keep {
            faces,
            depth: s.get("depth"),
        };
        Ok(Case {
            asked: Asked::of(job.study)?,
            keeps: one.marked(job, HEAT_PATH.loads[0].id, keep),
            one: one.for_heat(),
            conductivity: conductivity(m)?,
            cold: cold(&job.study.loads)?,
        })
    }

    /// Keeps the cold and heated faces, and gives the heat at each node, mW.
    fn heated(
        &self,
        job: &Job,
        space: &mut Space,
        meshed: &Meshed,
    ) -> Result<Vec<(usize, f64)>, AnalysisError> {
        let depth = self.asked.made.depth;
        for k in &self.keeps {
            space.keep(&k.faces, k.depth);
        }
        let mut on = Vec::new();
        for l in &job.study.loads {
            // Heat that comes in through faces is put on the grid like a force.
            let action = match l.what {
                Load::FixedTemperature(_) => {
                    let faces = self.one.faces_of(job, l);
                    let nodes = space.nodes_at(&faces);
                    if nodes.is_empty() {
                        return Err(refuse(format!(
                            "no voxel lies at the faces of {}: use smaller voxels",
                            l.name
                        )));
                    }
                    space.keep(&faces, depth);
                    heat::keep_cold(&mut space.model, nodes);
                    continue;
                }
                Load::HeatSource(q) => {
                    on.extend(everywhere(space, q * MILLI));
                    continue;
                }
                Load::HeatFlow(q) => Action::Force(DVec3::X * (q * MILLI)),
                Load::HeatFlux(q) => Action::Along {
                    pressure: q * PER_AREA,
                    along: DVec3::X,
                    projected: false,
                },
                _ => continue,
            };
            let faces = self.one.faces_of(job, l);
            let own = self.one.carried_over(space, meshed, action, &faces)?;
            space.keep(&faces, depth);
            on.extend(own.into_iter().map(|(n, q)| (n, q.x)));
        }
        if on.iter().all(|(_, q)| *q == 0.0) {
            return Err(refuse(
                "no heat comes in: add Heat Flow, Heat Flux or a Heat Source with a value",
            ));
        }
        Ok(on)
    }

    fn compute(&self, job: &Job, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let stopped = watch.stopped;
        let solid = self.one.solid()?;
        stage(watch, Stage::Solve)?;
        let made = &self.asked.made;
        let bounds = made.bounds(self.one.body().solid, &solid);
        let cell = made.cell(bounds)?;
        let mut space = Space::within(solid.clone(), bounds, cell, 0, &crate::progress::cancelled)
            .map_err(of_space)?;
        let on = self.heated(job, &mut space, meshed)?;
        heat::only_heat(&mut space.model);
        let problem = Problem {
            shape: made.shape(&space.model.frame, bounds),
            goal: Goal::Stiffest {
                volume: self.asked.volume,
                over: Over::All,
            },
            run: made.run(heat::run()),
            loads: vec![kangal_topology::Load::new(heat::heat(on))],
            model: space.model,
            material: heat::conductor(self.conductivity),
            cells: space.cells,
        };
        let full = full_answers(&problem, &stopped)?;
        let full = full.into_iter().next();
        let full = full.ok_or(AnalysisError::BadInput("the heat"))?;
        let mut rounds = Vec::new();
        let done = optimise(
            &problem,
            None,
            &mut |r| {
                rounds.push(RoundSeen {
                    left: 100.0 * r.volume,
                    warmer: r.compliance.iter().sum::<f64>() / full.compliance,
                });
                // Whether to go on is asked by `stopped`.
                (watch.stage)(Stage::Solve);
            },
            &stopped,
        );
        let done = done.map_err(of_topology)?;
        stage(watch, Stage::Stress)?;
        let found = Found {
            problem: &problem,
            done: &done,
            full: &full,
            rounds: &rounds,
            smooth: made.smooth,
            density: self.one.body().density.unwrap_or(0.0),
            cold: self.cold + ZERO_CELSIUS,
        };
        found.computed(solid, &stopped)
    }
}

/// `heat` made evenly in all voxels that are not empty.
fn everywhere(space: &Space, heat: f64) -> Vec<(usize, f64)> {
    let cells = space.cells.iter().enumerate();
    let room: Vec<usize> = cells
        .filter(|(_, c)| **c != Cell::Empty)
        .map(|(e, _)| e)
        .collect();
    let each = 0.125 * heat / room.len().max(1) as f64;
    let mut nodes = vec![0.0; space.model.node_count()];
    for e in room {
        for n in space.model.corner_nodes(e) {
            nodes[n] += each;
        }
    }
    let all = nodes.into_iter().enumerate();
    all.filter(|(_, q)| *q != 0.0).collect()
}

impl OnMesh for HeatPathEngine {
    /// The rounds, the solution of the full body before them and the look at
    /// the finished body after them.
    fn stages(&self, study: &Study) -> usize {
        2 + Asked::of(study).map_or(1, |a| a.made.rounds)
    }

    fn refusal(&self, job: &Job, _solid: &Shape) -> Option<AnalysisError> {
        let known = job.material().and_then(|m| conductivity(&m));
        known.and_then(|_| cold(&job.study.loads)).err()
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let m = job.material()?;
        let one = OneBody::alone(job, solid)?;
        Case::new(job, one, &m)?.compute(job, meshed, watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let (one, meshed) = OneBody::among(job, meshes, watch)?;
        let all = job.materials();
        let m = all.first();
        let m = m.ok_or(AnalysisError::BadInput("the material"))?;
        Case::new(job, one, m)?.compute(job, &meshed, watch)
    }
}
