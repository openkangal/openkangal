// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Filling study (docs/design/moulding.md): the mesh of the part is the
//! cavity, `kangal-mould` presses the plastic of the body into it. What it
//! asks for and gives is `kangal_model::analysis::MOULDING`.

mod gate_search;
mod help;
mod outcome;
mod packed;
mod window;
mod words;

pub(super) use gate_search::WINDOW as GATE_WINDOW;
pub(super) use window::WINDOW;

use crate::analysis::{Item, Load, Settings, Study, MOULDING, MOULD_GATE};
use crate::analysis_bodies::{face_among, is_structure, taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::faces;
use crate::build::Shape;
use crate::engines::{BodyOf, Job, OnMesh, Outcome};
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::structure::skin_of;
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_matdata::MeltFlowAt;
use kangal_mould::{air_ends, fill, meetings, Cavity, Melt, MouldError};
use kangal_mould::{Process, Room, Shear, Thickness};
use outcome::{computed, Filled};

struct MouldingEngine;

const STAGES: usize = 20;
/// The part of the progress that is the filling.
const FILLING: f64 = 0.7;
/// From this filled part on a pressure is held while a gate is sought.
const SWITCH: f64 = 0.98;
/// W/(m²·K) in mW/(mm²·K).
const PER_AREA: f64 = 1e-3;

fn why(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

fn failed(e: MouldError) -> AnalysisError {
    match e {
        MouldError::Stopped => AnalysisError::Stopped,
        other => why(other.to_string()),
    }
}

/// The settings with the names the engine works with.
#[derive(Clone, Copy)]
struct Asked {
    melt: f64,
    mould: f64,
    /// s.
    time: f64,
    most: f64,
    switch: f64,
    film: Option<f64>,
    opens: DVec3,
    pictures: usize,
    packs: Option<Packs>,
}

/// What is asked for after the filling.
#[derive(Clone, Copy)]
struct Packs {
    pressure: f64,
    /// s.
    time: f64,
    ejects: f64,
    room: f64,
    warps: bool,
}

impl Asked {
    fn of(study: &Study) -> Result<Asked, AnalysisError> {
        const NONE: AnalysisError = AnalysisError::BadInput("the settings of the moulding");
        let own = study.kind.form().filter(|f| f.of.id == MOULDING.id);
        Ok(Asked::read(&own.ok_or(NONE)?.settings))
    }

    fn read(s: &Settings) -> Asked {
        Asked {
            switch: s.get("switch"),
            pictures: s.count("pictures"),
            packs: s.is_on("packs").then(|| Packs {
                pressure: s.get("hold"),
                time: s.get("holds"),
                ejects: s.get("ejects"),
                room: s.get("room"),
                warps: s.is_on("warps"),
            }),
            ..Asked::to_fill(s)
        }
    }

    /// What both studies ask for; the rest as it is while a gate is sought.
    fn to_fill(s: &Settings) -> Asked {
        let film = PER_AREA * s.get("film");
        Asked {
            melt: s.get("melt"),
            mould: s.get("mould"),
            time: s.get("time"),
            most: s.get("most"),
            switch: SWITCH,
            film: (film > 0.0).then_some(film),
            opens: match s.chosen("opens") {
                "x" => DVec3::X,
                "y" => DVec3::Y,
                _ => DVec3::Z,
            },
            pictures: 0,
            packs: None,
        }
    }

    fn process(&self, volume: f64) -> Process {
        Process {
            melt: self.melt,
            mould: self.mould,
            film: self.film,
            flow: volume / self.time,
            most: self.most,
            switch: self.switch,
            opens: self.opens,
            pictures: self.pictures,
        }
    }
}

/// The plastic of a body and what is known of its melt.
fn melt_of<'a>(job: &Job, body: &'a BodyOf) -> Result<(&'a Material, Melt), AnalysisError> {
    let m = body.material.as_deref();
    let m = m.ok_or_else(|| why(format!("{} has no material", body.name)))?;
    let flow = m.full_data().melt_flow_at(job.kelvin());
    let flow = flow.map_err(|e| why(format!("{}: {e}", m.name)))?;
    Ok((m, melt(&flow)))
}

fn melt(m: &MeltFlowAt) -> Melt {
    Melt {
        shear: Shear::Cross {
            exponent: m.exponent,
            limit: m.limit,
        },
        still: Thickness::Wlf {
            viscosity: m.viscosity,
            reference: m.reference,
            by_pressure: m.by_pressure,
            fall: m.fall,
            span: m.span,
        },
        conductivity: m.conductivity,
        capacity: m.capacity,
        freezes: m.freezes,
    }
}

/// The faces `item` is on, by the body: those of a single solid, or of the
/// bodies of the analysis.
fn placed(job: &Job, bodies: &[BodyOf], item: &Item<Load>) -> Vec<(usize, Vec<usize>)> {
    let supports = job.a.with_groups(&item.supports, &item.groups);
    if !is_structure(job.a) {
        let own = faces(bodies[0].solid, &supports);
        return Vec::from_iter((!own.is_empty()).then_some((0, own)));
    }
    let on = taking(job.a, job.source);
    let found: Vec<(usize, usize)> = supports.iter().filter_map(|s| face_among(&on, s)).collect();
    let of = |b: usize| {
        let own = found.iter().filter(|f| f.0 == b).map(|f| f.1);
        (b, own.collect::<Vec<_>>())
    };
    let all = (0..bodies.len()).map(of);
    all.filter(|(_, f)| !f.is_empty()).collect()
}

/// Of each body how it leads the melt to the others; `None`: it is a part.
/// True: a round channel.
fn runners(job: &Job, bodies: &[BodyOf]) -> Result<Vec<Option<bool>>, AnalysisError> {
    let mut out = vec![None; bodies.len()];
    for item in &job.study.loads {
        let Load::Form(f) = &item.what else { continue };
        if f.of.id != MOULDING.loads[1].id {
            continue;
        }
        for (b, _) in placed(job, bodies, item) {
            out[b] = Some(f.settings.chosen("shape") == "round");
        }
    }
    match out.iter().all(Option::is_some) {
        true => Err(why("every body is a runner: there is no part to fill")),
        false => Ok(out),
    }
}

/// The nodes of all gates, and the names of those narrower than the mesh is
/// fine: there the melt comes in at one node.
fn gates(
    job: &Job,
    bodies: &[BodyOf],
    meshed: &[&Meshed],
    cavity: &Cavity,
) -> Result<(Vec<u32>, Vec<String>), AnalysisError> {
    let (mut nodes, mut narrow) = (Vec::new(), Vec::new());
    for item in &job.study.loads {
        let Load::Form(f) = &item.what else { continue };
        if f.of.id != MOULD_GATE.id {
            continue;
        }
        let on = placed(job, bodies, item);
        if on.is_empty() {
            return Err(why(format!("{} is on no face of the bodies", item.name)));
        }
        let s = &f.settings;
        for (b, own) in on {
            let first = cavity.bodies[b].start as u32;
            if s.chosen("at") == "whole" {
                nodes.extend(on_faces_of(meshed[b], &own).into_iter().map(|n| first + n));
                continue;
            }
            let at = match s.chosen("at") {
                "point" => DVec3::new(s.get("x"), s.get("y"), s.get("z")),
                _ => middle(bodies[b].solid, &own)
                    .ok_or_else(|| why("the faces of a gate have no area"))?,
            };
            let there = cavity.nodes_near(at, 0.5 * s.get("width"));
            if there.len() < 3 {
                narrow.push(item.name.clone());
            }
            nodes.extend(there);
        }
    }
    let reached = cavity.reached(&nodes);
    if let Some((b, _)) = bodies.iter().zip(&reached).find(|(_, r)| !**r) {
        return Err(why(format!(
            "the melt does not get to {}: it touches no body that is filled and has no gate",
            b.name
        )));
    }
    Ok((nodes, narrow))
}

/// The nodes of the mesh on the faces `on`.
fn on_faces_of(meshed: &Meshed, on: &[usize]) -> Vec<u32> {
    let skin = skin_of(&[meshed]);
    let of_faces = meshed.skin_faces();
    let there = skin.triangles.iter().zip(&of_faces);
    let there = there.filter(|(_, f)| on.contains(&(**f as usize)));
    there.flat_map(|(t, _)| *t).collect()
}

/// The middle of the area of the faces `on`.
fn middle(solid: &Shape, on: &[usize]) -> Option<DVec3> {
    let (mut sum, mut all) = (DVec3::ZERO, 0.0);
    let own = solid.mesh.tris.iter();
    for t in own.filter(|t| on.contains(&(t.face as usize))) {
        let [a, b, c] = t.p;
        let area = (b - a).cross(c - a).length();
        sum += area * (a + b + c) / 3.0;
        all += area;
    }
    (all > 0.0).then(|| sum / all)
}

/// One plastic goes through all bodies.
fn one_melt<'a>(job: &Job, bodies: &'a [BodyOf]) -> Result<(&'a Material, Melt), AnalysisError> {
    let (m, melt) = melt_of(job, &bodies[0])?;
    for b in &bodies[1..] {
        let other = melt_of(job, b)?.0;
        if other.name != m.name {
            return Err(why(format!(
                "one mould takes one plastic, but {} is of {} and {} of {}",
                bodies[0].name, m.name, b.name, other.name
            )));
        }
    }
    Ok((m, melt))
}

