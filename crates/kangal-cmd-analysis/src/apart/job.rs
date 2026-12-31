// SPDX-License-Identifier: AGPL-3.0-or-later
//! What crosses the border between the program and a worker
//! (docs/design/simulation-jobs.md, "A study in the worker"): there the
//! analysis, the part, the settings, the solutions that go into the study and
//! the meshes it can use again; back its solution, its fields and the meshes
//! made for it.

use super::{told, work};
use crate::analysis::{Analysis, ItemId, Solution, Study};
use crate::analysis_brought::{Brought, Travels};
use crate::analysis_fields::Fields;
use crate::analysis_results::{decode, encode_whole, Entry};
use crate::analysis_source::Source;
use crate::analysis_state::stamp;
use crate::options::Options;
#[cfg(not(target_arch = "wasm32"))]
use crate::progress::{self, Progress, Status};
use crate::runs::past::Past;
use glam::{DMat3, DVec3};
use kangal_analysis::Meshed;
use kangal_kernel::transform::Transform;
use kangal_simjob::{CodecError, Decoder, Encoder, Job, JobFailure, Watch};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A mesh with the stamp of what it was made from.
pub(crate) type Stamped = (String, Arc<Meshed>);

/// One study, with all it is computed from. What is read of it on the other
/// side does not depend on its kind, so a new kind needs nothing here.
pub struct StudyJob {
    /// With all its studies, for the stamps, and the solutions of `fed` alone.
    pub(super) analysis: Analysis,
    pub(super) what: What,
    pub(super) source: Source,
    /// The meshes there are already.
    pub(super) meshes: Vec<Stamped>,
    /// The fields of the studies that go into it, with their stamps.
    pub(super) fed: Vec<Entry>,
    /// What comes from other analyses, with the study it is for.
    pub(super) brought: Vec<(ItemId, Brought)>,
    /// Of the studies that go into it and refined their meshes: the last ones.
    pub(super) refined: Vec<(ItemId, Vec<Arc<Meshed>>)>,
}

/// What goes into a study beside the part.
#[derive(Default)]
pub struct Given {
    pub meshes: Vec<(String, Arc<Meshed>)>,
    pub fed: Vec<(ItemId, Solution, Arc<Fields>)>,
    pub brought: Vec<(ItemId, Brought)>,
    pub refined: Vec<(ItemId, Vec<Arc<Meshed>>)>,
}

/// A [`Brought`] without its lists.
#[derive(Serialize, Deserialize)]
struct Bringing {
    study: ItemId,
    is_pressure: bool,
    of: String,
    /// The columns of the turn, then the way.
    place: [DVec3; 4],
    meshes: usize,
}

#[derive(Serialize, Deserialize)]
pub(super) struct What {
    pub study: ItemId,
    /// Of the study on this side: the worker must come to the same one, or
    /// something it depends on was left behind.
    pub stamp: String,
    /// `Options::to_whole_json`: the language and the units of the reasons, and
    /// the limits of threads and memory.
    pub options: String,
}

/// What a worker gives for a study.
pub struct Answer {
    pub outcome: Result<(Solution, Arc<Fields>), Failed>,
    /// Of studies that answer it: they were computed with it.
    pub others: Vec<(ItemId, Solution, Arc<Fields>)>,
    /// The meshes made for it.
    pub meshes: Vec<(String, Arc<Meshed>)>,
    /// Those its refinement ended with.
    pub refined: Vec<Arc<Meshed>>,
    /// What it took.
    pub past: Option<Past>,
}

/// Why there is no solution.
#[derive(Debug, Serialize, Deserialize)]
pub struct Failed {
    /// In words.
    pub text: String,
    /// Only a limit ended it.
    pub is_limit: bool,
}

/// The parts of an [`Answer`] that are no long lists.
#[derive(Serialize, Deserialize)]
struct Head {
    outcome: Result<Solution, Failed>,
    others: Vec<(ItemId, Solution)>,
    meshes: Vec<String>,
    refined: usize,
    past: Option<Past>,
}

/// The stack of the thread that computes; the kernel recurses deeply on some
/// inputs. Only what is used takes memory.
#[cfg(not(target_arch = "wasm32"))]
const STACK: usize = 64 << 20;
/// How often the thread beside it looks where it stands.
#[cfg(not(target_arch = "wasm32"))]
const TICK: std::time::Duration = std::time::Duration::from_millis(20);

