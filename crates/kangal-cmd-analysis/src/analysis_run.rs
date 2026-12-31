// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compute (docs/design/analysis-document.md, "Compute"): runs studies of
//! the analysis document as one long operation with the stages as its
//! progress, each after those whose results go into it, and stores the
//! numbers with the stamp of what they were computed from. Studies on the
//! same mesh are computed on one mesh, which is kept for the next run. How
//! a kind of study is computed is in `engines/`; which are computed in a
//! process of their own, and how, in `apart/`.

use crate::analysis::{
    Analysis, Basis, FlowBegins, Flowing, Input, ItemId, RoundValue, Solution, Study, LOADED,
    SOLVED,
};
use crate::analysis_bodies::{is_structure, mesh_with_groups};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_brought::Brought;
use crate::analysis_case::mesh_spec_of;
use crate::analysis_fields::Fields;
use crate::analysis_made_of::made_of;
use crate::analysis_mesh_words as words;
use crate::analysis_rules::taken_by_themselves;
use crate::analysis_sensors::beside;
use crate::analysis_source::{Source, Sources};
use crate::analysis_state::{
    current_solution, mesh_stamp, missing, stamp, status, Missing, Status,
};
use crate::apart::{self, Answer, Given, StudyJob, Went};
use crate::build::Shape;
use crate::command::{readable, Cx};
use crate::design_bench::in_order;
use crate::doc::FeatureId;
use crate::engines::courses::followed;
use crate::engines::finer;
use crate::engines::{Computed, Earlier, Engine, Fed, Job, Outcome, Telling};
use crate::i18n::{tr, Lang};
use crate::mesh_doubts;
use crate::options::Options;
use crate::picture::Words;
use crate::progress;
use crate::runs::past::Past;
use crate::solution_quality::peaks;
use crate::told_before::Clock;
use kangal_analysis::{AnalysisError, MeshError, Meshed, Stage, Watch};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

