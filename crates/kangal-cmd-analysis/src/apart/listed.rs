// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study in the run list (docs/design/run-list.md): it takes the analysis as
//! it is when its turn comes, is computed in a worker (in the browser and in a
//! program that cannot be one, in place) and gives its solution back.

use super::{computers, ended, launch, told, Answer, Failed, StudyJob, Went};
use crate::analysis::{Analysis, ItemId, Study};
use crate::analysis_run::{computable, ring_with, study_job, take_back};
use crate::analysis_state::{current_fields, missing, status, Missing, Status};
use crate::command::Cx;
use crate::i18n::{tr, Lang};
use crate::options::computing::{threads, APART, MEMORY};
use crate::runs::{Ended, Ready, Share, Work};
use crate::told_before::foretell;
use kangal_simjob::{ErrorKind, Handle, JobError, Launch, Runner};

pub(crate) struct StudyRun {
    study: ItemId,
    going: Option<Going>,
    /// No worker can take it.
    in_place: bool,
    /// Something else was computed at the same time.
    not_alone: bool,
}

struct Going {
    /// The stamp of the study when it began.
    stamp: String,
    lang: Lang,
    handle: Handle<Answer>,
    /// Ends the worker when it is dropped.
    _runner: Runner,
    /// It has all the memory there is.
    is_whole: bool,
    /// It is computed on another computer.
    is_away: bool,
}

impl StudyRun {
    pub(crate) fn new(study: ItemId) -> StudyRun {
        StudyRun {
            study,
            going: None,
            in_place: false,
            not_alone: false,
        }
    }
}

/// Puts the studies `ids` into the list, those that go into them and are not up
/// to date before them. Those that answer each other are one entry, under the
/// name of the last. How many are in it now.
pub fn put_into_list(cx: &Cx, ids: &[ItemId]) -> usize {
    let Some(a) = cx.doc.analysis() else {
        return 0;
    };
    let sources = &cx.analysis;
    let all = computable(a, &a.with_inputs(ids), sources);
    let studies = all.iter().filter_map(|id| a.study(*id));
    let old = studies.filter(|s| current_fields(a, s, sources).is_none());
    let old: Vec<_> = old.collect();
    let mut list = cx.runs.list();
    // Each gets its part of the threads.
    let threads = (threads() / list.rules.at_once.max(1)).max(1);
    let options = &cx.options;
    let mut count = 0;
    let mut there: Vec<ItemId> = Vec::new();
    for study in old {
        let ring = ring_with(a, study);
        let study = ring.last().copied().unwrap_or(study);
        if there.contains(&study.id) {
            continue;
        }
        there.push(study.id);
        count += 1;
        let work = Box::new(StudyRun::new(study.id));
        list.add(cx, study.name.clone(), work);
        let told = foretell(a, study, sources, options, &list.past, threads);
        if let Some(seconds) = told.and_then(|t| t.seconds()) {
            list.foretell(&cx.doc.meta.id, study.id, seconds);
        }
    }
    count
}

/// Is study `id`, or one it is computed together with, among `open`?
fn is_open(a: &Analysis, id: ItemId, open: &[u64]) -> bool {
    a.ring_of(id).iter().any(|id| open.contains(id))
}

impl Work for StudyRun {
    fn subject(&self) -> u64 {
        self.study
    }

