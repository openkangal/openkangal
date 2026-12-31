// SPDX-License-Identifier: AGPL-3.0-or-later
//! The project's site with the switch off and on (docs/design/site.md),
//! with a stand-in for the network.

use crate::command::FileRequest;
use crate::diag::zip;
use crate::options::RowValue;
use crate::site::{
    pages, About, Answer, Check, Kind, Link, Place, Reply, Request, State, ACCOUNTS, ADDRESS, LIVE,
    NEWER, NEWS, RELEASES, SUPPORT,
};
use crate::version::{GUIDE_URL, ISSUES_NEW_URL};
use crate::workspace::Workspace;
use std::collections::VecDeque;

/// 10 February 2027.
pub const NOW: u64 = 1_802_217_600;
const DAY: u64 = 24 * 3600;

/// Answers what it is told to, in order; what it was asked stays.
#[derive(Default)]
pub struct StandIn {
    pub asked: Vec<Request>,
    pub replies: VecDeque<Reply>,
}

impl Link for StandIn {
    fn start(&mut self, request: Request) {
        self.asked.push(request);
    }

    fn poll(&mut self) -> Option<Reply> {
        self.replies.pop_front()
    }
}

const WALL: &str = "<!DOCTYPE html><title>Checking your browser</title>";

/// What a host, a firewall or the net of a hotel may answer: status, media
/// type, body.
pub const IMPOSTORS: [(u16, &str, &str); 6] = [
    (200, "text/html; charset=utf-8", WALL),
    (200, "", ""),
    (401, "text/html", WALL),
    (403, "text/html", WALL),
    (503, "text/html", WALL),
    (200, "application/json", "{\"status\": \"ok\"}"),
];

impl StandIn {
    pub fn answer(&mut self, about: About, status: u16, body: &str) {
        self.reply(about, status, None, body);
    }

    /// An error without a `body` has its word.
    fn reply(&mut self, about: About, status: u16, retry_after: Option<u64>, body: &str) {
        let body = match (status, body) {
            (401, "") => "{\"error\": \"signed_out\"}",
            (400.., "") => "{\"error\": \"some_word\"}",
            (_, body) => body,
        };
        let answer = Some(Answer {
            status,
            retry_after,
            etag: None,
            media: Some("application/json".into()),
            body: body.as_bytes().to_vec(),
        });
        self.replies.push_back(Reply { about, answer });
    }

    /// Somebody in front of the site answers in its place.
    pub fn impostor(&mut self, about: About, says: (u16, &str, &str)) {
        let answer = Some(Answer {
            status: says.0,
            media: Some(says.1.to_owned()).filter(|m| !m.is_empty()),
            body: says.2.as_bytes().to_vec(),
            ..Answer::default()
        });
        self.replies.push_back(Reply { about, answer });
    }
}

pub fn live() -> Workspace {
    let mut ws = Workspace::new();
    ws.set_site_live(true);
    ws
}

pub fn choose(ws: &mut Workspace, row: &'static crate::options::Row, value: RowValue) {
    let mut options = ws.cx.options.clone();
    assert!(options.set(row, &value).is_ok());
    ws.change_options(options);
}

/// The address of a page as the program opens it.
fn page(base: &str, name: &str) -> String {
    format!("{base}/{name}?lang=en&v={}", crate::version::NUMBER)
}

/// A report with a message, sent.
fn sent(ws: &mut Workspace, link: &mut StandIn) {
    assert!(ws.run("report_problem"));
    ws.problem_report_mut().unwrap().message = "The hole is gone.".into();
    assert_eq!(ws.send_problem_report(), Ok(()));
    assert!(ws.serve_site(link, NOW), "an answer is awaited");
    assert_eq!(ws.problem_report().unwrap().state(), &State::Sending);
}

