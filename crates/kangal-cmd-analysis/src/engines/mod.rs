// SPDX-License-Identifier: AGPL-3.0-or-later
//! How each kind of study is computed (docs/design/study-kinds.md): what
//! the document says is turned into a case of `kangal-analysis`, and what comes
//! back into the numbers and fields of a solution. One file for each kind;
//! the run itself is in analysis_run.rs.

pub(crate) mod adjoint;
pub(crate) mod behaviour;
mod body_warmth;
pub(crate) mod breaking;
mod brought;
mod by_place;
mod laid;
pub(crate) use by_place::least_reserve;
mod boiling_walls;
mod combined;
mod cooling_items;
pub(crate) mod courses;
mod detail;
pub(crate) mod fatigue;
mod fatigue_loading;
mod fatigue_notch;
mod fatigue_places;
mod fatigue_rules;
mod fatigue_run;
pub(crate) mod fatigue_words;
pub(crate) mod field_finer;
pub(crate) mod finer;
mod flow;
mod frequency;
mod frequency_adjoint;
mod heat;
mod heat_adjoint;
mod heat_current;
mod heat_flow;
mod heat_loads;
mod heat_losses;
pub(crate) mod heat_material;
mod heat_more;
mod heat_places;
mod heat_said;
mod heat_walls;
pub(crate) mod heat_whom;
mod impact;
pub(crate) mod loaded;
pub(crate) mod made_of;
mod nonlinear;
pub(crate) mod plies;
mod pushes;
mod residual;
pub(crate) mod response;
pub(crate) mod room_courses;
pub(crate) mod rotor;
mod sliced;
pub(crate) mod special;
mod static_adjoint;
mod static_case;
pub(crate) mod temperatures;
pub(crate) mod turning_axis;
pub(crate) mod warm_course;

pub(crate) use flow::{
    faces, more_of, not_from_mesh, passes, step as flow_step, unused_sizes, Sizes,
};
pub(crate) use nonlinear::Earlier;

use crate::analysis::{
    Analysis, ElementOrder, Input, ItemId, JointValue, RoundValue, Solution, SolvedBody, Study,
    StudyKind, Values,
};
use crate::analysis_bodies::{is_structure, material_of_body, taking, Taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_brought::Brought;
use crate::analysis_fields::Fields;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_source::Source;
use crate::analysis_state::material;
use crate::build::Shape;
use crate::commands::study_feeds::ROOM;
use crate::material::Material;
use crate::progress;
use kangal_analysis::finer::Judged;
use kangal_analysis::{AnalysisError, Meshed, Watch};
use std::borrow::Cow;
use std::sync::{Arc, Mutex};

/// What a study gave.
pub(crate) struct Computed {
    pub values: Values,
    pub fields: Fields,
    pub elements: usize,
    /// The meshes of the bodies a refinement ended with, in their order;
    /// none when it is that of the study.
    pub meshes: Vec<Meshed>,
    pub parts: Parts,
}

/// What a solution says of its bodies and connections; nothing for a single
/// solid.
#[derive(Default)]
pub(crate) struct Parts {
    pub bodies: Vec<SolvedBody>,
    pub joints: Vec<JointValue>,
    pub notes: Vec<String>,
}

pub(crate) type Outcome = Result<Computed, AnalysisError>;

/// A result of another study that goes into the one computed.
pub(crate) struct Fed<'a> {
    pub input: &'a Input,
    pub solution: &'a Solution,
    pub fields: Arc<Fields>,
}

/// The study to compute and what it is computed from.
pub(crate) struct Job<'a> {
    pub a: &'a Analysis,
    pub study: &'a Study,
    pub source: &'a Source,
    /// In the order of its inputs; after them the temperatures of the static
    /// case it is about.
    pub fed: Vec<Fed<'a>>,
    /// Of a single solid: the meshes of the studies whose results go from one
    /// mesh to another ([`Job::carried_from`]).
    pub meshes_from: Vec<(ItemId, Arc<Meshed>)>,
    /// Results of other analyses that load it, or the static case it is
    /// about.
    pub brought: Vec<&'a Brought>,
    /// What the study itself gave last, whatever was changed since, for one that goes on from
    /// it.
    pub last: Option<Arc<Fields>>,
    /// Of a nonlinear case that goes by steps: what a run with fewer of them
    /// left behind.
    pub earlier: Option<Earlier<'a>>,
    /// Of a kind that makes its own mesh finer: what each mesh gave.
    pub rounds: Mutex<Vec<RoundValue>>,
    pub telling: Telling,
}

/// Where the progress of a study stands in that of the whole run.
pub(crate) struct Telling {
    /// What the user reads meanwhile.
    pub line: String,
    /// The stages before its solution.
    pub before: usize,
}