/// The studies of `ids` that can be computed, each after those whose
/// solutions go into it: one that takes results also when these are only
/// computed in the same run.
pub(crate) fn computable(a: &Analysis, ids: &[ItemId], sources: &Sources) -> Vec<ItemId> {
    let mut out: Vec<ItemId> = Vec::new();
    loop {
        let before = out.len();
        for s in ids.iter().filter_map(|id| a.study(*id)) {
            // Those that answer each other go together or not at all.
            let ring = a.ring_of(s.id);
            if out.contains(&s.id) || !ring.iter().all(|id| ids.contains(id)) {
                continue;
            }
            let members: Vec<&Study> = ring.iter().filter_map(|id| a.study(*id)).collect();
            let in_run = |name: &String| {
                let from = a.studies.iter().find(|f| f.name == *name);
                from.is_some_and(|f| out.contains(&f.id) || ring.contains(&f.id))
            };
            let is_ready = |s: &&Study| {
                let mut lacks = missing(a, s, sources).into_iter();
                lacks.all(|m| matches!(&m, Missing::Input(name) if in_run(name)))
            };
            // Whatever else of the run goes into it comes first. One that is up to
            // date but cannot be computed again gives what it has.
            let stays = |id| {
                let from = a.study(id).filter(|f| f.not_taken().next().is_some());
                from.is_some_and(|f| status(a, f, sources) == Status::UpToDate)
            };
            let waits = |i: &Input| {
                let there = out.contains(&i.from) || ring.contains(&i.from);
                ids.contains(&i.from) && !there && !stays(i.from)
            };
            let ready = members.iter().all(is_ready);
            if ready && !members.iter().any(|s| s.inputs.iter().any(waits)) {
                out.extend(ring);
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

#[path = "analysis_rounds.rs"]
mod rounds;
pub(crate) use rounds::ring_with;
use rounds::{study_is_alone, whole_rings};

const GONE: &str = "a case it is made of has no fields: compute that one again";

/// A study that gave a solution.
struct Done {
    study: ItemId,
    solution: Solution,
    fields: Arc<Fields>,
}

/// Why a study gave none.
enum Why {
    Here(AnalysisError),
    /// Said by the process it was computed in, or of it.
    Apart(apart::Failed),
}

impl Why {
    fn is_limit(&self) -> bool {
        match self {
            Why::Here(why) => why.is_limit(),
            Why::Apart(why) => why.is_limit,
        }
    }
}

/// What a study may use of its run while it is computed, and what it leaves.
struct Lent<'r, 'a> {
    meshes: &'r mut BTreeMap<String, Result<Arc<Meshed>, AnalysisError>>,
    body_meshes: &'r mut BodyMeshes<'a>,
    last_mesh: &'r mut Option<(String, Arc<Meshed>)>,
    rounds: &'r mut Vec<RoundValue>,
}

/// A run: the meshes it has, what came out so far and how far it is.
pub(crate) struct Run<'a> {
    a: &'a Analysis,
    source: &'a Source,
    /// What was computed before.
    sources: &'a Sources,
    options: &'a Options,
    /// The meshes of a single solid by their stamps: the one of the last
    /// run, then those made now. One that fails is not tried again for the
    /// next study.
    meshes: BTreeMap<String, Result<Arc<Meshed>, AnalysisError>>,
    /// The one used last, to keep.
    last_mesh: Option<(String, Arc<Meshed>)>,
    /// Several bodies have a mesh each.
    body_meshes: BodyMeshes<'a>,
    done: Vec<Done>,
    /// With the stamp and the reason.
    failed: Vec<(&'a Study, String, Why)>,
    /// The meshes refinements ended with, with the stamps of the solutions.
    refined: BTreeMap<ItemId, (String, Vec<Arc<Meshed>>)>,
    /// What the meshes of the refinement gave that ended last.
    rounds: Vec<RoundValue>,
    /// What each study took, and the time of the one at work.
    past: Vec<Past>,
    clock: Clock,
    /// What comes back in this round, by the study it goes into and the one it
    /// is of.
    back: Vec<(ItemId, ItemId, Arc<Fields>)>,
    /// Which round of studies that answer each other this is, for the words
    /// of the progress.
    round: String,
    /// The stages finished, and all of them.
    before: usize,
    total: usize,
    is_counted: bool,
}

impl<'a> Run<'a> {
    /// Of `studies` of `a` on `source`, going on from the results and meshes
    /// in `sources`.
    pub(crate) fn new(
        a: &'a Analysis,
        source: &'a Source,
        sources: &'a Sources,
        options: &'a Options,
        studies: &[&'a Study],
    ) -> Run<'a> {
        // Of a single solid there may be several, brought there for other designs.
        let alone = (sources.body_meshes.iter()).filter(|_| !is_structure(a));
        let kept = (sources.mesh.iter().cloned())
            .chain(alone.map(|(k, m)| (k.clone(), m.clone())))
            .collect();
        Run::with_meshes(a, source, sources, options, studies, kept)
    }

    /// [`Run::new`] with these `meshes` of its single solid, by their stamps.
    pub(crate) fn with_meshes(
        a: &'a Analysis,
        source: &'a Source,
        sources: &'a Sources,
        options: &'a Options,
        studies: &[&'a Study],
        meshes: Vec<(String, Arc<Meshed>)>,
    ) -> Run<'a> {
        let kept = meshes.into_iter().map(|(k, m)| (k, Ok(m)));
        let mut run = Run {
            a,
            source,
            sources,
            options,
            meshes: kept.collect(),
            last_mesh: None,
            body_meshes: BodyMeshes::new(a, source, &sources.body_meshes),
            done: Vec::new(),
            failed: Vec::new(),
            refined: BTreeMap::new(),
            rounds: Vec::new(),
            past: Vec::new(),
            clock: Clock::default(),
            back: Vec::new(),
            round: String::new(),
            before: 0,
            total: 0,
            is_counted: studies.iter().all(|s| s.refine.is_none()),
        };
        let solving: usize = studies.iter().map(|s| Engine::stages(s)).sum();
        run.total = run.meshes_lacking(studies) + solving;
        run
    }

    /// How many meshes `studies` still need.
    fn meshes_lacking(&self, studies: &[&Study]) -> usize {
        let on_mesh = studies.iter().copied().filter(|s| s.needs_mesh());
        if is_structure(self.a) {
            return self.body_meshes.lacking(self.a, on_mesh);
        }
        let mut new: Vec<_> = on_mesh
            .map(|s| mesh_stamp(self.a, s, self.source))
            .filter(|s| !self.meshes.contains_key(s))
            .collect();
        new.sort_unstable();
        new.dedup();
        new.len()
    }

    /// The solution of study `id` as another one takes it: of this run, else
    /// the one it has. One that failed in this run keeps no older values.
    fn fed<'s>(&'s self, input: &'s Input) -> Option<Fed<'s>> {
        if let Some(d) = self.done.iter().find(|d| d.study == input.from) {
            return Some(Fed {
                input,
                solution: &d.solution,
                fields: d.fields.clone(),
            });
        }
        let from = self.a.study(input.from)?;
        if self.failed.iter().any(|f| f.0.id == from.id) {
            return None;
        }
        let now = stamp(self.a, from, self.source);
        Some(Fed {
            input,
            solution: from.solution.as_ref()?,
            fields: self.sources.fields(from.id, &now)?,
        })
    }

    /// The meshes the refinement of `study` ended with; `None`: it stands on
    /// that of its settings.
    fn refined_of(&self, study: &Study) -> Option<Vec<Arc<Meshed>>> {
        study.refine?;
        if self.done.iter().any(|d| d.study == study.id) {
            return self.refined.get(&study.id).map(|r| r.1.clone());
        }
        let (of, meshes) = self.sources.refined.get(&study.id)?;
        (*of == stamp(self.a, study, self.source)).then(|| meshes.clone())
    }

    /// The fields `study` had before it was changed, when it goes on from them.
    fn flow_before(&self, study: &Study) -> Option<Arc<Fields>> {
        let goes_on = |f: Flowing| f.begins == FlowBegins::Last;
        study.kind.flowing().filter(|f| goes_on(*f))?;
        Some(self.sources.results.get(&study.id)?.1.clone())
    }

    /// The stages of all studies, when they are known: a mesh that refines
    /// itself ends when it is good enough.
    pub(crate) fn counted(&self) -> Option<usize> {
        self.is_counted.then_some(self.total)
    }

    /// Computes `study`; false when the user stopped it.
    fn compute(&mut self, study: &'a Study) -> bool {
        // One that others answer was computed with the first of them.
        let is_done = self.done.iter().any(|d| d.study == study.id)
            || self.failed.iter().any(|f| f.0.id == study.id);
        if is_done && !study_is_alone(self.a, study) {
            return true;
        }
        // All of a ring go by the name of the last one.
        let last = self.a.ring_of(study.id).pop();
        let study = last.and_then(|id| self.a.study(id)).unwrap_or(study);
        if let Some(went_on) = self.compute_apart(study) {
            return went_on;
        }
        let beside = apart::WITNESS.get().zip(self.job_of(study));
        let went_on = self.compute_here(study);
        if let Some((look, job)) = beside.filter(|_| went_on) {
            let done = self.done.last().filter(|d| d.study == study.id);
            look(job, done.map(|d| (&d.solution, &*d.fields)));
        }
        went_on
    }

    /// Computes `study` in this process, with those that answer it; false when
    /// the user stopped it.
    pub(crate) fn compute_here(&mut self, study: &'a Study) -> bool {
        match study_is_alone(self.a, study) {
            true => self.compute_once(study),
            false => self.compute_ring(study),
        }
    }

    fn compute_once(&mut self, study: &'a Study) -> bool {
        let now = stamp(self.a, study, self.source);
        let new_meshes = self.meshes_lacking(&[study]);
        let goes_on = self.earlier(study).is_some() || self.last_of(study.id).is_some();
        self.clock = Clock::begin();
        let outcome = self.solve(study, new_meshes);
        self.before += Engine::stages(study) + new_meshes;
        match outcome {
            Ok(computed) => {
                // One that went on from an earlier run says nothing of a whole.
                let took = self.clock.took(self.a, study, self.source, &computed);
                self.past.extend(took.filter(|_| !goes_on));
                self.keep(study, now, computed);
            }
            Err(AnalysisError::Stopped) => return false,
            Err(why) => self.failed.push((study, now, Why::Here(why))),
        }
        true
    }

    /// What comes from other analyses into `study`, or into the study it is
    /// about.
    fn brought(&self, study: &Study) -> Vec<&'a Brought> {
        let about = [LOADED, SOLVED]
            .into_iter()
            .find_map(|what| study.input(what));
        let about = about.map(|i| i.from);
        let ids = std::iter::once(study.id).chain(about);
        let own = ids.filter_map(|id| self.sources.brought.get(&id));
        own.flatten().collect()
    }

    /// What a run of `study` with the first of its steps alone left behind,
    /// when all else is as it was then.
    fn earlier<'s>(&self, study: &'s Study) -> Option<Earlier<'s>> {
        let (_, fields) = self.sources.results.get(&study.id)?;
        let state = fields.steps.last()?.going_on.clone()?;
        let values = study.solution.as_ref()?.as_nonlinear()?;
        let holds = study.goes_by_steps()
            && state.steps < study.steps.len()
            && stamp(self.a, &study.up_to_step(state.steps), self.source) == state.stamp;
        holds.then(|| Earlier {
            values,
            fields: fields.clone(),
            state,
        })
    }

    fn solve(&mut self, study: &'a Study, new_meshes: usize) -> Outcome {
        // What loads follow comes into a copy, which has the same faces and
        // so the same meshes; also into the static case it is about.
        let about = study.input(LOADED).and_then(|i| self.a.study(i.from));
        let following = std::iter::once(study).chain(about);
        let own = followed(self.a, following, |i| self.fed(i))?;
        let a = own.as_ref().unwrap_or(self.a);
        kangal_analysis::solved::begin();
        // The meshes are lent out while the rest of the run is read.
        let mut meshes = std::mem::take(&mut self.meshes);
        let mut body_meshes = std::mem::take(&mut self.body_meshes);
        let mut last_mesh = None;
        let mut rounds = Vec::new();
        let back: Vec<Input> = study.back.iter().map(|b| b.input()).collect();
        let fed: Option<Vec<Fed>> = (study.inputs.iter())
            .chain(self.a.warmth_behind(study))
            .map(|i| self.fed(i))
            .chain(back.iter().filter_map(|i| self.fed_back(study, i)))
            .collect();
        let mut told = Vec::new();
        let outcome: Outcome = match fed {
            None => Err(AnalysisError::Condition(GONE.into())),
            Some(fed) => {
                let job = Job {
                    a,
                    study: a.study(study.id).unwrap_or(study),
                    source: self.source,
                    fed,
                    meshes_from: Vec::new(),
                    brought: self.brought(study),
                    last: self.flow_before(study),
                    earlier: self.earlier(study),
                    rounds: Mutex::default(),
                    telling: Telling {
                        line: format!(
                            "{}{}: {}",
                            study.name,
                            self.round,
                            tr(self.options.language, "ana_stage_solve")
                        ),
                        before: self.before + new_meshes,
                    },
                };
                let on = Lent {
                    meshes: &mut meshes,
                    body_meshes: &mut body_meshes,
                    last_mesh: &mut last_mesh,
                    rounds: &mut rounds,
                };
                told = crate::nothing_acts::notes(&job);
                match crate::forms::told_first::refusal(&job, self.options.language) {
                    Some(why) => Err(why),
                    None => self.engine(job, on),
                }
            }
        };
        (self.meshes, self.body_meshes) = (meshes, body_meshes);
        // Also those that were there before.
        last_mesh
            .iter()
            .for_each(|m| kangal_analysis::solved::meshed(&m.1));
        if is_structure(self.a) && study.needs_mesh() {
            for (_, mesh) in self.body_meshes.ready(self.a, study) {
                kangal_analysis::solved::meshed(&mesh);
            }
        }
        self.last_mesh = last_mesh.or(self.last_mesh.take());
        self.rounds = rounds;
        let mut computed = outcome?;
        (computed.parts.notes).extend(told);
        (computed.parts.notes).extend(kangal_analysis::solved::told());
        crate::whole_fields::check(&computed.fields)?;
        Ok(computed)
    }

    fn engine(&self, mut job: Job, on: Lent) -> Outcome {
        let Lent {
            meshes,
            body_meshes,
            last_mesh,
            rounds,
        } = on;
        let study = job.study;
        let mut index = self.before;
        let mut watch = Watch {
            stage: &mut |s| {
                self.clock.stage(s);
                let key = match s {
                    Stage::Mesh => "ana_stage_mesh",
                    Stage::Solve => "ana_stage_solve",
                    Stage::Stress => "ana_stage_stress",
                };
                let words = tr(self.options.language, key);
                let line = format!("{}{}: {words}", study.name, self.round);
                index += 1;
                progress::feature(index - 1, &line)
            },
            stopped: progress::cancelled,
        };
        let engine = match Engine::of(study) {
            Engine::Solutions(add_up) => return add_up(&job),
            Engine::Own(engine) => {
                // One of numbers alone goes without a body.
                let bodies = match study.kind.about().basis {
                    Basis::Numbers => Vec::new(),
                    _ => job.bodies()?,
                };
                if engine.is_warmed_by_body() {
                    let from = job.temperatures().map(|f| f.input.from);
                    if let Some(from) = from.and_then(|id| self.a.study(id)) {
                        let all = self.meshes_behind(from, meshes, body_meshes, &mut watch)?;
                        let all = all.into_iter().map(|m| (from.id, m));
                        job.meshes_from = all.collect();
                    }
                }
                let out = engine.compute(&job, &bodies, &mut watch);
                *rounds = job.rounds.into_inner().unwrap_or_default();
                return out;
            }
            Engine::Mesh(engine) => engine,
        };
        if is_structure(self.a) {
            for from in job.carried_from() {
                let own = self.refined_of(from).unwrap_or_default();
                body_meshes.put_instead(from.id, own);
            }
            return finer::on_bodies(engine, &mut job, body_meshes, &mut watch, rounds);
        }
        const NONE: AnalysisError = AnalysisError::BadInput("the solid");
        let solid = self.source.solid(self.a.mesh_of(study).body).ok_or(NONE)?;
        if let Some(why) = engine.refusal(&job, solid) {
            return Err(why);
        }
        for from in job.carried_from() {
            let last = self.refined_of(from).and_then(|m| m.first().cloned());
            // A detail and the whole it is cut out of are bodies of their own.
            let of = self.source.solid(self.a.mesh_of(from).body).ok_or(NONE)?;
            let mesh = match last {
                Some(mesh) => mesh,
                None => self.mesh(from, of, meshes, &mut watch)?.1,
            };
            job.meshes_from.push((from.id, mesh));
        }
        let (of_mesh, meshed) = self.mesh(study, solid, meshes, &mut watch)?;
        *last_mesh = Some((of_mesh, meshed.clone()));
        let mesh = mesh_with_groups(self.a, self.a.mesh_of(study));
        let on = finer::OnSolid {
            solid,
            meshed: &meshed,
            spec: mesh_spec_of(self.a, study, &mesh, solid, self.source),
        };
        finer::on_solid(engine, &mut job, &on, &mut watch, rounds)
    }

    /// The meshes the solution of `from` stands on, one for each body.
    fn meshes_behind(
        &self,
        from: &Study,
        meshes: &mut BTreeMap<String, Result<Arc<Meshed>, AnalysisError>>,
        body_meshes: &mut BodyMeshes,
        watch: &mut Watch,
    ) -> Result<Vec<Arc<Meshed>>, AnalysisError> {
        if let Some(own) = self.refined_of(from) {
            return Ok(own);
        }
        if is_structure(self.a) {
            return body_meshes.make(self.a, from, None, watch);
        }
        const NONE: AnalysisError = AnalysisError::BadInput("the solid");
        let solid = self.source.solid(self.a.mesh_of(from).body).ok_or(NONE)?;
        let (_, mesh) = self.mesh(from, solid, meshes, watch)?;
        Ok(vec![mesh])
    }

    /// The mesh of `study` on the single `solid`, with its stamp.
    fn mesh(
        &self,
        study: &Study,
        solid: &Shape,
        meshes: &mut BTreeMap<String, Result<Arc<Meshed>, AnalysisError>>,
        watch: &mut Watch,
    ) -> Result<(String, Arc<Meshed>), AnalysisError> {
        let of_mesh = mesh_stamp(self.a, study, self.source);
        let made = meshes.entry(of_mesh.clone()).or_insert_with(|| {
            let mesh = mesh_with_groups(self.a, self.a.mesh_of(study));
            let spec = mesh_spec_of(self.a, study, &mesh, solid, self.source);
            kangal_analysis::mesh(&solid.solid, &spec, watch).map(Arc::new)
        });
        Ok((of_mesh, made.clone()?))
    }

    /// That bodies of `study` were computed in a simpler shape than drawn.
    fn simpler_notes(&self, study: &Study) -> Vec<String> {
        if !study.needs_bodies() {
            return Vec::new();
        }
        let shown: Vec<FeatureId> = match is_structure(self.a) {
            true => {
                let taking = crate::analysis_bodies::taking(self.a, self.source);
                taking.iter().map(|t| t.solid.feature).collect()
            }
            false => {
                let one = self.source.solid(self.a.mesh_of(study).body);
                one.map(|s| s.feature).into_iter().collect()
            }
        };
        (self.source).simpler_notes(&shown, self.options.language)
    }

    /// Keeps what `study` gave, computed from what `now` is the stamp of.
    fn keep(&mut self, study: &Study, now: String, computed: Computed) {
        let Computed {
            values,
            mut fields,
            elements,
            meshes,
            parts,
        } = computed;
        let (lang, format) = (
            self.options.language,
            self.options.reading_format().with_point(),
        );
        let words = Words {
            lang,
            format: &format,
        };
        let result = (&values, &fields, parts.bodies.as_slice());
        let mut notes = parts.notes;
        notes.extend(mesh_doubts::of_result(
            self.a,
            study,
            self.source,
            result,
            &words,
        ));
        notes.extend(self.simpler_notes(study));
        for note in &mut notes {
            *note = readable(note).into_owned();
        }
        let kept = fields.steps.last_mut().and_then(|s| s.going_on.as_mut());
        if let Some(state) = kept {
            let done = study.up_to_step(state.steps);
            Arc::make_mut(state).stamp = stamp(self.a, &done, self.source);
        }
        let looked = peaks::look(self.a, study, self.source, &parts.bodies, &fields);
        let solution = Solution {
            bodies: parts.bodies,
            joints: parts.joints,
            notes,
            peaks: looked,
            made_of: made_of(
                self.a,
                study,
                self.source,
                self.options.language,
                &self.options.reading_format().with_point(),
            ),
            rounds: std::mem::take(&mut self.rounds),
            ..Solution::new(now, fields.skin.nodes.len(), elements, values)
        };
        let meshes = meshes.into_iter().map(Arc::new).collect();
        self.put(study.id, solution, fields, meshes);
    }

    /// Puts a solution to those of the run; `refined` are the meshes its
    /// refinement ended with.
    fn put(
        &mut self,
        study: ItemId,
        solution: Solution,
        mut fields: Fields,
        refined: Vec<Arc<Meshed>>,
    ) {
        // A round before may have ended with other meshes.
        self.refined.remove(&study);
        if !refined.is_empty() {
            let of = solution.stamp.clone();
            self.refined.insert(study, (of, refined));
        }
        // A round before gave another one.
        self.done.retain(|d| d.study != study);
        if let Some(other) = self.done.last() {
            fields.share_skin(&other.fields);
        }
        self.done.push(Done {
            study,
            solution,
            fields: Arc::new(fields),
        });
    }

    /// What the run leaves behind.
    fn outcome(self) -> Ran {
        let failures = self.failed.iter();
        let unfinished = failures.clone().filter(|(_, _, why)| why.is_limit());
        let unfinished = unfinished.map(|(study, ..)| study.id).collect();
        let failed = failures.map(|(study, stamp, why)| {
            let text = match why {
                Why::Here(why) => {
                    log::warn!(target: "kangal_core::analysis", "not computed: {why}");
                    self.why(study, why)
                }
                Why::Apart(why) => why.text.clone(),
            };
            // As it is kept, for whoever reads it without the window too.
            let text = readable(&text).into_owned();
            (study.id, study.name.clone(), stamp.clone(), text)
        });
        Ran {
            failed: failed.collect(),
            unfinished,
            body_meshes: self.body_meshes.kept(),
            last_mesh: self.last_mesh,
            refined: self.refined,
            done: self.done,
            past: self.past,
        }
    }

    /// Why `study` failed, in words that name what is meant.
    fn why(&self, study: &Study, why: &AnalysisError) -> String {
        let (lang, format) = (
            self.options.language,
            self.options.reading_format().with_point(),
        );
        let body = self.body_meshes.failed(self.a, study);
        let shown = body.map(|b| b.shown).or(self.a.mesh_of(study).body);
        let solid = self.source.solid(shown);
        let ways = solid.filter(|_| matches!(why, AnalysisError::FreeToMove(_)));
        let ways = ways.and_then(|s| words::free_ways(lang, self.a, study, s));
        let text = ways.unwrap_or_else(|| {
            solid.map_or_else(
                || reason(lang, why),
                |solid| words::why(lang, why, solid, self.source, &format),
            )
        });
        body.map_or(text.clone(), |b| format!("{}: {text}", b.name))
    }
}

/// A study in a process of its own.
impl<'a> Run<'a> {
    /// Computes `study` in a worker; `None` when it is to be computed here,
    /// false when the user stopped it.
    fn compute_apart(&mut self, study: &'a Study) -> Option<bool> {
        if !apart::is_wanted(self.options, study) {
            return None;
        }
        let job = self.job_of(study)?;
        let ring = self.ring(study);
        let solving: usize = ring.iter().map(|s| Engine::stages(s)).sum();
        let stages = solving + self.meshes_lacking(&ring);
        let failed = match apart::compute(job, self.before, self.options.language) {
            Went::Here => return None,
            Went::Stopped => return Some(false),
            Went::Failed(why) => Some(why),
            Went::Done(answer) => self.take(study, *answer),
        };
        self.before += stages;
        if let Some(why) = failed {
            self.fail(study, why);
        }
        Some(true)
    }

    /// `study` with all it is computed from.
    pub(crate) fn job_of(&self, study: &Study) -> Option<StudyJob> {
        let given = self.given_to(study)?;
        let (a, source) = (self.a, self.source);
        Some(StudyJob::new(a, study, source, self.options, given))
    }

    /// What goes into `study` beside the part: the solutions of others, those of
    /// the study it is about too, and the meshes there are. `None`: a solution
    /// it needs has no fields, which is told where it is computed here.
    fn given_to(&self, study: &Study) -> Option<Given> {
        let ring = self.ring(study);
        let inside = |id: ItemId| ring.len() > 1 && ring.iter().any(|s| s.id == id);
        let about = study.input(LOADED).and_then(|i| self.a.study(i.from));
        let mut given = Given::default();
        let own = ring.iter().flat_map(|s| &s.inputs);
        let own = own.chain(self.a.warmth_behind(study));
        let own = own.filter(|i| !inside(i.from));
        let own: Vec<Fed> = own.map(|i| self.fed(i)).collect::<Option<_>>()?;
        let behind = about.iter().flat_map(|s| &s.inputs);
        for fed in own.into_iter().chain(behind.filter_map(|i| self.fed(i))) {
            let from = fed.input.from;
            if given.fed.iter().all(|f| f.0 != from) {
                given.fed.push((from, fed.solution.clone(), fed.fields));
            }
        }
        // Where the first round goes on from the last run, what that gave.
        for id in self.goes_on_from(&ring) {
            if let Some((solution, fields)) = self.last_of(id) {
                given.fed.push((id, solution.clone(), fields));
            }
        }
        let from = given.fed.iter().filter_map(|f| self.a.study(f.0));
        let last = from
            .clone()
            .filter_map(|s| Some((s.id, self.refined_of(s)?)));
        given.refined = last.collect();
        for on in from.chain(about).chain(ring.iter().copied()) {
            for mesh in self.meshes_of(on) {
                if given.meshes.iter().all(|m| m.0 != mesh.0) {
                    given.meshes.push(mesh);
                }
            }
        }
        let fed = given.fed.iter().map(|f| f.0);
        let mut meant: Vec<ItemId> = ring.iter().map(|s| s.id).chain(fed).collect();
        meant.sort_unstable();
        meant.dedup();
        for id in meant {
            let own = self.sources.brought.get(&id).into_iter().flatten();
            given.brought.extend(own.map(|b| (id, b.clone())));
        }
        // Last, for the study is no source of itself: only its fields go along.
        if let Some((fields, solution)) = self.flow_before(study).zip(study.solution.clone()) {
            given.fed.push((study.id, solution, fields));
        }
        // It can go on from what it gave with fewer steps.
        if let (Some(e), Some(solution)) = (self.earlier(study), &study.solution) {
            given.fed.push((study.id, solution.clone(), e.fields));
        }
        Some(given)
    }

    /// The meshes `study` can use that are there already.
    fn meshes_of(&self, study: &Study) -> Vec<(String, Arc<Meshed>)> {
        if is_structure(self.a) {
            return self.body_meshes.ready(self.a, study);
        }
        let of = mesh_stamp(self.a, study, self.source);
        let made = self.meshes.get(&of).and_then(|m| m.as_ref().ok());
        made.map(|m| (of.clone(), m.clone())).into_iter().collect()
    }

    /// Takes over what a worker gave for `study`; why, when it failed.
    fn take(&mut self, study: &Study, answer: Answer) -> Option<apart::Failed> {
        self.past.extend(answer.past);
        for (of, mesh) in answer.meshes {
            match is_structure(self.a) {
                true => self.body_meshes.put(of, mesh),
                false => {
                    self.meshes.insert(of, Ok(mesh));
                }
            }
        }
        if !is_structure(self.a) {
            let used = self.meshes_of(study).pop();
            self.last_mesh = used.or(self.last_mesh.take());
        }
        match answer.outcome {
            Ok((solution, fields)) => {
                for (id, solution, fields) in answer.others {
                    self.put(id, solution, Arc::unwrap_or_clone(fields), Vec::new());
                }
                let fields = Arc::unwrap_or_clone(fields);
                self.put(study.id, solution, fields, answer.refined);
                None
            }
            Err(why) => Some(why),
        }
    }

    /// In a worker: what came of study `id`, the one it computed, and of those
    /// that answer it, with the meshes that are not among the `known` ones.
    pub(crate) fn answer(self, id: ItemId, known: &[String]) -> Answer {
        // All that were made, of the studies its values are carried from too.
        let made = self.meshes.iter();
        let made: Vec<_> = made
            .filter_map(|(of, m)| Some((of.clone(), m.as_ref().ok()?.clone())))
            .collect();
        let mut ran = self.outcome();
        let meshes = ran.body_meshes.into_iter().chain(made);
        let own = ran.done.iter().position(|d| d.study == id);
        let outcome = match own.map(|at| ran.done.remove(at)) {
            Some(done) => Ok((done.solution, done.fields)),
            None => Err(apart::Failed {
                is_limit: !ran.unfinished.is_empty(),
                text: ran.failed.pop().map(|f| f.3).unwrap_or_default(),
            }),
        };
        let others = ran.done.into_iter();
        Answer {
            outcome,
            others: others.map(|d| (d.study, d.solution, d.fields)).collect(),
            meshes: meshes.filter(|(of, _)| !known.contains(of)).collect(),
            refined: ran.refined.into_values().flat_map(|r| r.1).collect(),
            past: ran.past.pop(),
        }
    }
}

/// What a run leaves behind.
struct Ran {
    done: Vec<Done>,
    /// The studies that failed: id, name, stamp and reason.
    failed: Vec<(ItemId, String, String, String)>,
    /// Those of them that only a limit or a stop ended.
    unfinished: BTreeSet<ItemId>,
    last_mesh: Option<(String, Arc<Meshed>)>,
    body_meshes: BTreeMap<String, Arc<Meshed>>,
    refined: BTreeMap<ItemId, (String, Vec<Arc<Meshed>>)>,
    past: Vec<Past>,
}

impl Ran {
    /// What a worker gave for `study`, without its meshes.
    fn without_part(study: &Study, was: String, answer: Answer) -> Ran {
        let mut ran = Ran {
            done: Vec::new(),
            failed: Vec::new(),
            unfinished: BTreeSet::new(),
            last_mesh: None,
            body_meshes: BTreeMap::new(),
            refined: BTreeMap::new(),
            past: answer.past.into_iter().collect(),
        };
        match answer.outcome {
            Ok((solution, fields)) => {
                let own = (study.id, solution, fields);
                let all = answer.others.into_iter().chain([own]);
                ran.done.extend(all.map(|(study, solution, fields)| Done {
                    study,
                    solution,
                    fields,
                }));
            }
            Err(why) => ran
                .failed
                .push((study.id, study.name.clone(), was, why.text)),
        }
        ran
    }
}

/// What computing `study` will cost, in words, when its kind can tell it
/// before the start.
pub(crate) fn foretold(a: &Analysis, study: &Study, source: &Source) -> Option<String> {
    let Engine::Own(engine) = Engine::of(study) else {
        return None;
    };
    let job = Job::by_itself(a, study, source);
    engine.foretold(&job, &job.bodies().ok()?)
}

/// Gives the groups that take what their rules find by themselves the faces of
/// the part as it is now, as an undo step of its own.
pub(crate) fn take_found(cx: &mut Cx) {
    let of = cx.doc.analysis().zip(cx.analysis.source.as_ref());
    if let Some(next) = of.and_then(|(a, source)| taken_by_themselves(a, source)) {
        crate::commands::analysis_setup::write(cx, next);
    }
}

/// Computes the studies `ids`, one after the other. The document changes
/// (one undo step) only when a solution came out; a failure is kept as the
/// study's state and does not hold up the others; a stop leaves everything
/// as it was. Returns the studies that failed with why, or the i18n key
/// of the refusal when nothing came out.
pub(crate) fn compute(cx: &mut Cx, ids: &[ItemId]) -> Result<Vec<String>, &'static str> {
    const INCOMPLETE: &str = "err_ana_incomplete";
    take_found(cx);
    let a = cx.doc.analysis().ok_or(INCOMPLETE)?.clone();
    let ids = &whole_rings(&a, ids);
    let ordered = computable(&a, ids, &cx.analysis);
    let studies: Vec<&Study> = ordered.iter().filter_map(|id| a.study(*id)).collect();
    if studies.is_empty() || studies.len() < ids.len() {
        return Err(INCOMPLETE);
    }
    let source = cx.analysis.source.as_ref().ok_or(INCOMPLETE)?;
    let mut run = Run::new(&a, source, &cx.analysis, &cx.options, &studies);
    progress::begin_work(&cx.doc.state.name, "progress_study", run.counted());
    for study in studies {
        if !run.compute(study) {
            progress::stopped_inside();
            return Err("err_ana_stopped");
        }
    }
    let mut ran = run.outcome();
    if cx.runs.list().shares() {
        ran.past.clear();
    }
    store(cx, ran)
}