fn kept(ws: &mut Workspace) -> Vec<(String, Vec<u8>)> {
    match ws.cx.file_request.take() {
        Some(FileRequest::Export {
            extension, bytes, ..
        }) => {
            assert_eq!(extension, "zip");
            zip::read(&bytes).unwrap()
        }
        _ => panic!("no file is offered"),
    }
}

fn names(files: &[(String, Vec<u8>)]) -> Vec<&str> {
    files.iter().map(|(name, _)| name.as_str()).collect()
}

#[test]
fn without_the_site_everything_is_as_before() {
    const { assert!(LIVE, "people learn of a newer version") };
    const { assert!(ACCOUNTS, "a person may sign in") };
    let mut ws = Workspace::new();
    assert!(ws.site_live());
    ws.set_site_live(false);
    assert!(!ws.site_live());
    ws.ask_for_notices(NOW);
    ws.check_for_newer(NOW);
    ws.open_site(pages::SUPPORT);
    assert_eq!(ws.take_open_url(), None);
    assert!(!ws.shows_support());
    assert!(ws.newer_version().is_none());
    assert!(ws.run("report_problem"));
    assert!(ws.take_open_url().unwrap().starts_with(ISSUES_NEW_URL));
    assert!(ws.problem_report().is_none());
    assert!(ws.run("open_guide"));
    assert_eq!(ws.take_open_url().as_deref(), Some(GUIDE_URL));
    // A report can be written and kept, not sent.
    ws.open_problem_report();
    ws.problem_report_mut().unwrap().message = "The hole is gone.".into();
    assert_eq!(ws.send_problem_report(), Err("err_site_not_live"));
    assert!(ws.keep_problem_report());
    assert_eq!(
        names(&kept(&mut ws)),
        ["message.txt", "report.json", "language.txt"]
    );
    let mut link = StandIn::default();
    assert!(!ws.serve_site(&mut link, NOW));
    assert!(link.asked.is_empty(), "{:?}", link.asked);
}

#[test]
fn a_report_goes_as_it_was_shown_and_only_when_sent() {
    let mut ws = live();
    let mut link = StandIn::default();
    // The running command may be the problem: it stays.
    assert!(ws.run("sketch"));
    assert!(ws.run("report_problem"));
    assert_eq!(ws.active_id(), Some("sketch"));
    assert_eq!(ws.take_open_url(), None);
    let draft = ws.problem_report_mut().unwrap();
    assert!(!draft.with_log && !draft.with_picture && !draft.with_email);
    assert_eq!(ws.send_problem_report(), Err("err_site_no_message"));
    let draft = ws.problem_report_mut().unwrap();
    draft.message = "The hole is gone.".into();
    draft.with_email = true;
    draft.email = "someone@example.org".into();
    let shown: Vec<(&str, Vec<u8>)> = draft
        .parts()
        .iter()
        .map(|p| (p.name, p.bytes.to_vec()))
        .collect();
    let parts: Vec<&str> = shown.iter().map(|(name, _)| *name).collect();
    assert_eq!(parts, ["message", "report", "language", "email"]);
    assert!(!ws.serve_site(&mut link, NOW) && link.asked.is_empty());

    assert_eq!(ws.send_problem_report(), Ok(()));
    assert!(ws.problem_report_mut().is_none(), "it is on its way");
    assert_eq!(ws.send_problem_report(), Err("err_site_no_report"));
    assert!(ws.serve_site(&mut link, NOW));
    let [request] = &link.asked[..] else {
        panic!("{:?}", link.asked);
    };
    assert_eq!(request.about, About::Report);
    assert_eq!(request.url, "https://openkangal.com/api/v1/reports");
    assert_eq!(request.sign_in, None, "no account is needed");
    let agent = format!("OpenKangal/{}", crate::version::NUMBER);
    assert_eq!(request.agent, agent);
    let body = request.body.as_ref().unwrap();
    assert!(body.media.starts_with("multipart/form-data; boundary="));
    let text = String::from_utf8(body.bytes.clone()).unwrap();
    assert_eq!(text.matches("Content-Disposition").count(), shown.len());
    for (name, bytes) in &shown {
        assert!(text.contains(&format!("name=\"{name}\"")));
        assert!(text.contains(std::str::from_utf8(bytes).unwrap()));
    }
    let facts: serde_json::Value = serde_json::from_slice(&shown[1].1).unwrap();
    assert_eq!(facts["openkangal_bug_report"], 1);

    let page = "https://openkangal.com/r/abc";
    let told = format!("{{\"id\": \"K7F3MQ2A\", \"url\": \"{page}\"}}");
    link.answer(About::Report, 201, &told);
    assert!(!ws.serve_site(&mut link, NOW));
    let state = ws.problem_report().unwrap().state().clone();
    assert_eq!(state, State::Sent(Some(page.into())));
    assert!(ws.cx.file_request.is_none());
    ws.follow_problem_report();
    assert_eq!(ws.take_open_url().as_deref(), Some(page));
    ws.close_problem_report();
    assert!(ws.problem_report().is_none());
}

