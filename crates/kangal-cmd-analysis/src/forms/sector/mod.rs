// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wheel computed on one of its sectors, as the studies of wheels take it
//! from the document (docs/design/bladed-wheel-case.md): the solid, what
//! holds and loads it, the faces of its loads and the two sides it was cut
//! out along.

mod cuts;

use crate::analysis::{Analysis, Item, ItemId, Load as Kept, Settings, Study, WHEEL};
use crate::analysis_bodies::{face_among, taking, Taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::faces;
use crate::analysis_structure::case_of;
use crate::build::Shape;
use crate::engines::loaded::single;
use crate::engines::Job;
use cuts::{pairs, sides, Cut};
use glam::DVec3;
use kangal_analysis::structure::{BodyFace, Load, Structure};
use kangal_analysis::{AnalysisError, Turned};

/// The axis of the wheel goes through the origin along one of the axes.
#[derive(Clone, Copy)]
pub(super) struct Around {
    pub axis: DVec3,
    pub sectors: usize,
}

impl Around {
    /// What the settings of a study of a sector say.
    pub(super) fn of(s: &Settings) -> Around {
        Around {
            axis: DVec3::AXES[s.count("axis")],
            sectors: s.count("sectors"),
        }
    }
}

/// The one body of a sector with everything on it.
pub(super) struct SectorCase<'a> {
    pub structure: Structure<'a>,
    /// Loads that push on faces or warm: the cuts say how the sector goes on.
    pub loads: Vec<Load>,
    /// Its item, when the analysis lists its bodies.
    pub bodies: Vec<ItemId>,
    faces: On<'a>,
}

/// Where the faces a load names are looked for.
enum On<'a> {
    Solid(&'a Shape),
    Bodies(Vec<Taking<'a>>),
}

impl On<'_> {
    fn faces(&self, a: &Analysis, item: &Item<Kept>) -> Vec<BodyFace> {
        let supports = a.with_groups(&item.supports, &item.groups);
        match self {
            On::Solid(solid) => {
                let own = faces(solid, &supports).into_iter();
                own.map(|face| BodyFace { body: 0, face }).collect()
            }
            On::Bodies(all) => {
                let found = supports.iter().filter_map(|s| face_among(all, s));
                found.map(|(body, face)| BodyFace { body, face }).collect()
            }
        }
    }

    fn solid(&self, body: usize) -> &Shape {
        match self {
            On::Solid(solid) => solid,
            On::Bodies(all) => all[body].solid,
        }
    }

    /// The faces of all Sector Cuts of the study.
    fn cuts(&self, a: &Analysis, study: &Study) -> Vec<Cut> {
        let own = |l: &&Item<Kept>| l.what.is_form(WHEEL.loads[0].id);
        let mut all: Vec<Cut> = (study.loads.iter().filter(own))
            .flat_map(|l| self.faces(a, l))
            .map(|f| Cut::of(self.solid(f.body), f.face))
            .collect();
        all.sort_by_key(|c| c.face);
        all.dedup_by_key(|c| c.face);
        all
    }

    fn sides(&self, job: &Job, around: Around) -> Result<[Vec<BodyFace>; 2], AnalysisError> {
        let all = self.cuts(job.a, job.study);
        if all.is_empty() {
            let why = "say with Sector Cuts along which faces the sector was cut out of its wheel";
            return Err(AnalysisError::Condition(why.into()));
        }
        sides(&all, around)
    }
}

impl<'a> SectorCase<'a> {
    pub(super) fn of_solid(job: &Job, solid: &'a Shape) -> Result<SectorCase<'a>, AnalysisError> {
        let (structure, loads) = single(job, job.study, solid)?;
        Ok(SectorCase {
            structure,
            loads: acting(loads),
            bodies: Vec::new(),
            faces: On::Solid(solid),
        })
    }

    /// The bodies of the analysis, of which there must be one.
    pub(super) fn of_bodies(
        job: &Job<'a>,
        meshes: &mut BodyMeshes,
    ) -> Result<SectorCase<'a>, AnalysisError> {
        let case = case_of(job.a, job.study, job.source, meshes.plan(job.a, job.study)?)?;
        if case.bodies.len() != 1 {
            let why = "a sector is one body: leave the others out, or unite them in the part";
            return Err(AnalysisError::Condition(why.into()));
        }
        Ok(SectorCase {
            structure: case.structure,
            loads: acting(case.loads),
            bodies: case.bodies,
            faces: On::Bodies(taking(job.a, job.source)),
        })
    }

    pub(super) fn faces(&self, job: &Job, item: &Item<Kept>) -> Vec<BodyFace> {
        self.faces.faces(job.a, item)
    }

    /// The cut faces of the study's Sector Cuts, those a turn by one sector
    /// brings onto others first.
    pub(super) fn sides(
        &self,
        job: &Job,
        around: Around,
    ) -> Result<[Vec<BodyFace>; 2], AnalysisError> {
        self.faces.sides(job, around)
    }
}

/// Why the cuts of the study on the single `solid` do not make a wheel.
pub(super) fn refusal(job: &Job, solid: &Shape, around: Around) -> Option<AnalysisError> {
    On::Solid(solid).sides(job, around).err()
}

/// The two sides of the sector `solid` of `study`, which are to have the same
/// surface mesh; `None` when it is no study of a sector.
pub(crate) fn sides_alike(a: &Analysis, study: &Study, solid: &Shape) -> Option<Turned> {
    let form = study.kind.form().filter(|_| study.kind.is_on_sector())?;
    pairs(&On::Solid(solid).cuts(a, study), Around::of(&form.settings))
}

fn acting(loads: Vec<Load>) -> Vec<Load> {
    let acts = |l: &Load| !matches!(l, Load::Gravity { .. });
    loads.into_iter().filter(acts).collect()
}
