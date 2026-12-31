// SPDX-License-Identifier: AGPL-3.0-or-later
//! The account as a session has it (docs/design/site.md, "The account").
//! Everything here is for the person at the window; agents only see whether
//! somebody is signed in.

use super::account::{checked, Agreed, Member, Stage, Waiting};
use super::link::Body;
use super::{About, AccountState, Answer, Method, Order, Outcome, SignIn, Stays, Step, Store, Who};
use crate::i18n::tr;
use crate::session::Session;

/// A sign-in is given up after so many questions in a row without an answer
/// of the site.
const MOST_MISSED: u32 = 4;
/// The program asks at least so often, however often it is told to go slower.
const MOST_INTERVAL: u64 = 600;
const CODE: &str = "api/v1/device";
const TOKEN: &str = "api/v1/device/token";
const ME: &str = "api/v1/me";
const MY_TOKEN: &str = "api/v1/me/token";

/// What the person reads on the site to know this program by: the system and
/// nothing of the computer.
fn own_name() -> String {
    let system = match super::notices::system() {
        "windows" => "Windows",
        "macos" => "macOS",
        "web" => "the web",
        _ => "Linux",
    };
    format!("{} on {system}", crate::name::SHOWN)
}

pub(super) fn json(value: serde_json::Value) -> Body {
    Body {
        media: "application/json".to_owned(),
        bytes: value.to_string().into_bytes(),
    }
}