#[test]
fn what_is_not_taken_is_kept_as_a_file_and_told() {
    for (status, wait, why, minutes) in [
        (413, None, "site_failed_large", None),
        (422, None, "site_failed_form", None),
        (429, Some(90), "site_failed_often", Some(2)),
        (503, None, "site_failed_closed", None),
        (200, None, "site_failed_unreached", None),
        (500, None, "site_failed_other", None),
        (0, None, "site_failed_unreached", None),
    ] {
        let mut ws = live();
        let mut link = StandIn::default();
        sent(&mut ws, &mut link);
        // Closed meanwhile: it comes back to say that it did not arrive.
        ws.close_problem_report();
        assert!(ws.problem_report().is_none());
        if status == 0 {
            let about = About::Report;
            link.replies.push_back(Reply {
                about,
                answer: None,
            });
        } else {
            link.reply(About::Report, status, wait, "");
        }
        assert!(!ws.serve_site(&mut link, NOW));
        let State::Failed(failure) = ws.problem_report().unwrap().state().clone() else {
            panic!("{status}");
        };
        assert_eq!((failure.why, failure.minutes), (why, minutes), "{status}");
        let files = kept(&mut ws);
        assert_eq!(files[0].1, b"The hole is gone.", "{status}");
        // It can be sent again.
        assert_eq!(ws.send_problem_report(), Ok(()));
    }
}

#[test]
fn what_stands_in_front_of_the_site_does_not_take_a_report() {
    for says in IMPOSTORS.into_iter().chain([(201, "text/html", WALL)]) {
        let mut ws = live();
        let mut link = StandIn::default();
        sent(&mut ws, &mut link);
        link.impostor(About::Report, says);
        assert!(!ws.serve_site(&mut link, NOW));
        let State::Failed(failure) = ws.problem_report().unwrap().state().clone() else {
            panic!("{says:?}");
        };
        assert_eq!(failure.why, "site_failed_unreached", "{says:?}");
        assert_eq!(kept(&mut ws)[0].1, b"The hole is gone.", "{says:?}");
    }
}

#[test]
fn what_stands_in_front_of_the_site_brings_no_notices() {
    for says in IMPOSTORS {
        let mut ws = told();
        hears(&mut ws, NEWS_OF_THE_DAY);
        let mut link = StandIn::default();
        ws.ask_for_notices(NOW + DAY);
        link.impostor(About::Notices, says);
        assert!(!ws.serve_site(&mut link, NOW + DAY));
        assert_eq!(link.asked.len(), 1, "no other host is asked");
        assert_eq!(ws.notices_check(), Check::Unreached, "{says:?}");
        assert!(ws.newer_version().is_some(), "what is known stays");
        assert!(!ws.notices_open());
        // It is asked again after an hour, not after a day.
        ws.ask_for_notices(NOW + DAY + 3600);
        ws.serve_site(&mut link, NOW + DAY + 3600);
        assert_eq!(link.asked.len(), 2, "{says:?}");
    }
}