fn moulded(job: &Job, bodies: &[BodyOf], meshed: &[&Meshed], watch: &mut Watch) -> Outcome {
    let asked = Asked::of(job.study)?;
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let (m, melt) = one_melt(job, bodies)?;
    let runners = runners(job, bodies)?;
    let rooms = meshed.iter().zip(&runners).map(|(m, r)| Room {
        mesh: m.mesh(),
        round: *r == Some(true),
    });
    let cavity = Cavity::joined(&rooms.collect::<Vec<_>>()).map_err(failed)?;
    let (nodes, narrow) = gates(job, bodies, meshed, &cavity)?;
    let process = asked.process(cavity.volume());
    let ask = watch.stopped;
    let stopped = || ask();
    let mut told = |full: f64| {
        job.telling.part(FILLING * full, STAGES);
    };
    let filling = fill(&cavity, &melt, &process, &nodes, &mut told, &stopped).map_err(failed)?;
    let mut told = |part: f64| {
        job.telling.part(FILLING + (1.0 - FILLING) * part, STAGES);
    };
    let state = (&cavity, &melt, &process, &filling);
    let after = packed::after(job, &asked, bodies, m, meshed, state, &mut told, watch)?;
    let done = Filled {
        after,
        meets: meetings(&cavity, &filling),
        ends: air_ends(&cavity, &filling),
        cavity,
        filling,
        narrow,
        plastic: m.name.clone(),
        parts: runners.iter().map(Option::is_none).collect(),
    };
    let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
    Ok(computed(job, &asked, &done, meshed, &ids))
}

impl OnMesh for MouldingEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn on_solid(&self, job: &Job, _solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        moulded(job, &job.bodies()?, &[meshed], watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let bodies = job.bodies()?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let meshed: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        moulded(job, &bodies, &meshed, watch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, GATE_SEARCH};

    #[test]
    fn units_are_those_of_the_engine() {
        let usual = Filled::usual(&MOULDING);
        let a = Asked::read(&usual.settings);
        // 5000 W/(m²·K) are 5 mW/(mm²·K).
        assert!((a.film.unwrap() - 5.0).abs() < 1e-12);
        assert_eq!(a.opens, DVec3::Z);
        let bare = usual.with("film", 0.0).unwrap().with("opens", 0.0).unwrap();
        let a = Asked::read(&bare.settings);
        assert!(a.film.is_none() && a.opens == DVec3::X);
        assert!((a.process(500.0).flow - 500.0).abs() < 1e-9);
        // Only the filling asks for what comes after it.
        assert!(a.packs.is_some() && a.pictures == 7);
        let a = Asked::to_fill(&Filled::usual(&GATE_SEARCH).settings);
        assert!(a.packs.is_none() && a.pictures == 0 && a.switch == SWITCH);
    }
}