impl Telling {
    /// So much (0 to 1) of a solution of `stages` stages is done; false when
    /// the user stopped it.
    pub(crate) fn part(&self, done: f64, stages: usize) -> bool {
        let own = (done * stages.saturating_sub(1) as f64) as usize;
        progress::feature(
            self.before + own,
            &format!("{}, {:.0} %", self.line, 100.0 * done),
        )
    }
}

impl Job<'_> {
    /// Has the mesh of the study parabolic elements?
    pub(crate) fn parabolic(&self) -> bool {
        self.a.mesh_of(self.study).order == ElementOrder::Parabolic
    }

    /// The material of the single solid.
    pub(crate) fn material(&self) -> Result<Cow<'_, Material>, AnalysisError> {
        const NONE: AnalysisError = AnalysisError::BadInput("the material");
        material(self.a, self.study, self.source).ok_or(NONE)
    }
}

impl<'a> Job<'a> {
    /// The work on `study` outside of a run, to look at it before it is computed.
    pub(crate) fn by_itself(a: &'a Analysis, study: &'a Study, source: &'a Source) -> Job<'a> {
        Job {
            a,
            study,
            source,
            fed: Vec::new(),
            meshes_from: Vec::new(),
            brought: Vec::new(),
            last: None,
            earlier: None,
            rounds: Mutex::default(),
            telling: Telling {
                line: String::new(),
                before: 0,
            },
        }
    }

    /// The work on the `study` it is about by itself, without what goes into
    /// it from others of the analysis.
    pub(crate) fn about(&self, study: &'a Study) -> Job<'a> {
        Job {
            a: self.a,
            study,
            source: self.source,
            fed: Vec::new(),
            meshes_from: Vec::new(),
            brought: self.brought.clone(),
            last: None,
            earlier: None,
            rounds: Mutex::default(),
            telling: Telling {
                line: self.telling.line.clone(),
                before: self.telling.before,
            },
        }
    }

    /// The same study by itself in `a`, a copy of its analysis, on `source`, another
    /// design; none: it is not there.
    pub(crate) fn again<'b>(&self, a: &'b Analysis, source: &'b Source) -> Option<Job<'b>> {
        Some(Job {
            a,
            study: a.study(self.study.id)?,
            source,
            fed: Vec::new(),
            meshes_from: Vec::new(),
            brought: Vec::new(),
            last: None,
            earlier: None,
            rounds: Mutex::default(),
            telling: Telling {
                line: self.telling.line.clone(),
                before: self.telling.before,
            },
        })
    }

    /// The temperature the materials are taken at, K.
    pub(crate) fn kelvin(&self) -> f64 {
        self.a.temperature.unwrap_or(ROOM) + ZERO_CELSIUS
    }

    /// The bodies the study is about, with their materials.
    pub(crate) fn bodies(&self) -> Result<Vec<BodyOf<'a>>, AnalysisError> {
        bodies_of(self.a, self.study, self.source)
    }

    /// The materials of the bodies, in their order.
    pub(crate) fn materials(&self) -> Vec<Cow<'a, Material>> {
        let on = taking(self.a, self.source);
        let of = |t: &Taking| material_of_body(self.a, self.study, self.source, t.entry);
        on.iter().filter_map(of).collect()
    }
}

/// The bodies `study` is about, with their materials.
pub(crate) fn bodies_of<'a>(
    a: &'a Analysis,
    study: &'a Study,
    source: &'a Source,
) -> Result<Vec<BodyOf<'a>>, AnalysisError> {
    if is_structure(a) {
        let of = |t: Taking<'a>| BodyOf {
            id: Some(t.entry.id),
            name: &t.entry.name,
            solid: t.solid,
            material: material_of_body(a, study, source, t.entry),
        };
        let all: Vec<_> = taking(a, source).into_iter().map(of).collect();
        return match all.is_empty() {
            true => Err(AnalysisError::Condition("no body takes part".into())),
            false => Ok(all),
        };
    }
    const NONE: AnalysisError = AnalysisError::BadInput("the solid");
    let shown = a.mesh_of(study).body;
    Ok(vec![BodyOf {
        id: None,
        name: &source.link.name,
        solid: source.solid(shown).ok_or(NONE)?,
        material: material(a, study, source),
    }])
}

/// The elastic values of `m` as the engine takes them.
pub(crate) fn elastic(m: &Material) -> kangal_analysis::Material {
    kangal_analysis::Material {
        young: m.young_modulus,
        poisson: m.poisson_ratio,
    }
}

/// `fields` with the faces of the solids their skin lies on; `meshes` are
/// those of the bodies, in their order.
pub(crate) fn on_faces(mut fields: Fields, meshes: &[&Meshed]) -> Fields {
    let faces: Vec<Vec<u32>> = meshes.iter().map(|m| m.skin_faces()).collect();
    fields.sort_by_face(&faces);
    fields
}