/// "Not modified" answers only who sent the mark of an answer.
#[test]
fn not_modified_is_no_answer_to_a_first_question() {
    let mut ws = told();
    let mut link = StandIn::default();
    ws.ask_for_notices(NOW);
    link.impostor(About::Notices, (304, "", ""));
    ws.serve_site(&mut link, NOW);
    assert_eq!(ws.notices_check(), Check::Unreached);
    ws.ask_for_notices(NOW + 3600);
    ws.serve_site(&mut link, NOW + 3600);
    assert_eq!(link.asked.len(), 2, "it is asked again after an hour");
}

/// A mark that no head of a request can hold is not kept.
#[test]
fn an_odd_mark_is_left_out() {
    for etag in ["a\r\nb".to_owned(), "x".repeat(300)] {
        let mut ws = told();
        let mut link = StandIn::default();
        ws.ask_for_notices(NOW);
        link.answer(About::Notices, 200, NEWS_OF_THE_DAY);
        let answer = link.replies[0].answer.as_mut().unwrap();
        answer.etag = Some(etag);
        ws.serve_site(&mut link, NOW);
        ws.ask_for_notices(NOW + DAY);
        ws.serve_site(&mut link, NOW + DAY);
        assert_eq!(link.asked[1].etag, None);
    }
}

/// No time that comes from outside, or from the preferences, runs over.
#[test]
fn a_wait_without_end_is_a_day() {
    let mut ws = live();
    let mut link = StandIn::default();
    sent(&mut ws, &mut link);
    link.reply(About::Report, 429, Some(u64::MAX), "");
    ws.serve_site(&mut link, NOW);
    let State::Failed(failure) = ws.problem_report().unwrap().state() else {
        panic!("it failed");
    };
    assert_eq!(failure.minutes, Some(24 * 60));

    let mut ws = told();
    hears(&mut ws, NEWS_OF_THE_DAY);
    let kept = ws.take_notices_change().unwrap();
    let odd = kept.replace(&NOW.to_string(), &u64::MAX.to_string());
    assert_ne!(odd, kept);
    let mut ws = live();
    ws.set_known_notices(&odd);
    ws.ask_for_notices(NOW);
    let mut link = StandIn::default();
    ws.serve_site(&mut link, NOW);
    assert_eq!(link.asked.len(), 1, "a time to come is a wrong one");
}

/// Before the first question the person may say no, and then nothing is asked.
#[test]
fn who_declines_is_not_asked_for() {
    let mut ws = live();
    assert!(ws.may_decline_notices());
    ws.decline_notices();
    assert!(!ws.has_to_tell_of_notices());
    assert!(ws.cx.options.flag(&RELEASES), "one switch is enough");
    let mut link = StandIn::default();
    ws.ask_for_notices(NOW);
    assert!(!ws.serve_site(&mut link, NOW) && link.asked.is_empty());
    // Turned on later it needs no word more.
    choose(&mut ws, &NEWER, RowValue::Flag(true));
    ws.ask_for_notices(NOW);
    ws.serve_site(&mut link, NOW);
    assert_eq!(link.asked.len(), 1);
}

/// It comes over the view once, also when nobody answers; it stays unread, and nothing
/// is asked, not by hand either.
#[test]
fn a_question_without_an_answer_comes_once_and_stays_unread() {
    let mut ws = live();
    assert!(ws.first_word_is_due());
    ws.first_word_stands();
    let kept = ws.take_notices_change().unwrap();
    let mut ws = live();
    ws.set_known_notices(&kept);
    assert!(!ws.first_word_is_due() && ws.has_to_tell_of_notices());
    ws.open_notices();
    assert_eq!(ws.unread_notices(), 1);
    let mut link = StandIn::default();
    ws.ask_for_notices(NOW);
    ws.check_for_newer(NOW);
    assert!(!ws.serve_site(&mut link, NOW) && link.asked.is_empty());
    ws.told_of_notices();
    assert_eq!(ws.unread_notices(), 0);
    ws.check_for_newer(NOW);
    ws.serve_site(&mut link, NOW);
    assert_eq!(link.asked.len(), 1);
}

