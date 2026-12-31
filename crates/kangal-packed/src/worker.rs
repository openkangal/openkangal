// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model of a package run in a process of its own. A fault of its library
//! ends that process and not the program. It is no protection against a file
//! made to do harm: the process may do what the person may. That is why a
//! package is run only when a person allowed this very file, by its hash.

use crate::alone::{self, Course, Run};
use crate::library::Instance;
use crate::{Package, PackedError};
use kangal_simjob::{
    is_worker, CodecError, Decoder, Encoder, ErrorKind, Job, JobError, JobFailure, Launch, Runner,
    Snapshot, Watch,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a single call of a model may take.
pub const PATIENCE: Duration = Duration::from_secs(60);
/// The code the process ends with when a model does not answer.
const DEAF: i32 = 4;
const DEAF_LINE: &str = "the model did not answer in time";

/// What a worker is told.
#[derive(Clone, Debug, PartialEq)]
pub struct RunPackage {
    file: String,
    allowed: String,
    /// An empty folder for the files of the package; whoever starts the job
    /// removes it.
    folder: String,
    patience: f64,
    run: Run,
}

impl Job for RunPackage {
    const NAME: &'static str = "run_package";
    type Output = (Course, Vec<String>);

    fn encode(&self, to: &mut Encoder) -> Result<(), CodecError> {
        to.str(&self.file);
        to.str(&self.allowed);
        to.str(&self.folder);
        to.f64(self.patience);
        to.json(&self.run)
    }

    fn decode(from: &mut Decoder<'_>) -> Result<RunPackage, CodecError> {
        Ok(RunPackage {
            file: from.str()?,
            allowed: from.str()?,
            folder: from.str()?,
            patience: from.f64()?,
            run: from.json()?,
        })
    }

    fn run(self, watch: &Watch<'_>) -> Result<(Course, Vec<String>), JobFailure> {
        let refused = |e: PackedError| match e {
            PackedError::Stopped => JobFailure::Stopped,
            e => JobFailure::Refused(e.to_string()),
        };
        // Its code would be in the program with the documents.
        if !is_worker() {
            let why = "a model from elsewhere runs only in a process of its own";
            return Err(JobFailure::Refused(why.into()));
        }
        let package = allowed(Path::new(&self.file), &self.allowed).map_err(refused)?;
        let plan = self.run.plan(&package.description).map_err(refused)?;
        let folder = Path::new(&self.folder);
        unpack(&package, folder).map_err(refused)?;
        watch.check()?;

        let alive = Alive::watched(Duration::from_secs_f64(self.patience.clamp(1.0, 1e6)));
        // Allowed by a person, and in a process of its own.
        let started = unsafe { Instance::start(&package, folder, &plan) };
        let mut model = started.map_err(refused)?;
        let name = |p: &usize| package.description.variables[*p].name.clone();
        let names = plan.wanted.iter().map(name).collect();
        let course = alone::run(&mut model, &plan, names, &mut |part| {
            alive.beat();
            watch.progress(part).is_ok()
        });
        let words = model.words();
        let course = course.map_err(|e| {
            for line in &words {
                watch.log(line);
            }
            refused(e)
        })?;
        alive.beat();
        drop(model);
        alive.rest();
        Ok((course, words))
    }

    fn encode_output(
        (course, words): &(Course, Vec<String>),
        to: &mut Encoder,
    ) -> Result<(), CodecError> {
        // Numbers as numbers: text would be slow for a long run.
        to.json(&(&course.names, words))?;
        to.bool(course.ended);
        to.f64s(&course.times);
        for row in &course.values {
            to.f64s(row);
        }
        Ok(())
    }

    fn decode_output(from: &mut Decoder<'_>) -> Result<(Course, Vec<String>), CodecError> {
        let (names, words) = from.json()?;
        let ended = from.bool()?;
        let times = from.f64s()?;
        let values = times.iter().map(|_| from.f64s());
        let values = values.collect::<Result<Vec<_>, _>>()?;
        let course = Course {
            names,
            times,
            values,
            ended,
        };
        Ok((course, words))
    }
}

/// Unpacks into `folder` what a run needs: the library with all that lies
/// beside it, and its data.
pub fn unpack(package: &Package, folder: &Path) -> Result<(), PackedError> {
    let library = package.library()?;
    let beside = library.rfind('/').map_or("", |at| &library[..=at]);
    let wanted = |name: &str| name.starts_with(beside) || name.starts_with("resources/");
    package.archive.unpack(folder, wanted)
}

/// The package in `file`, when it is the one that was allowed.
pub fn allowed(file: &Path, hash: &str) -> Result<Package, PackedError> {
    let package = read(file)?;
    match package.hash == hash {
        true => Ok(package),
        false => Err(PackedError::Unfit(
            "the file is not the one that was allowed".into(),
        )),
    }
}

/// Reads a package from the disk, without unpacking it.
pub fn read(file: &Path) -> Result<Package, PackedError> {
    let failed = |e: std::io::Error| PackedError::Files(format!("{}: {e}", file.display()));
    let about = std::fs::metadata(file).map_err(failed)?;
    // A device or a pipe has no end.
    if !about.is_file() {
        return Err(PackedError::Files(format!("{} is no file", file.display())));
    }
    let size = about.len();
    if size > crate::archive::MOST {
        return Err(PackedError::Archive(format!("it has {size} bytes")));
    }
    Package::read(std::fs::read(file).map_err(failed)?)
}

/// Ends the process when a model does not come back from a call: there is no
/// other way to take the thread from it.
pub struct Alive {
    start: Instant,
    /// Milliseconds since the start; the largest number: it rests.
    last: Arc<AtomicU64>,
}

const RESTS: u64 = u64::MAX;

impl Alive {
    pub fn watched(patience: Duration) -> Alive {
        let start = Instant::now();
        let last = Arc::new(AtomicU64::new(0));
        let own = Arc::clone(&last);
        let look = move || loop {
            std::thread::sleep(Duration::from_millis(200).min(patience / 4));
            let last = own.load(Ordering::Relaxed);
            if last == RESTS {
                return;
            }
            let silent = millis(start).saturating_sub(last);
            if u128::from(silent) > patience.as_millis() {
                // The standard error becomes the log of the job.
                eprintln!("{DEAF_LINE}");
                std::process::exit(DEAF);
            }
        };
        std::thread::spawn(look);
        Alive { start, last }
    }

    pub fn beat(&self) {
        self.last.store(millis(self.start), Ordering::Relaxed);
    }

    fn rest(&self) {
        self.last.store(RESTS, Ordering::Relaxed);
    }
}

/// A model that was refused is no longer waited for either.
impl Drop for Alive {
    fn drop(&mut self) {
        self.rest();
    }
}

fn millis(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(RESTS - 1)
}

/// The folder a package is unpacked into, gone with this.
pub struct Unpacked(PathBuf);

impl Unpacked {
    pub fn new() -> std::io::Result<Unpacked> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        // The time, so that nobody can lay something there beforehand; a
        // folder that is there already is an error.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let now = now.map_or(0, |d| d.as_nanos());
        let name = format!("openkangal-packed-{}-{next}-{now:x}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path)?;
        Ok(Unpacked(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        // A library can be held for a moment after its process ended.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Runs the package in `file` in a worker started by `launch`, if its hash is
/// `allowed`: that is what a person said yes to. Gives what came out and what
/// the model said.
pub fn run(
    file: &Path,
    allowed: &str,
    run: Run,
    patience: Duration,
    launch: Launch,
    follow: &mut (dyn FnMut(&Snapshot) -> bool + Send),
) -> Result<(Course, Vec<String>), PackedError> {
    let files = |e: std::io::Error| PackedError::Files(e.to_string());
    // The worker has another current folder.
    let file = std::path::absolute(file).map_err(files)?;
    let folder = Unpacked::new().map_err(files)?;
    let text = |p: &Path| {
        let own = p.to_str().map(str::to_owned);
        own.ok_or_else(|| PackedError::Files(format!("{}: no text", p.display())))
    };
    let job = RunPackage {
        file: text(&file)?,
        allowed: allowed.to_owned(),
        folder: text(&folder.0)?,
        patience: patience.as_secs_f64(),
        run,
    };
    let runner = Runner::new(launch);
    let out = runner.run(job, follow).map_err(told);
    drop(runner);
    out
}

fn told(e: JobError) -> PackedError {
    let last = e.log.last().map(|l| l.trim());
    match e.kind {
        ErrorKind::Cancelled => PackedError::Stopped,
        ErrorKind::Refused => PackedError::Run(match last {
            Some(last) => format!("{} ({last})", e.detail),
            None => e.detail,
        }),
        ErrorKind::Crashed if e.log.iter().any(|l| l.contains(DEAF_LINE)) => {
            PackedError::Run(DEAF_LINE.into())
        }
        _ => PackedError::Run(e.to_string()),
    }
}
