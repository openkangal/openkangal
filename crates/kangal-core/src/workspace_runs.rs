// SPDX-License-Identifier: AGPL-3.0-or-later
//! Carries the run list on (docs/design/run-list.md): a front end calls
//! [`Workspace::follow_runs`] now and then, once a frame or while no call
//! comes; what is over goes into its document, and the next ones begin with the
//! state their documents have then.

use super::Workspace;
use crate::i18n::tr;
use crate::options::computing::{shared_out, MEMORY};
use crate::runs::{Ended, Ready, Run, Share, State};

/// The window of the list.
const WINDOW: &str = "ana_run_list";

impl Workspace {
    /// Does something run or wait that [`Workspace::follow_runs`] carries on?
    pub fn runs_go(&self) -> bool {
        self.blank.cx.runs.list().goes()
    }

    /// Looks at what runs, takes what is over and begins what is next.
    pub fn follow_runs(&mut self) {
        if !self.runs_go() {
            return;
        }
        // The runs are taken out of the list while they work on documents,
        // whose commands may ask the list.
        let shared = self.blank.cx.runs.clone();
        let mut runs = std::mem::take(&mut shared.list().runs);
        let (rules, mut held) = {
            let list = shared.list();
            (list.rules, list.held)
        };
        let options = self.holder().cx.options.clone();
        let lang = options.language;
        let mut changed = Vec::new();
        for run in runs.iter_mut().filter(|r| r.state == State::Running) {
            let longest = rules.longest.filter(|_| !run.is_over);
            let too_long = |m: &usize| run.seconds().is_some_and(|s| s > 60.0 * *m as f64);
            if let Some(m) = longest.filter(too_long) {
                run.work.stop();
                let why = tr(lang, "run_too_long").replace("{}", &m.to_string());
                run.ends(State::Failed(why));
                held |= !rules.goes_on;
                continue;
            }
            if !run.is_over {
                match run.work.look() {
                    Some(note) => run.note = note,
                    None => run.is_over = true,
                }
            }
            let Some(i) = self.index_permanent(&run.document) else {
                run.work.stop();
                run.ends(State::Failed(tr(lang, "run_no_document").into()));
                continue;
            };
            let s = &mut self.docs[i].session;
            // An open window may hold a copy of the analysis, which its OK
            // writes back: what came meanwhile would be lost.
            let is_free = s.active_id().is_none_or(|id| id == WINDOW);
            if !run.is_over || !is_free {
                continue;
            }
            changed.push(i);
            match run.work.finish(&mut s.cx) {
                Ended::Done => run.ends(State::Done),
                Ended::Failed(why) => {
                    run.ends(State::Failed(why));
                    held |= !rules.goes_on;
                }
                Ended::Alone => {
                    run.ends(State::Waiting);
                    run.alone = true;
                }
                Ended::Again => run.ends(State::Waiting),
                Ended::Here(why) => {
                    run.ends(State::Waiting);
                    run.on = None;
                    run.came_back = Some(why);
                }
            }
        }
        let whole = rules
            .memory
            .unwrap_or(options.whole(&MEMORY).max(1) as usize);
        let at_once = rules.at_once.max(1);
        for k in 0..runs.len() {
            if held {
                break;
            }
            // Another computer takes nothing of this one, and one at a time.
            let on = runs[k].on.clone();
            let here = |r: &&Run| r.state == State::Running && r.on.is_none();
            let running = runs.iter().filter(here).count();
            let full = match &on {
                Some(on) => {
                    let there = |r: &Run| r.state == State::Running && r.on.as_ref() == Some(on);
                    runs.iter().any(there)
                }
                None => running >= at_once || runs.iter().filter(here).any(|r| r.alone),
            };
            if full {
                continue;
            }
            if runs[k].state != State::Waiting || runs[k].held {
                continue;
            }
            let document = runs[k].document.clone();
            let others = runs.iter().enumerate();
            let others =
                others.filter(|(j, r)| *j != k && r.document == document && r.state.is_open());
            let open: Vec<u64> = others.map(|(_, r)| r.subject()).collect();
            let run = &mut runs[k];
            let Some(i) = self.index_permanent(&document) else {
                run.ends(State::Failed(tr(lang, "run_no_document").into()));
                continue;
            };
            let cx = &self.docs[i].session.cx;
            match run.work.ready(cx, &open) {
                Ready::Now => {}
                Ready::Waits(what) => {
                    run.note = what;
                    continue;
                }
                Ready::Done => {
                    run.ends(State::Done);
                    continue;
                }
                Ready::Never(why) => {
                    run.ends(State::Failed(why));
                    held |= !rules.goes_on;
                    continue;
                }
            }
            if run.alone && on.is_none() && running > 0 {
                // Those behind it do not begin before it.
                break;
            }
            let of = if run.alone { 1 } else { at_once };
            let share = Share {
                options: shared_out(&options, of, (whole / of).max(1)),
                is_whole: of == 1,
                on,
            };
            match run.work.begin(cx, &share) {
                Ok(()) => run.begins(),
                Err(why) => {
                    run.ends(State::Failed(why));
                    held |= !rules.goes_on;
                }
            }
        }
        // What is made once all of a document is computed.
        changed.dedup();
        for i in &changed {
            let own = |r: &&crate::runs::Run| self.index_permanent(&r.document) == Some(*i);
            if runs.iter().filter(own).any(|r| r.state.is_open()) {
                continue;
            }
            let last = runs.iter().filter(own).rfind(|r| r.state == State::Done);
            if let Some(run) = last {
                run.work.all_done(&mut self.docs[*i].session.cx);
            }
        }
        let mut running: Vec<_> = (runs.iter_mut())
            .filter(|r| r.state == State::Running && r.on.is_none())
            .collect();
        if running.len() > 1 {
            running.iter_mut().for_each(|r| r.work.not_alone());
        }
        let is_over = {
            let mut list = shared.list();
            // What a command added meanwhile stands behind.
            runs.append(&mut list.runs);
            list.runs = runs;
            list.held = held;
            !list.runs.iter().any(|r| r.state.is_open())
        };
        for i in &changed {
            self.docs[*i].session.analysis_source_changed();
        }
        if !changed.is_empty() {
            self.sync_products();
        }
        for e in &mut self.docs {
            let s = &mut e.session;
            if s.active_id() != Some(WINDOW) {
                continue;
            }
            if is_over && rules.closes {
                s.cancel();
            } else if let Some(window) = s.active.as_mut() {
                window.sync(&mut s.cx);
            }
        }
    }
}