/// Study `id` as it is now, with its stamp, to be computed beside the work with
/// the limits in `options`; why not, in words.
pub(crate) fn study_job(
    cx: &Cx,
    id: ItemId,
    options: &Options,
) -> Result<(String, StudyJob), String> {
    let incomplete = || tr(cx.options.language, "err_ana_incomplete").to_owned();
    let a = cx.doc.analysis().ok_or_else(incomplete)?;
    let study = a.study(id).ok_or_else(incomplete)?;
    let source = cx.analysis.source.as_ref().ok_or_else(incomplete)?;
    let run = Run::new(a, source, &cx.analysis, options, &ring_with(a, study));
    let job = run.job_of(study).ok_or(GONE)?;
    Ok((stamp(a, study, source), job))
}

/// Puts what a worker gave for study `id`, which had the stamp `was` when it
/// began, into the document as [`compute`] does; why it failed, in words.
pub(crate) fn take_back(
    cx: &mut Cx,
    id: ItemId,
    was: String,
    answer: Answer,
) -> Result<(), String> {
    let gone = || tr(cx.options.language, "run_no_study").to_owned();
    let a = cx.doc.analysis().ok_or_else(gone)?.clone();
    let study = a.study(id).ok_or_else(gone)?;
    let failed = answer.outcome.as_ref().err().map(|why| why.text.clone());
    let ran = match &cx.analysis.source {
        Some(source) => {
            let ring = ring_with(&a, study);
            let mut run = Run::new(&a, source, &cx.analysis, &cx.options, &ring);
            if let Some(why) = run.take(study, answer) {
                run.fail_from(study, was, why);
            }
            run.outcome()
        }
        // The part was closed meanwhile: the values count all the same.
        None => Ran::without_part(study, was, answer),
    };
    let stored = store(cx, ran);
    match (failed, stored) {
        (Some(why), _) => Err(why),
        (None, Err(key)) => Err(tr(cx.options.language, key).to_owned()),
        (None, Ok(_)) => Ok(()),
    }
}