impl StudyJob {
    /// `study` of `a`, computed from `source` and what is `given`.
    pub fn new(
        a: &Analysis,
        study: &Study,
        source: &Source,
        options: &Options,
        given: Given,
    ) -> StudyJob {
        let mut analysis = a.clone();
        analysis.studies.iter_mut().for_each(|s| s.solution = None);
        let mut fed = Vec::new();
        for (id, solution, fields) in given.fed {
            fed.push((id, solution.stamp.clone(), fields));
            if let Some(study) = analysis.study_mut(id) {
                study.solution = Some(solution);
            }
        }
        StudyJob {
            analysis,
            what: What {
                study: study.id,
                stamp: stamp(a, study, source),
                options: options.to_whole_json(),
            },
            source: source.clone(),
            meshes: given.meshes,
            fed,
            brought: given.brought,
            refined: given.refined,
        }
    }
}

/// Fields as in a results file, with every number whole.
fn put_fields(to: &mut Encoder, entries: &[Entry]) {
    to.bytes(&encode_whole("", entries));
}

fn take_fields(from: &mut Decoder) -> Result<Vec<Entry>, CodecError> {
    decode(from.bytes()?, "").map_err(|e| CodecError(e.to_owned()))
}

/// Those of a single study.
fn take_one(from: &mut Decoder) -> Result<Arc<Fields>, CodecError> {
    let own = take_fields(from)?.into_iter().next();
    let own = own.ok_or_else(|| CodecError("no fields".into()))?;
    Ok(own.2)
}

fn put_brought(to: &mut Encoder, study: ItemId, b: &Brought) -> Result<(), CodecError> {
    let turn = b.place.rot;
    to.json(&Bringing {
        study,
        is_pressure: b.what == Travels::Pressure,
        of: b.of.clone(),
        place: [turn.x_axis, turn.y_axis, turn.z_axis, b.place.translation],
        meshes: b.meshes.len(),
    })?;
    put_fields(to, &[(0, String::new(), b.fields.clone())]);
    // Where a body has no value stands no number: JSON knows none.
    to.f64s(&b.values);
    b.meshes.iter().try_for_each(|m| put_mesh(to, m))
}

fn take_brought(from: &mut Decoder) -> Result<(ItemId, Brought), CodecError> {
    let damaged = |what: &str| CodecError(what.to_owned());
    let head: Bringing = from.json()?;
    let fields = take_fields(from)?.into_iter().next();
    let values = from.f64s()?;
    let [x, y, z, way] = head.place;
    let place = Transform::from_parts(DMat3::from_cols(x, y, z), way);
    let brought = Brought {
        what: match head.is_pressure {
            true => Travels::Pressure,
            false => Travels::Temperature,
        },
        of: head.of,
        fields: fields.ok_or_else(|| damaged("no fields"))?.2,
        values,
        meshes: (0..head.meshes)
            .map(|_| take_mesh(from))
            .collect::<Result<_, _>>()?,
        place: place.ok_or_else(|| damaged("not a motion"))?,
    };
    Ok((head.study, brought))
}

fn put_mesh(to: &mut Encoder, mesh: &Meshed) -> Result<(), CodecError> {
    let bytes = mesh.to_bytes();
    to.bytes(&bytes.ok_or_else(|| CodecError("a mesh that cannot be written".into()))?);
    Ok(())
}

fn take_mesh(from: &mut Decoder) -> Result<Arc<Meshed>, CodecError> {
    let mesh = Meshed::from_bytes(from.bytes()?);
    mesh.map(Arc::new).map_err(|e| CodecError(e.0.to_owned()))
}

