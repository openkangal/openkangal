// SPDX-License-Identifier: AGPL-3.0-or-later
//! The notices of the site and the newer version as a session has them
//! (docs/design/site.md, "Notices"). Agents may read them; to skip a version,
//! to open a page and to ask at once is for the person.

use super::address::{EVENTS, NEWER, NEWS, NOTICES, RELEASES};
use super::news::{Known, News};
use super::{About, Answer, Check, Kind, Method, Newer, Notice};
use crate::options::RowValue;
use crate::session::Session;

impl Session {
    /// Does the person want the program to ask the site?
    fn wants_notices(&self) -> bool {
        self.site_live() && self.cx.options.flag(&NEWER)
    }

    /// The program has to say that it asks once a day, before it does.
    pub fn has_to_tell_of_notices(&self) -> bool {
        self.wants_notices() && !self.site.news.known.told
    }

    /// Is that word to come over the view? Once only: from then on it waits in the
    /// panel of messages until it is answered.
    pub fn first_word_is_due(&self) -> bool {
        self.has_to_tell_of_notices() && !self.site.news.known.shown
    }

    /// It stands there now.
    // Kept from its first moment on: who closes the program at once would
    // otherwise find it over the model at every start.
    pub fn first_word_stands(&mut self) {
        self.site.news.known.shown = true;
    }

    /// The person has read it.
    pub fn told_of_notices(&mut self) {
        self.site.news.known.told = true;
    }

    /// The person does not want it to ask: it never does, until they turn it on
    /// among the settings.
    pub fn decline_notices(&mut self) {
        let mut options = self.cx.options.clone();
        // One an administrator holds stays as it is.
        if options.set(&NEWER, &RowValue::Flag(false)).is_ok() {
            self.change_options(options);
        }
        self.site.news.known.told = true;
    }

    /// Can they say so? Not when the administrator holds the setting.
    pub fn may_decline_notices(&self) -> bool {
        !self.cx.options.is_locked(&NEWER)
    }

    /// Asks when a day has passed since the last answer. The window calls it
    /// every frame; without one nobody would see the answer.
    pub fn ask_for_notices(&mut self, now: u64) {
        let due = || self.site.news.is_due(&self.site_base(), now);
        if self.wants_notices() && self.site.news.known.told && due() {
            self.ask_notices(now);
        }
    }

    /// The person wants to know at once. Not before they have answered whether the
    /// program may ask at all.
    pub fn check_for_newer(&mut self, now: u64) {
        let may = self.site_live() && !self.has_to_tell_of_notices();
        if may && self.site.news.check != Check::Asking {
            self.ask_notices(now);
        }
    }

    fn ask_notices(&mut self, now: u64) {
        let mut request = self.site_request(About::Notices, Method::Get, NOTICES);
        request.etag = self.site.news.begin(&self.site_base(), now);
        self.site.to_send.push(request);
        // Answers to the person's own reports come at the same time.
        self.site.account.looks_for_answers = true;
    }

    pub(super) fn notices_answered(&mut self, answer: Option<Answer>) {
        let now = self.site.now;
        self.site.news.answered(answer, now);
        self.follow_notices();
    }

    /// Reads the answer anew when that is due. What concerns security opens
    /// the window by itself, once.
    pub(super) fn follow_notices(&mut self) {
        if !self.site_live() {
            return;
        }
        let (base, language, now) = (self.site_base(), self.site_language(), self.site.now);
        if self.site.news.follow(&base, language, now) {
            let urgent = |n: &&Notice| n.kind == Kind::Security && !self.has_read(&n.id);
            let fault = |n: &&Newer| n.fault && !self.has_read(&n.number);
            let one = self.notices().any(|n| urgent(&n));
            if one || self.newer_version().filter(fault).is_some() {
                self.open_notices();
            }
        }
    }

    pub fn notices_check(&self) -> Check {
        self.site.news.check
    }

    /// The newer version there is, if the person wants to hear of it. One
    /// that mends a fault of security cannot be skipped.
    pub fn newer_version(&self) -> Option<&Newer> {
        let wanted = self.site_live() && self.cx.options.flag(&NEWER);
        let news = &self.site.news;
        let newer = news.told.newer.as_ref().filter(|_| wanted);
        newer.filter(|n| n.fault || n.number != news.known.skipped)
    }

    /// The notices to show, the newest first.
    pub fn notices(&self) -> impl Iterator<Item = &Notice> + '_ {
        let wanted = move |n: &&Notice| {
            let row = match n.kind {
                Kind::Security => &NEWER,
                Kind::Release => &RELEASES,
                Kind::News => &NEWS,
                Kind::Event => &EVENTS,
            };
            self.site_live()
                && self.cx.options.flag(row)
                && !self.site.news.known.done.contains(&n.id)
        };
        self.site.news.told.notices.iter().filter(wanted)
    }

    fn has_read(&self, id: &str) -> bool {
        self.site.news.known.read.iter().any(|i| i == id)
    }

    /// How many the person has not seen, for the bell; answers to their
    /// reports count too, and the question whether the program may ask.
    pub fn unread_notices(&self) -> usize {
        let newer = self.newer_version().map(|n| &n.number);
        let ids = self.notices().map(|n| &n.id).chain(newer);
        ids.filter(|id| !self.has_read(id)).count()
            + self.unread_answers()
            + usize::from(self.has_to_tell_of_notices())
    }

    /// The panel of messages, which has them on top. It is there without the site too.
    pub fn notices_open(&self) -> bool {
        self.site.news.open
    }

    /// Shows the list; what stands in it counts as read.
    pub fn open_notices(&mut self) {
        let newer = self.newer_version().map(|n| n.number.clone());
        let ids: Vec<String> = self.notices().map(|n| n.id.clone()).chain(newer).collect();
        for id in ids {
            News::mark(&mut self.site.news.known.read, &id);
        }
        if self.has_to_tell_of_notices() {
            // It stands at the top of the panel.
            self.first_word_stands();
        }
        self.site.news.open = true;
    }

    pub fn close_notices(&mut self) {
        self.site.news.open = false;
    }

    /// The notice `id` is not shown any more.
    pub fn done_with_notice(&mut self, id: &str) {
        News::mark(&mut self.site.news.known.done, id);
    }

    /// The person does not want to hear of the newer version; of the one
    /// after it again.
    pub fn skip_newer_version(&mut self) {
        if let Some(number) = self.newer_version().map(|n| n.number.clone()) {
            self.site.news.known.skipped = number;
        }
    }

    /// Opens the page a notice, or without one the newer version, leads to.
    pub fn open_notice(&mut self, id: Option<&str>) {
        let page = match id {
            Some(id) => self
                .notices()
                .find(|n| n.id == id)
                .and_then(|n| n.page.clone()),
            None => self.newer_version().and_then(|n| n.page.clone()),
        };
        if let Some(page) = page {
            self.open_url = Some(self.site_address(&page));
        }
    }

    /// What the front end keeps on this computer, when it has changed.
    pub fn take_notices_change(&mut self) -> Option<String> {
        let news = &mut self.site.news;
        if news.known == news.stored {
            return None;
        }
        news.stored = news.known.clone();
        serde_json::to_string(&news.known).ok()
    }

    /// What it has kept.
    pub fn set_known_notices(&mut self, text: &str) {
        let known: Known = serde_json::from_str(text).unwrap_or_default();
        let mut news = News::default();
        news.stored = known.clone();
        news.known = known;
        self.site.news = news;
    }
}