#[test]
fn an_address_elsewhere_is_not_opened() {
    for url in [
        "https://openkangal.com.example.org/r/1",
        "https://openkangal.com/r/ 1",
    ] {
        let mut ws = live();
        let mut link = StandIn::default();
        sent(&mut ws, &mut link);
        let told = format!("{{\"id\": \"1\", \"url\": \"{url}\"}}");
        link.answer(About::Report, 201, &told);
        ws.serve_site(&mut link, NOW);
        assert_eq!(ws.problem_report().unwrap().state(), &State::Sent(None));
        ws.follow_problem_report();
        assert_eq!(ws.take_open_url(), None);
    }
}

#[test]
fn the_report_goes_along_to_another_document() {
    let mut ws = live();
    let mut link = StandIn::default();
    sent(&mut ws, &mut link);
    ws.new_document();
    assert!(ws.site_live());
    let page = "https://openkangal.com/r/abc";
    let told = format!("{{\"id\": \"1\", \"url\": \"{page}\"}}");
    link.answer(About::Report, 201, &told);
    assert!(!ws.serve_site(&mut link, NOW));
    let state = ws.problem_report().unwrap().state();
    assert_eq!(state, &State::Sent(Some(page.into())));
}

/// A session of a person who knows that the program asks.
fn told() -> Workspace {
    let mut ws = live();
    assert!(ws.has_to_tell_of_notices());
    ws.told_of_notices();
    assert!(!ws.has_to_tell_of_notices());
    ws
}

const NEWS_OF_THE_DAY: &str = r#"{
    "latest": {"version": "900.1.0", "url": "/changelog#900.1.0", "security": false},
    "notices": [
        {"id": "r", "kind": "release", "title": {"en": "Out"}, "text": {"en": "It is."},
         "url": "/changelog", "from": "2027-02-01T09:00:00Z"},
        {"id": "n", "kind": "news", "title": {"en": "News"}, "text": {"en": "Of us."}}
    ]}"#;

#[test]
fn notices_are_asked_for_once_a_day_after_the_person_was_told() {
    let mut ws = live();
    let mut link = StandIn::default();
    ws.ask_for_notices(NOW);
    assert!(
        !ws.serve_site(&mut link, NOW),
        "the person does not know yet"
    );
    ws.told_of_notices();
    ws.ask_for_notices(NOW);
    ws.ask_for_notices(NOW);
    ws.new_document();
    ws.ask_for_notices(NOW);
    ws.serve_site(&mut link, NOW);
    let [request] = &link.asked[..] else {
        panic!("{:?}", link.asked);
    };
    assert_eq!(request.url, "https://openkangal.com/api/v1/notices");
    assert!(request.body.is_none() && request.etag.is_none() && request.sign_in.is_none());
    let mut answer = Answer {
        status: 200,
        etag: Some("\"e\"".into()),
        media: Some("application/json".into()),
        body: NEWS_OF_THE_DAY.into(),
        ..Answer::default()
    };
    let about = About::Notices;
    let reply = |link: &mut StandIn, answer: &Answer| {
        let answer = Some(answer.clone());
        link.replies.push_back(Reply { about, answer });
    };
    reply(&mut link, &answer);
    ws.serve_site(&mut link, NOW);
    assert_eq!(ws.notices_check(), Check::Answered);
    assert_eq!(ws.newer_version().unwrap().number, "900.1.0");
    ws.ask_for_notices(NOW + DAY - 1);
    ws.serve_site(&mut link, NOW + DAY - 1);
    assert_eq!(link.asked.len(), 1);

    // The next day, after a new start: what is known is there at once.
    let kept = ws.take_notices_change().unwrap();
    assert_eq!(ws.take_notices_change(), None);
    let mut ws = live();
    ws.set_known_notices(&kept);
    let next = NOW + DAY;
    ws.ask_for_notices(next);
    ws.serve_site(&mut link, next);
    assert_eq!(link.asked[1].etag.as_deref(), Some("\"e\""));
    assert!(ws.newer_version().is_some());
    answer.status = 304;
    answer.body.clear();
    reply(&mut link, &answer);
    ws.serve_site(&mut link, next);
    assert!(ws.newer_version().is_some());
}