/// Computes study `id` of `a`, a changed copy of the open analysis, which
/// stays as it is, with those that go into it as far as the change reaches
/// them. The text key of why there is no result.
pub(crate) fn apart(
    cx: &Cx,
    a: &Analysis,
    id: ItemId,
) -> Result<(Solution, Arc<Fields>), &'static str> {
    const FAILED: &str = "err_ana_peak_failed";
    let mut wanted = in_order(a, &[id]);
    let is_current = |s: &ItemId| {
        let study = a.study(*s);
        study.is_some_and(|s| current_solution(a, s, &cx.analysis).is_some())
    };
    let ring = a.ring_of(id);
    wanted.retain(|s| ring.contains(s) || !is_current(s));
    let wanted = whole_rings(a, &wanted);
    let ordered = computable(a, &wanted, &cx.analysis);
    if ordered.len() < wanted.len() {
        return Err(FAILED);
    }
    let studies: Vec<&Study> = ordered.iter().filter_map(|id| a.study(*id)).collect();
    let source = cx.analysis.source.as_ref().ok_or(FAILED)?;
    let mut run = Run::new(a, source, &cx.analysis, &cx.options, &studies);
    progress::begin_work(&cx.doc.state.name, "progress_study", run.counted());
    for study in studies {
        if !run.compute(study) {
            progress::stopped_inside();
            return Err("err_ana_stopped");
        }
    }
    let own = run.done.into_iter().find(|d| d.study == id);
    own.map(|d| (d.solution, d.fields)).ok_or(FAILED)
}

