// SPDX-License-Identifier: AGPL-3.0-or-later
//! The report of a problem as a session has it (docs/design/site.md, "The
//! report"). Sending is for a person at the window to do; the agent interface
//! has no way to it.

use super::address::{page_of, REPORTS};
use super::{home, About, Answer, Draft, Failure, Method, State};
use crate::command::FileRequest;
use crate::session::Session;

/// How much of the log's end goes with a report.
const LOG_BYTES: usize = 256 * 1024;

impl Session {
    /// The report being written, sent or just answered.
    pub fn problem_report(&self) -> Option<&Draft> {
        self.site.report.as_ref().filter(|d| !d.away)
    }

    /// The report while it can be changed.
    pub fn problem_report_mut(&mut self) -> Option<&mut Draft> {
        let draft = self.site.report.as_mut();
        draft.filter(|d| !d.away && d.is_open())
    }

    /// Begins a report, or shows the one that is not done yet. The running
    /// command and its dialog stay: they may be the problem.
    pub fn open_problem_report(&mut self) {
        if let Some(d) = &mut self.site.report {
            if !matches!(d.state, State::Sent(_)) {
                d.away = false;
                return;
            }
        }
        let facts = self.report_json();
        let log = home::left_out(&crate::diag::logger::tail(LOG_BYTES));
        let mut draft = Draft::new(facts, log, self.site_language());
        draft.with_account = self.signed_in();
        self.site.report = Some(draft);
        self.ask_who();
    }

    /// Closes the report. One on its way comes back when it did not arrive.
    pub fn close_problem_report(&mut self) {
        match &mut self.site.report {
            Some(d) if d.state == State::Sending => d.away = true,
            _ => self.site.report = None,
        }
    }

    /// Hands the report to the front end as a file; `false`: there is none,
    /// or another file waits.
    pub fn keep_problem_report(&mut self) -> bool {
        let Some(d) = &self.site.report else {
            return false;
        };
        if self.cx.file_request.is_some() {
            return false;
        }
        self.cx.file_request = Some(FileRequest::Export {
            name: format!("{}-problem-report", crate::name::WORD),
            extension: crate::diag::report::EXTENSION,
            bytes: d.archive(),
        });
        true
    }

    /// The person at the window has seen the report and sends it.
    pub fn send_problem_report(&mut self) -> Result<(), &'static str> {
        if !self.site_live() {
            return Err("err_site_not_live");
        }
        let sign_in = self.sign_in_for_site();
        let draft = self.site.report.as_mut().filter(|d| d.is_open());
        let draft = draft.ok_or("err_site_no_report")?;
        if let Some(why) = draft.problem() {
            return Err(why);
        }
        if draft.with_account && sign_in.is_none() {
            // Whether it goes without the account is for the person to say.
            draft.with_account = false;
            return Err("err_site_signed_out");
        }
        let with_account = draft.with_account;
        let body = Some(draft.form());
        draft.state = State::Sending;
        let mut request = self.site_request(About::Report, Method::Post, REPORTS);
        request.body = body;
        request.sign_in = sign_in.filter(|_| with_account);
        self.site.to_send.push(request);
        Ok(())
    }

    /// Opens the page on which the report sent can be followed.
    pub fn follow_problem_report(&mut self) {
        if let Some(State::Sent(Some(url))) = self.problem_report().map(|d| &d.state) {
            self.open_url = Some(url.clone());
        }
    }

    pub(super) fn report_answered(&mut self, answer: Option<Answer>) {
        let base = self.site_base();
        let sending = |d: &&mut Draft| d.state == State::Sending;
        let Some(d) = self.site.report.as_mut().filter(sending) else {
            return;
        };
        let refused = answer.as_ref().is_some_and(Answer::is_signed_out);
        d.away = false;
        d.state = match answer {
            Some(a) if a.status == 201 => {
                let told: serde_json::Value = serde_json::from_slice(&a.body).unwrap_or_default();
                // Only a page of the site itself is opened.
                let url = told["url"].as_str().filter(|u| page_of(u, &base).is_some());
                State::Sent(url.map(str::to_owned))
            }
            a => State::Failed(Failure::of(a.as_ref())),
        };
        if d.with_account && refused {
            // Nothing was stored; the person may send it without the account.
            self.signed_out_by_site();
        } else if matches!(d.state, State::Failed(_)) {
            log::info!(target: "kangal_core::site", "the problem report was not sent; it is kept as a file");
            self.keep_problem_report();
        }
    }
}