/// `ws` after the answer `text`.
fn hears(ws: &mut Workspace, text: &str) {
    let mut link = StandIn::default();
    ws.check_for_newer(NOW);
    link.answer(About::Notices, 200, text);
    ws.serve_site(&mut link, NOW);
    assert_eq!(link.asked.len(), 1);
}

#[test]
fn a_newer_version_is_shown_until_it_is_skipped() {
    let mut ws = told();
    hears(&mut ws, NEWS_OF_THE_DAY);
    assert!(!ws.notices_open(), "no window opens by itself");
    ws.open_notice(None);
    let page = ws.take_open_url().unwrap();
    assert!(page.starts_with("https://openkangal.com/changelog?lang=en&v="));
    assert!(page.ends_with("#900.1.0"));
    ws.skip_newer_version();
    assert!(ws.newer_version().is_none());
    hears(
        &mut ws,
        "{\"latest\": {\"version\": \"900.2.0\"}, \"notices\": []}",
    );
    assert_eq!(ws.newer_version().unwrap().number, "900.2.0");
    choose(&mut ws, &NEWER, RowValue::Flag(false));
    assert!(ws.newer_version().is_none());
    // Before the first release there is nothing.
    choose(&mut ws, &NEWER, RowValue::Flag(true));
    hears(&mut ws, "{\"latest\": null, \"notices\": []}");
    assert!(ws.newer_version().is_none());
}

#[test]
fn notices_show_by_kind_until_the_person_is_done_with_them() {
    let mut ws = told();
    hears(&mut ws, NEWS_OF_THE_DAY);
    let ids = |ws: &Workspace| -> Vec<String> { ws.notices().map(|n| n.id.clone()).collect() };
    assert_eq!(ids(&ws), ["r"], "news only when it was chosen");
    assert_eq!(ws.unread_notices(), 2, "the notice and the version");
    choose(&mut ws, &NEWS, RowValue::Flag(true));
    assert_eq!(ids(&ws), ["r", "n"]);
    ws.open_notices();
    assert_eq!((ws.notices_open(), ws.unread_notices()), (true, 0));
    ws.open_notice(Some("n"));
    assert_eq!(ws.take_open_url(), None, "it has no page");
    ws.open_notice(Some("r"));
    assert!(ws.take_open_url().is_some());
    ws.done_with_notice("r");
    assert_eq!(ids(&ws), ["n"]);
}

#[test]
fn a_fault_of_security_opens_the_list_once() {
    let fault = r#"{"latest": {"version": "900.1.0", "security": true, "oldest_good": "900.0.0"},
        "notices": [{"id": "s", "kind": "security", "title": {"en": "T"}, "text": {"en": "T"}}]}"#;
    let mut ws = told();
    hears(&mut ws, fault);
    assert!(ws.notices_open());
    assert_eq!(ws.notices().next().unwrap().kind, Kind::Security);
    assert!(ws.newer_version().unwrap().fault);
    ws.skip_newer_version();
    assert!(ws.newer_version().is_some(), "it is not skipped");
    ws.close_notices();
    hears(&mut ws, fault);
    assert!(!ws.notices_open());
}