/// Puts what `ran` gave into the document and beside it.
fn store(cx: &mut Cx, ran: Ran) -> Result<Vec<String>, &'static str> {
    {
        let mut list = cx.runs.list();
        ran.past.into_iter().for_each(|p| list.past.add(p));
    }
    let results = &mut cx.analysis;
    results.body_meshes = ran.body_meshes;
    if ran.last_mesh.is_some() {
        results.mesh = ran.last_mesh;
    }
    let mut names = Vec::new();
    results.unfinished = ran.unfinished;
    for (id, name, stamp, why) in ran.failed {
        names.push(format!("{name}: {why}"));
        results.failed.insert(id, (stamp, why));
    }
    if ran.done.is_empty() {
        return Err("err_ana_failed");
    }
    let again = |id: &ItemId| ran.done.iter().any(|d| d.study == *id);
    results.refined.retain(|id, _| !again(id));
    results.refined.extend(ran.refined);
    cx.doc.checkpoint();
    for d in ran.done {
        cx.analysis.failed.remove(&d.study);
        let stamp = d.solution.stamp.clone();
        cx.analysis.results.insert(d.study, (stamp, d.fields));
        let now = cx.doc.analysis().zip(cx.analysis.source.as_ref());
        let numbers =
            now.and_then(|(a, source)| Some(beside(a, a.study(d.study)?, &d.solution, source)));
        if let Some(study) = cx.doc.analysis_mut().and_then(|a| a.study_mut(d.study)) {
            study.keep_solution(d.solution, &numbers.unwrap_or_default());
        }
    }
    Ok(names)
}

/// Why a computation failed, in words.
pub(crate) fn reason(lang: Lang, e: &AnalysisError) -> String {
    let with = |key: &str, what: &str| tr(lang, key).replace("{}", what);
    match e {
        AnalysisError::FreeToMove(n) => with("ana_why_free", &n.to_string()),
        AnalysisError::Mesh(MeshError::TooManyNodes(_)) => tr(lang, "ana_why_too_fine").to_owned(),
        AnalysisError::Mesh(m) => with("ana_why_mesh", &m.to_string()),
        AnalysisError::Condition(s) => s.clone(),
        AnalysisError::Solve(s) | AnalysisError::TooLarge(s) => with("ana_why_solve", s),
        AnalysisError::BadInput(s) => with("ana_why_input", s),
        AnalysisError::Stopped => tr(lang, "err_ana_stopped").to_owned(),
    }
}