/// The computation has the progress of a long operation on a thread of
/// its own; this one passes it on, and the wish to stop the other way.
#[cfg(not(target_arch = "wasm32"))]
fn on_a_thread(job: StudyJob, watch: &Watch<'_>) -> Result<Answer, JobFailure> {
    let progress = Arc::new(Progress::new());
    std::thread::scope(|scope| {
        let own = progress.clone();
        let compute = move || {
            let _installed = progress::install(own);
            work::run(job)
        };
        let thread = std::thread::Builder::new()
            .name("study".into())
            .stack_size(STACK)
            .spawn_scoped(scope, compute)
            .map_err(|e| JobFailure::Refused(format!("no thread: {e}")))?;
        let mut last = Status::default();
        while !thread.is_finished() {
            let now = progress.status();
            if now != last && !now.feature.is_empty() {
                let at = [now.index.saturating_sub(1), now.total].map(|n| n as u32);
                // Says no more than the question below.
                let _ = watch.stage(&told::packed(&now), at[0], at[1]);
                last = now;
            }
            if watch.stopped() {
                progress.cancel();
            }
            std::thread::sleep(TICK);
        }
        thread
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

impl Job for StudyJob {
    const NAME: &'static str = "study";
    type Output = Answer;

    fn encode(&self, to: &mut Encoder) -> Result<(), CodecError> {
        to.json(&self.analysis)?;
        to.json(&self.what)?;
        let source = self.source.to_bytes();
        to.bytes(&source.ok_or_else(|| CodecError("a part that cannot be written".into()))?);
        let stamps: Vec<&String> = self.meshes.iter().map(|m| &m.0).collect();
        to.json(&stamps)?;
        self.meshes.iter().try_for_each(|m| put_mesh(to, &m.1))?;
        put_fields(to, &self.fed);
        to.json(&self.brought.len())?;
        self.brought
            .iter()
            .try_for_each(|(study, b)| put_brought(to, *study, b))?;
        let refined: Vec<(ItemId, usize)> =
            self.refined.iter().map(|(id, m)| (*id, m.len())).collect();
        to.json(&refined)?;
        let mut meshes = self.refined.iter().flat_map(|r| &r.1);
        meshes.try_for_each(|m| put_mesh(to, m))
    }

    fn decode(from: &mut Decoder<'_>) -> Result<StudyJob, CodecError> {
        let analysis = from.json()?;
        let what = from.json()?;
        let source = Source::from_bytes(from.bytes()?);
        let source = source.map_err(|e| CodecError(e.0.to_owned()))?;
        let stamps: Vec<String> = from.json()?;
        let one = |stamp| take_mesh(from).map(|mesh| (stamp, mesh));
        let meshes = stamps.into_iter().map(one).collect::<Result<_, _>>()?;
        let fed = take_fields(from)?;
        let brought: usize = from.json()?;
        let brought = (0..brought)
            .map(|_| take_brought(from))
            .collect::<Result<_, _>>()?;
        let counts: Vec<(ItemId, usize)> = from.json()?;
        let mut refined = Vec::with_capacity(counts.len());
        for (study, count) in counts {
            let own = (0..count).map(|_| take_mesh(from));
            refined.push((study, own.collect::<Result<_, _>>()?));
        }
        Ok(StudyJob {
            analysis,
            what,
            source,
            meshes,
            fed,
            brought,
            refined,
        })
    }

    /// On a thread of its own, which has the stack for it. In the browser
    /// there is none, and no word on the way.
    fn run(self, watch: &Watch<'_>) -> Result<Answer, JobFailure> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = watch;
            work::run(self)
        }
        #[cfg(not(target_arch = "wasm32"))]
        on_a_thread(self, watch)
    }

    fn encode_output(answer: &Answer, to: &mut Encoder) -> Result<(), CodecError> {
        let outcome = match &answer.outcome {
            Ok((solution, _)) => Ok(solution.clone()),
            Err(why) => Err(Failed {
                text: why.text.clone(),
                is_limit: why.is_limit,
            }),
        };
        let others = answer.others.iter();
        to.json(&Head {
            outcome,
            others: others.map(|(id, s, _)| (*id, s.clone())).collect(),
            meshes: answer.meshes.iter().map(|m| m.0.clone()).collect(),
            refined: answer.refined.len(),
            past: answer.past.clone(),
        })?;
        if let Ok((solution, fields)) = &answer.outcome {
            put_fields(to, &[(0, solution.stamp.clone(), fields.clone())]);
        }
        for (id, solution, fields) in &answer.others {
            put_fields(to, &[(*id, solution.stamp.clone(), fields.clone())]);
        }
        let meshes = answer.meshes.iter().map(|m| &m.1);
        meshes
            .chain(&answer.refined)
            .try_for_each(|m| put_mesh(to, m))
    }

    fn decode_output(from: &mut Decoder<'_>) -> Result<Answer, CodecError> {
        let head: Head = from.json()?;
        let outcome = match head.outcome {
            Ok(solution) => Ok((solution, take_one(from)?)),
            Err(why) => Err(why),
        };
        let mut others = Vec::new();
        for (id, solution) in head.others {
            others.push((id, solution, take_one(from)?));
        }
        let mut meshes = Vec::new();
        for stamp in head.meshes {
            meshes.push((stamp, take_mesh(from)?));
        }
        let refined = (0..head.refined).map(|_| take_mesh(from));
        Ok(Answer {
            outcome,
            others,
            meshes,
            refined: refined.collect::<Result<_, _>>()?,
            past: head.past,
        })
    }
}