/// A kind computed on the mesh of its bodies.
pub(crate) trait OnMesh: Sync {
    /// How long the progress of `study` is without the mesh, in stages.
    fn stages(&self, _study: &Study) -> usize {
        1
    }

    /// Why `job` on the single `solid` gives no result, as far as it can be
    /// told before the mesh is made: meshing takes much longer.
    fn refusal(&self, _job: &Job, _solid: &Shape) -> Option<AnalysisError> {
        None
    }

    /// Does it make finer meshes itself when its study asks for them? Else
    /// `finer.rs` does, with what [`OnMesh::judge`] says.
    fn refines_itself(&self) -> bool {
        false
    }

    /// How wrong `out`, computed on the meshes `on`, is in each element, and
    /// what of it has to stand still. Only of the kinds that refine
    /// (`Kind::refines`).
    fn judge(
        &self,
        _job: &Job,
        _place: finer::Place,
        _on: &[&Meshed],
        _out: &Computed,
        _watch: &mut Watch,
    ) -> Result<Judged, AnalysisError> {
        Ok(Judged::default())
    }

    /// On the mesh of a single solid.
    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome;

    /// On several bodies, whose meshes come from `meshes`.
    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome;
}

/// A body of a study, as a kind with a mesh of its own takes it.
#[derive(Clone)]
pub(crate) struct BodyOf<'a> {
    /// The item it is in the analysis; none for a single solid.
    pub id: Option<ItemId>,
    pub name: &'a str,
    pub solid: &'a Shape,
    pub material: Option<Cow<'a, Material>>,
}

/// A kind that makes its own mesh or grid of the bodies.
pub(crate) trait OnBodies: Sync {
    /// How long the progress of `study` is, in stages.
    fn stages(&self, _study: &Study) -> usize {
        2
    }

    /// What `job` will cost, in words, for one that can take long; `None`:
    /// nothing to say, or it cannot be computed as it is.
    fn foretold(&self, _job: &Job, _bodies: &[BodyOf]) -> Option<String> {
        None
    }

    /// Does it take the temperature of a study of heat as the mean of each
    /// body? Then it gets the meshes of that study.
    fn is_warmed_by_body(&self) -> bool {
        false
    }

    /// On `bodies`: those of the analysis that take part, or its single
    /// solid; at least one, but none for a kind of numbers alone
    /// (`Basis::Numbers`).
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome;
}

/// How a kind is computed.
#[derive(Clone, Copy)]
pub(crate) enum Engine {
    Mesh(&'static dyn OnMesh),
    /// On a mesh or grid of its own.
    Own(&'static dyn OnBodies),
    /// From the solutions that go into it alone.
    Solutions(fn(&Job) -> Outcome),
}

impl Engine {
    pub(crate) fn of(study: &Study) -> Engine {
        if study.slice.is_some() {
            return Engine::Own(&sliced::SliceEngine);
        }
        match study.kind {
            StudyKind::Static => Engine::Mesh(&static_case::StaticEngine),
            StudyKind::Nonlinear(_) => Engine::Mesh(&nonlinear::NonlinearEngine),
            StudyKind::Drop(_) | StudyKind::Impact(_) => Engine::Mesh(&impact::ImpactEngine),
            StudyKind::Frequency { .. } => Engine::Mesh(&frequency::FrequencyEngine),
            StudyKind::FlowThrough(_) | StudyKind::FlowAround(_) => Engine::Own(&flow::FlowEngine),
            StudyKind::Combined => Engine::Solutions(combined::add_up),
            StudyKind::Buckling { .. } => Engine::Mesh(&loaded::BucklingEngine),
            StudyKind::Fatigue(_) => Engine::Solutions(fatigue::life),
            StudyKind::Rotor(_) => Engine::Mesh(&rotor::RotorEngine),
            StudyKind::Harmonic(_)
            | StudyKind::Random(_)
            | StudyKind::Shock(_)
            | StudyKind::MotionOverTime(_) => Engine::Mesh(&response::ResponseEngine),
            StudyKind::Form(f) => crate::forms::window(f.of).engine,
            StudyKind::HeatSteady | StudyKind::HeatOverTime(_) => Engine::Mesh(&heat::HeatEngine),
        }
    }

    /// How long the progress of `study` is without the mesh, in stages.
    pub(crate) fn stages(study: &Study) -> usize {
        match Engine::of(study) {
            Engine::Mesh(engine) => finer::stages(engine, study),
            Engine::Own(engine) => field_finer::stages(engine.stages(study), study),
            Engine::Solutions(_) => 1,
        }
    }
}