#[test]
fn without_a_connection_there_is_silence() {
    let mut ws = told();
    let mut link = StandIn::default();
    let about = About::Notices;
    let mut at = NOW;
    for asked in 1..=2 {
        ws.ask_for_notices(at);
        ws.ask_for_notices(at + 60);
        ws.serve_site(&mut link, at);
        let answer = None;
        link.replies.push_back(Reply { about, answer });
        assert!(!ws.serve_site(&mut link, at));
        assert_eq!(link.asked.len(), asked);
        assert_eq!(ws.notices_check(), Check::Unreached);
        assert!(!ws.notices_open() && ws.unread_notices() == 0);
        ws.ask_for_notices(at + 60);
        ws.serve_site(&mut link, at + 60);
        assert_eq!(link.asked.len(), asked, "not again at once");
        at += 3600;
    }
}

#[test]
fn the_links_follow_the_table_and_its_switches() {
    let mut ws = Workspace::new();
    let names = |ws: &Workspace, place| -> Vec<&'static str> {
        let links = ws.site_links(place);
        links.map(|p| p.name).collect()
    };
    ws.set_site_live(false);
    assert!(names(&ws, Place::Help).is_empty() && names(&ws, Place::About).is_empty());
    ws.set_site_live(true);
    assert!(names(&ws, Place::Help).contains(&"contact"));
    assert!(names(&ws, Place::About).contains(&"privacy"));
    assert!(names(&ws, Place::Plugins).contains(&"plugins"));
    for p in pages::PAGES {
        let text = crate::i18n::tr(ws.lang, p.text);
        assert_ne!(text, p.text, "{} has no text", p.name);
        ws.open_site(p.name);
        let opened = ws.take_open_url();
        let wanted = match p.name.contains('?') {
            true => page("https://openkangal.com", p.name).replacen("?lang", "&lang", 1),
            false => page("https://openkangal.com", p.name),
        };
        assert_eq!(opened, Some(wanted));
        ws.set_accounts_live(false);
        ws.open_site(p.name);
        let of_account = p.name.starts_with("account");
        assert_eq!(ws.take_open_url().is_none(), of_account);
        ws.set_accounts_live(true);
    }
    ws.open_site("elsewhere");
    assert_eq!(ws.take_open_url(), None);
}

#[test]
fn nothing_is_asked_when_the_options_are_off() {
    let mut ws = told();
    let mut link = StandIn::default();
    // The one switch, though the notices of releases are on.
    choose(&mut ws, &NEWER, RowValue::Flag(false));
    assert!(!ws.has_to_tell_of_notices());
    ws.ask_for_notices(NOW);
    assert!(!ws.serve_site(&mut link, NOW) && link.asked.is_empty());
}

#[test]
fn the_support_buttons_can_be_hidden() {
    let mut ws = live();
    assert!(ws.shows_support());
    ws.hide_support();
    assert!(!ws.shows_support());
    assert!(!ws.cx.options.flag(&SUPPORT));
    choose(&mut ws, &SUPPORT, RowValue::Flag(true));
    assert!(ws.shows_support());
}

#[test]
fn another_address_is_used_everywhere() {
    let mut ws = live();
    let mut link = StandIn::default();
    let own = "http://localhost:8000/";
    choose(&mut ws, &ADDRESS, RowValue::Text(own.into()));
    assert!(ws.run("open_guide"));
    let guide = page("http://localhost:8000", "guide");
    assert_eq!(ws.take_open_url(), Some(guide));
    sent(&mut ws, &mut link);
    assert_eq!(link.asked[0].url, "http://localhost:8000/api/v1/reports");
    let not_encrypted = "http://example.org";
    choose(&mut ws, &ADDRESS, RowValue::Text(not_encrypted.into()));
    let support = page("https://openkangal.com", "support");
    assert_eq!(ws.site_page(pages::SUPPORT), support);
}
