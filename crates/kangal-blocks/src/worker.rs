// SPDX-License-Identifier: AGPL-3.0-or-later
//! A diagram with packed models, computed in a process of its own: they are
//! foreign code, and a fault of theirs ends that process and not the program.
//! A file runs only when a person allowed it by its hash for this run.

use crate::gain::Bode;
use crate::palette::{self, Wanted};
use crate::run::{Moment, Ran};
use crate::{BlockError, Looked, Task};
use kangal_artisan::GraphDoc;
use kangal_base::places::on_another_server;
use kangal_packed::alone::{Given, Run};
use kangal_packed::library::Instance;
use kangal_packed::together::Member;
use kangal_packed::worker::{allowed, unpack, Alive, Unpacked, PATIENCE};
use kangal_packed::PackedError;
use kangal_simjob::{
    is_worker, CodecError, Decoder, Encoder, ErrorKind, Job, JobFailure, Launch, Runner, Snapshot,
    Watch,
};
use kangal_twin::Found;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// The hashes a person typed for this run of the program.
static ALLOWED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The file of the analysis a person named, if one did.
static OPENED: Mutex<Option<String>> = Mutex::new(None);

/// The analysis lies at `file`: packed models may lie on the same server.
pub fn opened(file: &Path) {
    let file = std::path::absolute(file).ok();
    let file = file.and_then(|f| f.to_str().map(str::to_owned));
    *OPENED.lock().unwrap_or_else(PoisonError::into_inner) = file;
}

/// Is `named` left alone? The name stands in the analysis, which can be of somebody
/// else: only to look for a file on another computer would tell that one who asks.
fn is_far(named: &str) -> bool {
    let opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    on_another_server(named, opened.as_deref())
}

/// From now on files with these hashes may run, until the program ends. Only
/// a program that was given them by hand calls this.
pub fn allow(hashes: impl IntoIterator<Item = String>) {
    let mut all = ALLOWED.lock().unwrap_or_else(PoisonError::into_inner);
    all.extend(hashes);
}

fn is_allowed(hash: &str) -> bool {
    let all = ALLOWED.lock().unwrap_or_else(PoisonError::into_inner);
    all.iter().any(|h| h == hash)
}

/// What a worker is told.
#[derive(Clone, Debug)]
pub struct RunDiagram {
    drawn: GraphDoc,
    task: Task,
    files: Vec<File>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct File {
    /// As the blocks name it.
    named: String,
    /// Where it is: a worker has another current folder.
    place: String,
    hash: String,
    /// An empty one for what is in the file.
    folder: String,
}

impl Job for RunDiagram {
    const NAME: &'static str = "run_diagram";
    type Output = Looked;

    fn encode(&self, to: &mut Encoder) -> Result<(), CodecError> {
        to.json(&(&self.drawn, &self.task, &self.files))
    }

    fn decode(from: &mut Decoder<'_>) -> Result<RunDiagram, CodecError> {
        let (drawn, task, files) = from.json()?;
        Ok(RunDiagram { drawn, task, files })
    }

    fn run(self, watch: &Watch<'_>) -> Result<Looked, JobFailure> {
        if !is_worker() {
            let why = "a model from elsewhere runs only in a process of its own";
            return Err(JobFailure::Refused(why.into()));
        }
        let alive = Alive::watched(PATIENCE);
        let mut count = 0;
        let mut open = |wanted: &Wanted| {
            alive.beat();
            count += 1;
            self.open(wanted, count).map_err(|e| e.to_string())
        };
        let mut go_on = |part: f64| {
            alive.beat();
            watch.progress(part).is_ok()
        };
        crate::look(&self.drawn, &self.task, &mut open, &mut go_on).map_err(|e| match e {
            BlockError::Stopped => JobFailure::Stopped,
            e => JobFailure::Refused(e.to_string()),
        })
    }

    fn encode_output(out: &Looked, to: &mut Encoder) -> Result<(), CodecError> {
        let ran = &out.ran;
        let moments: Vec<(f64, &str, &str)> = (ran.moments.iter())
            .map(|m| (m.t, m.block.as_str(), m.what))
            .collect();
        to.json(&(&out.names, moments, ran.more, ran.steps, ran.ended))?;
        to.f64s(&ran.times);
        for line in &ran.lines {
            to.f64s(line);
        }
        to.json(&(&out.loops, &out.found))
    }