impl Session {
    pub fn account_state(&self) -> AccountState<'_> {
        if !self.accounts_live() {
            return AccountState::Out;
        }
        match &self.site.account.stage {
            Stage::Out => AccountState::Out,
            Stage::Asking => AccountState::Asking,
            Stage::Waiting(w) => AccountState::Waiting {
                code: &w.user_code,
                address: format!("{}/device", self.site_base()),
                left: w.until.saturating_sub(self.site.now),
            },
            Stage::In(m) => AccountState::In {
                who: m.who.as_ref(),
                stays: m.stays,
            },
        }
    }

    pub fn signed_in(&self) -> bool {
        self.sign_in_for_site().is_some()
    }

    /// What the person has to know of the account (a text key).
    pub fn account_note(&self) -> Option<&'static str> {
        self.site.account.note
    }

    /// The sign-in, if it was given by the site that is asked now.
    pub(super) fn sign_in_for_site(&self) -> Option<SignIn> {
        let account = &self.site.account;
        let own = self.accounts_live() && account.base.as_ref() == Some(&self.site_base());
        let member = account.member().filter(|_| own)?;
        Some(member.sign_in.clone())
    }

    // ---- the window ---------------------------------------------------------

    pub fn account_open(&self) -> bool {
        self.site.account.open && self.accounts_live()
    }

    pub fn open_account(&mut self) {
        self.site.account.open = true;
        self.ask_who();
    }

    /// Closes the window, and gives a sign-in up that has not come.
    pub fn close_account(&mut self) {
        self.cancel_sign_in();
        self.site.account.open = false;
        self.site.account.note = None;
    }

    // ---- signing in and out -------------------------------------------------

    /// Asks the site for a code.
    pub fn sign_in(&mut self) {
        if !self.accounts_live() {
            return;
        }
        self.follow_account();
        if !matches!(self.site.account.stage, Stage::Out) {
            return;
        }
        let account = &mut self.site.account;
        account.open = true;
        account.note = None;
        account.turn += 1;
        account.stage = Stage::Asking;
        let said = serde_json::json!({"name": own_name(), "language": self.site_language()});
        self.ask_account(Step::Code, Method::Post, CODE, Some(json(said)));
    }

    pub fn cancel_sign_in(&mut self) {
        let stage = &self.site.account.stage;
        if matches!(stage, Stage::Asking | Stage::Waiting(_)) {
            self.site.account.leave();
        }
    }

    /// Opens the page on which the person compares the code, once more.
    pub fn open_sign_in_page(&mut self) {
        if let Stage::Waiting(w) = &self.site.account.stage {
            let page = format!("/device?code={}", w.user_code);
            self.open_url = Some(self.site_address(&page));
        }
    }

    /// This program is signed out here and on the site.
    pub fn sign_out(&mut self) {
        let Some(sign_in) = self.sign_in_for_site() else {
            return;
        };
        self.withdraw(self.site_base(), sign_in);
        self.site.account.note = None;
        self.forget_sign_in();
    }

    /// Asks the site at `base` to take no more notice of `sign_in`.
    fn withdraw(&mut self, base: String, sign_in: SignIn) {
        let about = About::Account(Step::SignOut, self.site.account.turn);
        let mut request = self.site_request(about, Method::Delete, MY_TOKEN);
        request.url = format!("{base}/{MY_TOKEN}");
        request.sign_in = Some(sign_in);
        self.site.to_send.push(request);
    }

    /// The site does not know the sign-in any more: it is forgotten, and the
    /// person is told once.
    pub(super) fn signed_out_by_site(&mut self) {
        if self.site.account.member().is_none() {
            return;
        }
        self.site.account.note = Some("acct_signed_out");
        self.set_status_message(tr(self.lang, "acct_signed_out").to_owned(), false);
        // An answer half written stays for the next sign-in.
        let answer = std::mem::take(&mut self.site.account.reports.answer);
        self.forget_sign_in();
        self.site.account.reports.answer = answer;
    }

    /// Says `key` in the window of the account; when it is closed, as after Sign Out
    /// in the Help menu, among the messages.
    fn tell_of_account(&mut self, key: &'static str) {
        self.site.account.note = Some(key);
        if !self.account_open() {
            self.set_status_message(tr(self.lang, key).to_owned(), false);
        }
    }

    fn forget_sign_in(&mut self) {
        let account = &mut self.site.account;
        account.leave();
        if let Some(base) = account.base.clone() {
            account.orders.push(Order::Forget { base });
        }
        self.no_account_for_report();
    }

    fn no_account_for_report(&mut self) {
        if let Some(d) = self.site.report.as_mut().filter(|d| d.is_open()) {
            d.with_account = false;
        }
    }

    fn enter(&mut self, sign_in: SignIn, who: Option<Who>, stays: Stays) {
        self.site.account.stage = Stage::In(Member {
            sign_in,
            who,
            asked_who: false,
            stays,
        });
        if let Some(d) = self.site.report.as_mut().filter(|d| d.is_open()) {
            d.with_account = true;
        }
        let account = &self.site.account;
        if account.open || account.reports.open || self.site.report.is_some() {
            self.ask_who();
        }
        if self.my_reports_open() {
            self.ask_my_reports(1);
        }
    }

    /// Asks who is signed in once a window shows it, not before.
    pub(super) fn ask_who(&mut self) {
        if !self.signed_in() {
            return;
        }
        let member = self.site.account.member_mut();
        if let Some(m) = member.filter(|m| m.who.is_none() && !m.asked_who) {
            m.asked_who = true;
            self.ask_account(Step::Me, Method::Get, ME, None);
        }
    }

    // ---- the site -----------------------------------------------------------

    /// Asks the site at `path` something about the account.
    pub(super) fn ask_account(
        &mut self,
        step: Step,
        method: Method,
        path: &str,
        body: Option<Body>,
    ) {
        let about = About::Account(step, self.site.account.turn);
        let mut request = self.site_request(about, method, path);
        request.body = body;
        if !matches!(step, Step::Code | Step::Token) {
            request.sign_in = self.sign_in_for_site();
        }
        self.site.to_send.push(request);
    }

    /// Asks whether the person has agreed, when it is time to; and looks in
    /// the store when the site is another one than before.
    pub(super) fn follow_account(&mut self) {
        if !self.accounts_live() {
            return;
        }
        let (base, now) = (self.site_base(), self.site.now);
        let account = &mut self.site.account;
        if account.base.as_ref() != Some(&base) {
            account.leave();
            account.base = Some(base.clone());
            account.orders.push(Order::Look { base });
            self.no_account_for_report();
            return;
        }
        if account.looks_for_answers && account.member().is_some() {
            account.looks_for_answers = false;
            self.ask_my_reports(1);
            return;
        }
        let Stage::Waiting(w) = &mut account.stage else {
            return;
        };
        if now >= w.until && !w.asking {
            account.leave();
            account.note = Some("acct_expired");
        } else if now >= w.next_at && !w.asking {
            w.asking = true;
            let said = serde_json::json!({"device_code": w.device_code.0});
            self.ask_account(Step::Token, Method::Post, TOKEN, Some(json(said)));
        }
    }

    pub(super) fn account_answered(&mut self, step: Step, turn: u32, answer: Option<Answer>) {
        if step == Step::SignOut {
            // One that the site does not know is signed out too.
            if !answer.is_some_and(|a| a.status == 204 || a.is_signed_out()) {
                self.tell_of_account("acct_not_withdrawn");
            }
            return;
        }
        if turn != self.site.account.turn {
            if step == Step::Token {
                self.too_late(turn, answer.as_ref());
            }
            return;
        }
        let refused = answer.as_ref().is_some_and(Answer::is_signed_out);
        match step {
            Step::Code => self.code_answered(answer.as_ref()),
            Step::Token => self.token_answered(answer.as_ref()),
            _ if refused => self.signed_out_by_site(),
            Step::Me => {
                let who = answer.filter(|a| a.status == 200);
                let who = who.and_then(|a| Who::read(&serde_json::from_slice(&a.body).ok()?));
                if let Some(m) = self.site.account.member_mut() {
                    // Without an answer the next window asks again.
                    m.asked_who = false;
                    m.who = who.or(m.who.take());
                }
            }
            _ => self.my_reports_answered(step, answer),
        }
    }

    /// The person has given a sign-in up and it comes all the same: it is
    /// withdrawn.
    fn too_late(&mut self, turn: u32, answer: Option<&Answer>) {
        let given_up = &mut self.site.account.given_up;
        let Some(at) = given_up.iter().position(|(t, _)| *t == turn) else {
            return;
        };
        let (_, base) = given_up.remove(at);
        if let Some(Agreed::Yes(sign_in, _)) = answer.map(Agreed::read) {
            self.withdraw(base, sign_in);
        }
    }

    fn code_answered(&mut self, answer: Option<&Answer>) {
        let ok = answer.filter(|a| a.status == 200);
        let now = self.site.now;
        if let Some(waiting) = ok.and_then(|a| Waiting::read(a, now)) {
            self.site.account.stage = Stage::Waiting(waiting);
            self.open_sign_in_page();
            return;
        }
        self.site.account.leave();
        self.site.account.note = Some(match answer.map(|a| a.status) {
            None => "acct_unreached",
            Some(429) => "acct_often",
            Some(503) => "acct_closed",
            _ => "acct_failed",
        });
    }

    fn token_answered(&mut self, answer: Option<&Answer>) {
        let now = self.site.now;
        let account = &mut self.site.account;
        let Stage::Waiting(w) = &mut account.stage else {
            return;
        };
        w.asking = false;
        let Some(answer) = answer else {
            w.missed += 1;
            // Each time twice as long, and in the end no more.
            w.next_at = now.saturating_add(w.interval << w.missed);
            if w.missed >= MOST_MISSED {
                account.leave();
                account.note = Some("acct_unreached");
            }
            return;
        };
        w.missed = 0;
        match Agreed::read(answer) {
            Agreed::NotYet(more) => w.next_at = now.saturating_add(w.interval.max(more)),
            Agreed::Slower => {
                w.interval = (w.interval + 5).min(MOST_INTERVAL);
                w.next_at = now + w.interval;
            }
            Agreed::No(why) => {
                account.leave();
                account.note = Some(why);
            }
            Agreed::Yes(sign_in, who) => {
                if let Some(base) = account.base.clone() {
                    let sign_in = sign_in.clone();
                    account.orders.push(Order::Keep { base, sign_in });
                }
                self.enter(sign_in, who, Stays::Unknown);
            }
        }
    }

    // ---- the store ----------------------------------------------------------

    /// Hands `store` what is asked of it and takes what came of it; the
    /// window calls it every frame. `true` while an outcome is awaited.
    pub fn serve_store(&mut self, store: &mut dyn Store) -> bool {
        for order in std::mem::take(&mut self.site.account.orders) {
            self.site.account.orders_open += 1;
            store.start(order);
        }
        while let Some(kept) = store.poll() {
            let account = &mut self.site.account;
            account.orders_open = account.orders_open.saturating_sub(1);
            if account.base.as_ref() == Some(&kept.base) {
                self.take_outcome(kept.outcome);
            }
        }
        self.site.account.orders_open > 0
    }

    fn take_outcome(&mut self, outcome: Outcome) {
        let is_out = matches!(self.site.account.stage, Stage::Out);
        match outcome {
            Outcome::Found(s) if is_out => {
                if let Some(sign_in) = checked(&s.0) {
                    self.enter(sign_in, None, Stays::Stored);
                }
            }
            Outcome::Stored | Outcome::NotStored => {
                if let Some(m) = self.site.account.member_mut() {
                    m.stays = match outcome {
                        Outcome::Stored => Stays::Stored,
                        _ => Stays::ThisRun,
                    };
                }
            }
            Outcome::NotForgotten => self.tell_of_account("acct_not_forgotten"),
            Outcome::Found(_) | Outcome::NotFound | Outcome::Forgotten => {}
        }
    }
}
