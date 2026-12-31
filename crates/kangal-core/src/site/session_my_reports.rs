// SPDX-License-Identifier: AGPL-3.0-or-later
//! The person's own reports as a session has them (docs/design/site.md, "My
//! reports").

use super::my_reports::MOST_TEXT;
use super::session_account::json;
use super::{Answer, Failure, Method, MyReports, Step};
use crate::session::Session;

const REPORTS: &str = "api/v1/reports";

fn failed(why: &'static str) -> Option<Failure> {
    let minutes = None;
    Some(Failure { why, minutes })
}

impl Session {
    pub fn my_reports(&self) -> &MyReports {
        &self.site.account.reports
    }

    /// For the two texts the person writes.
    pub fn my_reports_mut(&mut self) -> &mut MyReports {
        &mut self.site.account.reports
    }

    pub fn my_reports_open(&self) -> bool {
        self.site.account.reports.open && self.accounts_live()
    }

    /// Shows the list, and asks for it anew.
    pub fn open_my_reports(&mut self) {
        self.site.account.reports.open = true;
        self.ask_who();
        self.ask_my_reports(1);
    }

    pub fn close_my_reports(&mut self) {
        let reports = &mut self.site.account.reports;
        reports.open = false;
        reports.one = None;
        reports.failure = None;
    }

    /// How many reports have an answer the person has not read, as far as the
    /// list was read.
    pub fn unread_answers(&self) -> usize {
        if !self.signed_in() {
            return 0;
        }
        self.my_reports().list().iter().filter(|r| r.unread).count()
    }

    pub fn ask_my_reports(&mut self, page: u64) {
        self.ask_reports(
            Step::List,
            Method::Get,
            format!("{REPORTS}?page={page}"),
            None,
        );
    }

    /// Shows the report `id` with its answers.
    pub fn read_my_report(&mut self, id: &str) {
        if self.my_reports().list().iter().any(|r| r.id == id) {
            self.ask_reports(Step::One, Method::Get, format!("{REPORTS}/{id}"), None);
        }
    }

    /// Goes back to the list.
    pub fn leave_my_report(&mut self) {
        let reports = &mut self.site.account.reports;
        reports.one = None;
        reports.answer.clear();
        reports.failure = None;
    }

    /// Sends what the person wrote to the report that is shown.
    pub fn answer_my_report(&mut self) {
        let reports = &mut self.site.account.reports;
        let Some(one) = &reports.one else {
            return;
        };
        let text = reports.answer.trim();
        let why = match text.chars().count() {
            0 => Some("err_site_no_message"),
            n if n > MOST_TEXT => Some("err_site_message_long"),
            _ => None,
        };
        if let Some(why) = why {
            reports.failure = failed(why);
            return;
        }
        let said = json(serde_json::json!({"text": text}));
        let path = format!("{REPORTS}/{}/answers", one.id);
        self.ask_reports(Step::Answer, Method::Post, path, Some(said));
    }

    /// Takes a report sent without the account into it, by its address.
    pub fn claim_report(&mut self) {
        let below = format!("{}/r/", self.site_base());
        let reports = &mut self.site.account.reports;
        let url = reports.claim.trim();
        let secret = url.strip_prefix(&below).unwrap_or_default();
        if secret.is_empty() || !secret.bytes().all(|b| b.is_ascii_graphic()) {
            reports.failure = failed("mr_claim_address");
            return;
        }
        let said = json(serde_json::json!({"url": url}));
        let path = format!("{REPORTS}/claim");
        self.ask_reports(Step::Claim, Method::Post, path, Some(said));
    }

    /// One thing at a time: what is asked while an answer is awaited is
    /// dropped, and the buttons are grey meanwhile.
    fn ask_reports(&mut self, step: Step, method: Method, path: String, body: Option<super::Body>) {
        if !self.signed_in() || self.my_reports().is_busy() {
            return;
        }
        let reports = &mut self.site.account.reports;
        reports.busy = Some(step);
        reports.failure = None;
        self.ask_account(step, method, &path, body);
    }

    pub(super) fn my_reports_answered(&mut self, step: Step, answer: Option<Answer>) {
        let reports = &mut self.site.account.reports;
        reports.busy = None;
        let status = answer.as_ref().map(|a| a.status);
        let body = answer.as_ref().map(|a| a.body.as_slice());
        let body = body.unwrap_or_default();
        let done = match (step, status) {
            (Step::List, Some(200)) => reports.take_list(body).is_some(),
            // The window may have been closed meanwhile.
            (Step::One, Some(200)) => !reports.open || reports.take_one(body).is_some(),
            (Step::Answer, Some(201)) => {
                reports.answer.clear();
                if let Some(id) = reports.one.as_ref().map(|r| r.id.clone()) {
                    self.read_my_report(&id);
                }
                return;
            }
            (Step::Claim, Some(200)) => {
                reports.claim.clear();
                self.ask_my_reports(1);
                return;
            }
            _ => false,
        };
        if done {
            return;
        }
        reports.failure = match (step, status) {
            (Step::Claim, Some(404 | 422)) => failed("mr_claim_address"),
            (Step::Claim, Some(409)) => failed("mr_claim_other"),
            (Step::Answer, Some(409)) => failed("mr_closed"),
            (Step::Answer | Step::One, Some(404)) => failed("mr_gone"),
            _ => Some(Failure::of(answer.as_ref())),
        };
    }
}