    fn ready(&self, cx: &Cx, open: &[u64]) -> Ready {
        let lang = cx.options.language;
        let never = |key: &str| Ready::Never(tr(lang, key).to_owned());
        let Some(a) = cx.doc.analysis() else {
            return never("err_ana_only");
        };
        let Some(study) = a.study(self.study) else {
            return never("run_no_study");
        };
        let sources = &cx.analysis;
        if status(a, study, sources) == Status::UpToDate
            && current_fields(a, study, sources).is_some()
        {
            return Ready::Done;
        }
        let ring: Vec<&Study> = ring_with(a, study);
        let inside = |name: &String| ring.len() > 1 && ring.iter().any(|s| s.name == *name);
        let mut lacks: Vec<Missing> = Vec::new();
        for m in ring.iter().flat_map(|s| missing(a, s, sources)) {
            // They wait for each other all the time.
            let own = matches!(&m, Missing::Input(name) if inside(name));
            if !own && !lacks.contains(&m) {
                lacks.push(m);
            }
        }
        let waits = |m: &Missing| match m {
            Missing::Input(name) => {
                let from = a.studies.iter().find(|s| s.name == *name);
                from.is_some_and(|s| is_open(a, s.id, open))
            }
            _ => false,
        };
        // One that is up to date but in the list for its fields comes first too.
        let before = ring.iter().flat_map(|s| &s.inputs);
        let before = before.filter(|i| ring.iter().all(|s| s.id != i.from));
        let before: Vec<&str> = before
            .filter(|i| is_open(a, i.from, open))
            .filter_map(|i| Some(a.study(i.from)?.name.as_str()))
            .collect();
        match lacks.iter().find(|m| !waits(m)) {
            Some(what) => Ready::Never(what.text(lang)),
            None if !before.is_empty() => Ready::Waits(before.join(", ")),
            None if !lacks.is_empty() => Ready::Waits(
                lacks
                    .iter()
                    .map(|m| m.text(lang))
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            None => Ready::Now,
        }
    }

    fn can_leave(&self) -> bool {
        launch().is_some() && !computers::names().is_empty()
    }

    fn begin(&mut self, cx: &Cx, share: &Share) -> Result<(), String> {
        let lang = cx.options.language;
        let memory = cx.options.whole(&MEMORY).max(1) as usize;
        let away = share.on.as_ref().map(|on| {
            let study = cx.doc.analysis().and_then(|a| a.study(self.study));
            let name = study.map_or("", |s| s.name.as_str());
            let label = format!("{}, {name}", cx.doc.state.name);
            let gone = || tr(lang, "run_no_computer").replacen("{}", on, 1);
            computers::launch_on(on, &label, memory).ok_or_else(gone)
        });
        let away = away.transpose()?;
        let is_away = away.is_some();
        let launch = match launch() {
            _ if is_away => away.unwrap_or(Launch::InPlace),
            Some(launch) if !self.in_place && cx.options.flag(&APART) => launch,
            _ => Launch::InPlace,
        };
        // In place the limits are those of the whole program.
        let options = match launch {
            Launch::InPlace => &cx.options,
            #[cfg(not(target_arch = "wasm32"))]
            Launch::Process(_) | Launch::Elsewhere(_) => &share.options,
        };
        let (stamp, job): (String, StudyJob) = study_job(cx, self.study, options)?;
        let runner = Runner::new(launch);
        self.not_alone = false;
        self.going = Some(Going {
            stamp,
            lang: cx.options.language,
            handle: runner.submit(job),
            _runner: runner,
            is_whole: share.is_whole,
            is_away,
        });
        Ok(())
    }

    fn look(&mut self) -> Option<String> {
        let going = self.going.as_ref()?;
        let now = going.handle.snapshot();
        if going.handle.is_finished() {
            return None;
        }
        let words = |s: kangal_simjob::Stage| told::in_words(going.lang, &s.name);
        Some(now.stage.map(words).unwrap_or_default())
    }

    fn process(&self) -> Option<u32> {
        self.going.as_ref()?.handle.snapshot().process
    }

    fn not_alone(&mut self) {
        self.not_alone = true;
    }

    fn stop(&mut self) {
        // Dropping the runner waits for the worker to end, which it does at once.
        self.going = None;
    }

    fn finish(&mut self, cx: &mut Cx) -> Ended {
        let lang = cx.options.language;
        let Some(going) = self.going.take() else {
            return Ended::Failed(tr(lang, "err_ana_stopped").to_owned());
        };
        let outcome: Option<Result<Answer, JobError>> = going.handle.take();
        if going.is_away {
            // What another computer lacks this one may have.
            let why = match &outcome {
                Some(Err(why)) if why.kind != ErrorKind::Cancelled => Some(why.detail.clone()),
                Some(Ok(Answer {
                    outcome: Err(why), ..
                })) if why.is_limit => Some(why.text.clone()),
                // Made by somebody else: looked at before anything here counts
                // on it.
                #[cfg(not(target_arch = "wasm32"))]
                Some(Ok(answer)) => {
                    let a = cx.doc.analysis();
                    let odd = a.and_then(|a| answer.fits(a, self.study).err());
                    odd.map(|why| format!("its answer makes no sense: {why}"))
                }
                _ => None,
            };
            if let Some(why) = why {
                return Ended::Here(why);
            }
        }
        let mut answer = match outcome {
            Some(Ok(answer)) => answer,
            Some(Err(why)) => match ended(&why, |key| tr(lang, key).to_owned()) {
                Went::Failed(why) => Answer {
                    outcome: Err(why),
                    others: Vec::new(),
                    meshes: Vec::new(),
                    refined: Vec::new(),
                    past: None,
                },
                Went::Here if !self.in_place => {
                    self.in_place = true;
                    return Ended::Again;
                }
                Went::Here => return Ended::Failed(why.to_string()),
                _ => return Ended::Failed(tr(lang, "err_ana_stopped").to_owned()),
            },
            None => return Ended::Failed(tr(lang, "err_ana_stopped").to_owned()),
        };
        // Times of another computer foretell nothing here.
        if self.not_alone || going.is_away {
            answer.past = None;
        }
        if let Err(Failed { is_limit: true, .. }) = answer.outcome {
            if !going.is_whole {
                return Ended::Alone;
            }
        }
        match take_back(cx, self.study, going.stamp, answer) {
            Ok(()) => Ended::Done,
            Err(why) => Ended::Failed(why),
        }
    }

    fn all_done(&self, cx: &mut Cx) {
        crate::analysis_report::by_itself(cx);
    }
}
