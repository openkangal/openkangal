// SPDX-License-Identifier: AGPL-3.0-or-later
//! Printing study (docs/design/additive.md): each body built layer by layer
//! on its plate by `kangal-additive`, cut off, and read at the nodes of the
//! study's mesh. What it asks for and gives is
//! `kangal_model::analysis::PRINTING`.

mod asked;
mod bending;
mod outcome;
mod process;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Item, Load, Study, Support, PRINTING};
use crate::analysis_bodies::{face_among, taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::faces;
use crate::build::Shape;
use crate::engines::{BodyOf, Job, OnMesh, Outcome};
use asked::Asked;
use bending::Bending;
use glam::DVec3;
use kangal_additive::Grid;
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_kernel::geom::Tri;
use outcome::{computed, Body};
use process::Process;

struct PrintingEngine;

/// How often the progress moves during a build.
const STAGES: usize = 20;
/// The part of it that is the building itself.
const BUILDING: f64 = 0.85;
/// mm between a body and its support that still touch.
const TOUCHES: f64 = 0.01;
const NONE: AnalysisError = AnalysisError::BadInput("the settings of the printing");

/// The faces of a body that were picked.
#[derive(Clone, Default)]
struct Picked {
    /// The triangles of those that stay on the plate.
    kept: Vec<[DVec3; 3]>,
    /// The numbers of those that must fit; none: all.
    fits: Vec<usize>,
    /// It is a support that was drawn.
    is_support: bool,
}

/// `on` finds the faces of the body.
fn picked(job: &Job, solid: &Shape, on: impl Fn(&[Support]) -> Vec<usize>) -> Picked {
    let supports = |l: &Item<Load>| on(&job.a.with_groups(&l.supports, &l.groups));
    let of = |n: usize| -> Vec<usize> {
        let own = |l: &&Item<Load>| l.what.is_form(PRINTING.loads[n].id);
        let all = job.study.loads.iter().filter(own);
        all.flat_map(supports).collect()
    };
    let stay = of(0);
    let tris = solid.mesh.tris.iter();
    let kept = tris.filter(|t| stay.contains(&(t.face as usize)));
    Picked {
        kept: kept.map(|t| t.p).collect(),
        fits: of(1),
        is_support: !of(2).is_empty(),
    }
}

/// Where the progress of one body of several stands.
struct Told<'a> {
    job: &'a Job<'a>,
    body: usize,
    of: usize,
}

impl Told<'_> {
    fn part(&self, done: f64) {
        let whole = (self.body as f64 + done) / self.of as f64;
        // Whether to stop is asked for by itself.
        self.job.telling.part(whole, STAGES);
    }
}

/// Builds one body with its drawn supports `props` and cuts it off, and bends
/// it against its warping when that is asked for.
fn print(
    asked: &Asked,
    body: &BodyOf,
    (picked, props): (&Picked, Vec<Tri>),
    meshed: &Meshed,
    told: &Told,
    watch: &Watch,
) -> Result<Body, AnalysisError> {
    let m = body.material.as_deref();
    let m = m.ok_or_else(|| AnalysisError::Condition(format!("{} has no material", body.name)))?;
    let ask = watch.stopped;
    let stopped = || ask();
    let process = Process::new(asked, (body.name, m), props, &picked.kept)?;
    let pictures = |grid: &Grid| {
        let (layers, n) = (grid.layers(), asked.pictures + 1);
        let mut keep: Vec<usize> = (1..n).map(|i| (layers * i).div_ceil(n)).collect();
        keep.dedup();
        keep.retain(|k| *k < layers);
        keep
    };
    // The first build, and one for each round.
    let builds = 1 + asked.rounds.map_or(0, |r| r.most);
    let part = |n: usize, done: f64| told.part(BUILDING * (n as f64 + done) / builds as f64);
    let first = (&body.solid.mesh.tris[..], asked.cell);
    let mut own = process.print(first, pictures, &mut |done| part(0, done), &stopped)?;
    let mut bent = None;
    if let Some(rounds) = asked.rounds {
        let bending = Bending::of(&own.grid, meshed, picked);
        let cell = own.grid.frame.cell;
        let mut again = |n: usize, tris: &[Tri]| {
            process.print(
                (tris, cell),
                |_| Vec::new(),
                &mut |done| part(n, done),
                &stopped,
            )
        };
        bent = Some(bending.rounds(body.name, &own, rounds, &mut again)?);
    }
    let warm = process.warmth(&mut own, &stopped)?;
    told.part(1.0);
    Ok(Body {
        name: body.name.to_owned(),
        density: m.density_per_mm3(),
        yields: process.material.yields,
        bears: asked.bears.or_else(|| m.breaking_strain()),
        notes: process.notes.clone(),
        no_heat: asked.warm.is_some() && warm.is_none(),
        usual_cell: asked.cell == 0.0,
        printed: own,
        bent,
        warm: warm.zip(asked.warm.as_ref().map(|w| w.limit)),
    })
}