    fn decode_output(from: &mut Decoder<'_>) -> Result<Looked, CodecError> {
        type Head = (Vec<String>, Vec<(f64, String, String)>, usize, usize, bool);
        let (names, moments, more, steps, ended): Head = from.json()?;
        let times = from.f64s()?;
        let lines = names.iter().map(|_| from.f64s());
        let lines = lines.collect::<Result<Vec<_>, _>>()?;
        type Tail = (
            Vec<(String, Bode)>,
            Vec<(String, f64, Result<Found, String>)>,
        );
        let (loops, found): Tail = from.json()?;
        let moment = |(t, block, what): (f64, String, String)| Moment {
            t,
            block,
            what: kangal_base::intern::text(&what),
        };
        Ok(Looked {
            names,
            ran: Ran {
                times,
                lines,
                moments: moments.into_iter().map(moment).collect(),
                more,
                steps,
                ended,
            },
            loops,
            found,
        })
    }
}

type Opened = (Box<dyn Member>, Vec<usize>, Vec<usize>);

impl RunDiagram {
    /// Starts the model block `count` asks for: each has a folder of its own.
    fn open(&self, wanted: &Wanted, count: usize) -> Result<Opened, PackedError> {
        let Some(file) = self.files.iter().find(|f| f.named == wanted.file) else {
            return Err(PackedError::Unfit("its file was not allowed".into()));
        };
        let package = allowed(Path::new(&file.place), &file.hash)?;
        let of = &package.description;
        if of.in_step.is_none() {
            let why = "it does not go on by itself: a block needs a model with its own solver";
            return Err(PackedError::Unfit(why.into()));
        }
        let given = wanted.values.iter().map(|(name, v)| Given {
            name: name.clone(),
            points: vec![[0.0, *v]],
        });
        let run = Run {
            start: Some(0.0),
            // It is told of whole beats alone, and the last may go beyond.
            stop: Some(wanted.beat * (self.task.times.stop / wanted.beat).ceil().max(1.0)),
            step: Some(wanted.beat),
            given: given.collect(),
            wanted: wanted.outputs.clone(),
            ..Run::default()
        };
        let plan = run.plan(of)?;
        let inputs = wanted.inputs.iter().map(|name| {
            let place = of.variables.iter().position(|v| v.name == *name);
            place
                .filter(|p| of.variables[*p].is_input_number())
                .ok_or_else(|| PackedError::Unfit(format!("{name} is no input that is one number")))
        });
        let inputs = inputs.collect::<Result<Vec<_>, _>>()?;
        let folder = Path::new(&file.folder).join(count.to_string());
        std::fs::create_dir(&folder).map_err(|e| PackedError::Files(e.to_string()))?;
        unpack(&package, &folder)?;
        // Allowed by a person, and in a process of its own.
        let model = unsafe { Instance::start(&package, &folder, &plan) }?;
        Ok((Box::new(model), inputs, plan.wanted))
    }
}

/// Computes `drawn` in a worker. Its packed models run when they are allowed.
pub fn run(
    drawn: &GraphDoc,
    task: &Task,
    launch: Launch,
    follow: &mut (dyn FnMut(&Snapshot) -> bool + Send),
) -> Result<Looked, BlockError> {
    let failed = |why: String| BlockError::Drawn(why);
    let text = |p: &Path| {
        let own = p.to_str().map(str::to_owned);
        own.ok_or_else(|| BlockError::Drawn(format!("{}: no text", p.display())))
    };
    let mut folders = Vec::new();
    let mut files = Vec::new();
    for named in palette::wanted(&drawn.graph) {
        if is_far(&named) {
            return Err(failed(format!(
                "{named} lies on another computer and was not looked for: copy it beside the analysis"
            )));
        }
        let place = std::path::absolute(&named).map_err(|e| failed(format!("{named}: {e}")))?;
        let package = kangal_packed::worker::read(&place).map_err(|e| failed(e.to_string()))?;
        if !is_allowed(&package.hash) {
            return Err(failed(refusal(&named, &package.hash)));
        }
        let folder = Unpacked::new().map_err(|e| failed(e.to_string()))?;
        files.push(File {
            named,
            place: text(&place)?,
            hash: package.hash,
            folder: text(folder.path())?,
        });
        folders.push(folder);
    }
    let job = RunDiagram {
        drawn: drawn.clone(),
        task: task.clone(),
        files,
    };
    let runner = Runner::new(launch);
    let out = runner.run(job, follow).map_err(|e| match e.kind {
        ErrorKind::Cancelled => BlockError::Stopped,
        ErrorKind::Refused => BlockError::Unsolved(e.detail),
        _ => BlockError::Unsolved(e.to_string()),
    });
    drop(runner);
    drop(folders);
    out
}

fn refusal(file: &str, hash: &str) -> String {
    let program = kangal_name::RUN_PROGRAM;
    format!(
        "{file} is foreign code and may do all that you may. If you trust whoever made it, compute the analysis from the command line: {program} FILE --allow {hash}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Told by the name alone: nothing here has a network. One test, as the place of the
    /// analysis is one for the program.
    #[test]
    fn a_model_on_another_server_is_not_looked_for() {
        let far = [
            r"\\server\x\a.fmu",
            "//server/x/a.fmu",
            r"\\?\UNC\server\x\a.fmu",
            r"\\.\pipe\a.fmu",
        ];
        assert!(far.iter().all(|f| is_far(f)));
        assert!(!is_far("a.fmu") && !is_far("C:/x/a.fmu"));
        *OPENED.lock().unwrap() = Some(r"\\Server\jobs\a.kanalysis".into());
        assert!(!is_far(far[0]) && !is_far(far[1]));
        assert!(is_far(far[2]) && is_far(r"\\other\x\a.fmu"));
        *OPENED.lock().unwrap() = None;
    }
}
