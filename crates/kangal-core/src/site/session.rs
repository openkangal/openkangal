// SPDX-License-Identifier: AGPL-3.0-or-later
//! The site as a session has it (docs/design/site.md): whether it is there,
//! its pages, the support buttons and the way of requests and replies.

use super::news::DAY;
use super::{base, pages, About, Link, Method, Page, Place, Reply, Request, SUPPORT};
use crate::i18n::Lang;
use crate::options::RowValue;
use crate::session::Session;

impl Session {
    /// Is the project's site there? While it is not, nothing of it shows. A
    /// debug build takes the one whose address stands in the settings for a
    /// site that is there: so it is tried before it opens.
    pub fn site_live(&self) -> bool {
        self.site.live || super::on_trial(&self.cx.options)
    }

    /// For a trial of what the switch [`super::LIVE`] turns on.
    pub fn set_site_live(&mut self, live: bool) {
        self.site.live = live;
    }

    /// Can a person sign in? A trial of the site takes the accounts with it.
    pub fn accounts_live(&self) -> bool {
        self.site_live() && (self.site.accounts || super::on_trial(&self.cx.options))
    }

    /// For a trial of what the switch [`super::ACCOUNTS`] turns on.
    pub fn set_accounts_live(&mut self, live: bool) {
        self.site.accounts = live;
    }

    /// The address of the page `name` of the site, in the person's language.
    /// The version goes along so that the page fits it; nothing else does.
    pub fn site_page(&self, name: &str) -> String {
        self.site_address(&format!("/{name}"))
    }

    /// The same for a page with a place in it: `/changelog#0.3.0`.
    pub(super) fn site_address(&self, page: &str) -> String {
        let (page, place) = match page.split_once('#') {
            Some((page, place)) => (page, format!("#{place}")),
            None => (page, String::new()),
        };
        let and = if page.contains('?') { '&' } else { '?' };
        let (base, lang) = (self.site_base(), self.site_language());
        let version = crate::version::NUMBER;
        format!("{base}{page}{and}lang={lang}&v={version}{place}")
    }

    /// The address of `path` at the site and the name the program gives itself
    /// there, for what the front end asks by itself (the package of a newer version).
    pub fn site_question(&self, path: &str) -> (String, String) {
        let request = self.site_request(About::Notices, Method::Get, path);
        (request.url, request.agent)
    }

    pub(super) fn site_base(&self) -> String {
        base(&self.cx.options)
    }

    /// The person's language as the site names it.
    pub(super) fn site_language(&self) -> &'static str {
        match self.lang {
            Lang::En => "en",
            Lang::Tr => "tr",
        }
    }

    /// Something asked of the site at `path` below its address.
    pub(super) fn site_request(&self, about: About, method: Method, path: &str) -> Request {
        Request {
            about,
            method,
            url: format!("{}/{path}", self.site_base()),
            agent: format!("{}/{}", crate::name::SHOWN, crate::version::NUMBER),
            etag: None,
            body: None,
            sign_in: None,
        }
    }

    /// The pages that have a link at `place`.
    pub fn site_links(&self, place: Place) -> impl Iterator<Item = &'static Page> {
        let (live, accounts) = (self.site_live(), self.accounts_live());
        let here = move |p: &&Page| p.shown.contains(&place) && p.is_on(live, accounts);
        pages::PAGES.iter().filter(here)
    }

    /// Asks the front end to open the page `name` in the browser.
    pub fn open_site(&mut self, name: &str) {
        let (live, accounts) = (self.site_live(), self.accounts_live());
        if Page::named(name).is_some_and(|p| p.is_on(live, accounts)) {
            self.open_url = Some(self.site_page(name));
        }
    }

    // ---- support ------------------------------------------------------------

    pub fn shows_support(&self) -> bool {
        self.site_live() && self.cx.options.flag(&SUPPORT)
    }

    /// The person wants to see the support buttons no more; the option brings
    /// them back.
    pub fn hide_support(&mut self) {
        let mut options = self.cx.options.clone();
        // One an administrator holds stays as it is.
        if options.set(&SUPPORT, &RowValue::Flag(false)).is_ok() {
            self.change_options(options);
        }
    }

    // ---- the network --------------------------------------------------------

    /// Hands `link` what is asked for and takes what came back; the window
    /// calls it every frame, with the time in seconds since 1970. `true`
    /// while an answer is awaited.
    pub fn serve_site(&mut self, link: &mut dyn Link, now: u64) -> bool {
        self.site.now = now;
        self.follow_notices();
        self.follow_account();
        for request in std::mem::take(&mut self.site.to_send) {
            self.site.open += 1;
            link.start(request);
        }
        while let Some(reply) = link.poll() {
            self.site.open = self.site.open.saturating_sub(1);
            self.take_reply(reply);
        }
        self.site.open > 0 || !self.site.to_send.is_empty()
    }

    fn take_reply(&mut self, reply: Reply) {
        let about = reply.about;
        let answer = reply.answer.and_then(|mut a| {
            // No wait is longer than a day, whatever a head says.
            a.retry_after = a.retry_after.map(|s| s.min(DAY));
            let status = a.status;
            let own = a.of_site(about);
            if own.is_none() {
                log::info!(target: "kangal_core::site", "an answer {status} that is not of the site counts as none");
            }
            own
        });
        match about {
            About::Notices => self.notices_answered(answer),
            About::Report => self.report_answered(answer),
            About::Account(step, turn) => self.account_answered(step, turn, answer),
        }
    }
}