/// Do two bodies touch, as far as their boxes say?
fn touches(a: &Shape, b: &Shape) -> bool {
    let (Some((lo, hi)), Some((from, to))) = (a.extents(), b.extents()) else {
        return false;
    };
    let near = DVec3::splat(TOUCHES);
    (lo - near).cmple(to).all() && from.cmple(hi + near).all()
}

impl PrintingEngine {
    fn all(
        job: &Job,
        bodies: &[(BodyOf, Picked)],
        meshed: &[&Meshed],
        watch: &mut Watch,
    ) -> Outcome {
        let asked = Asked::of(job.study)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        if bodies.iter().all(|b| b.1.is_support) {
            return Err(AnalysisError::Condition(
                "every body is a drawn support: none is left to be printed".into(),
            ));
        }
        let props: Vec<&BodyOf> = (bodies.iter())
            .filter_map(|(b, picked)| picked.is_support.then_some(b))
            .collect();
        let mut made = Vec::new();
        for (n, ((body, picked), meshed)) in bodies.iter().zip(meshed).enumerate() {
            if picked.is_support {
                made.push(None);
                continue;
            }
            let own = props.iter().filter(|p| touches(p.solid, body.solid));
            let own = own.flat_map(|p| p.solid.mesh.tris.iter().cloned());
            let own = own.collect();
            let told = Told {
                job,
                body: n,
                of: bodies.len(),
            };
            let one = print(&asked, body, (picked, own), meshed, &told, watch)?;
            made.push(Some(one));
        }
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.0.id).collect();
        Ok(computed(job, &asked, &made, meshed, &ids))
    }
}

impl OnMesh for PrintingEngine {
    fn stages(&self, _study: &Study) -> usize {
        STAGES
    }

    fn refusal(&self, job: &Job, solid: &Shape) -> Option<AnalysisError> {
        let asked = Asked::of(job.study).ok()?;
        let (lo, hi) = solid.extents()?;
        // A cube as large as the body says nothing about it.
        let small = (hi - lo).min_element();
        (asked.cell > small).then(|| {
            AnalysisError::Condition(format!(
                "cubes of {} mm are larger than the thinnest side of the body",
                asked.cell
            ))
        })
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let own = picked(job, solid, |supports| faces(solid, supports));
        let bodies: Vec<_> = job
            .bodies()?
            .into_iter()
            .map(|b| (b, own.clone()))
            .collect();
        PrintingEngine::all(job, &bodies, &[meshed], watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let on = taking(job.a, job.source);
        let bodies: Vec<_> = (job.bodies()?.into_iter().enumerate())
            .map(|(n, b)| {
                let own = picked(job, b.solid, |supports| {
                    let found = supports.iter().filter_map(|s| face_among(&on, s));
                    found.filter(|f| f.0 == n).map(|f| f.1).collect()
                });
                (b, own)
            })
            .collect();
        let made = meshes.make(job.a, job.study, None, watch)?;
        let meshed: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        PrintingEngine::all(job, &bodies, &meshed, watch)
    }
}
