// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the window shows of the project's site, with the switch off and on
//! (docs/design/site.md).

use super::tests::*;
use super::App;
use crate::files::MemoryFiles;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::site::{
    About, Answer, Kept, Link, Order, Outcome, Reply, Request, SignIn, Step, Store,
};
use std::collections::VecDeque;

const PAGE: &str = "https://openkangal.com/r/abc";
const NEWS: &str = r#"{"latest": {"version": "900.1.0"}, "notices": [
    {"id": "a", "kind": "release", "title": {"en": "It is out"}, "text": {"en": "Take it."}}]}"#;
const SUPPORT: &str = "Support OpenKangal";

const CODE: &str = r#"{"device_code": "s", "user_code": "KMTR-4827"}"#;
const LIST: &str = r#"{"reports": [{"id": "7", "message": "The hole is gone", "unread": true}]}"#;
const ONE: &str = r#"{"id": "7", "message": "The hole is gone", "state": "solved",
    "answers": [{"from": "project", "text": "Mended <b>now</b>"}]}"#;

/// A store that knows of a sign-in when it is told to.
#[derive(Default)]
struct Drawer(bool, VecDeque<Kept>);

impl Store for Drawer {
    fn start(&mut self, order: Order) {
        let (base, outcome) = match order {
            Order::Look { base } if self.0 => (base, Outcome::Found(SignIn("okp_x".into()))),
            Order::Look { base } => (base, Outcome::NotFound),
            Order::Keep { base, .. } => (base, Outcome::Stored),
            Order::Forget { base } => (base, Outcome::Forgotten),
        };
        self.1.push_back(Kept { base, outcome });
    }

    fn poll(&mut self) -> Option<Kept> {
        self.1.pop_front()
    }
}

/// The window with accounts, signed in or not.
fn with_accounts(signed_in: bool) -> Harness<'static, App> {
    // Before the first frame, which looks into the store.
    let mut app = App::with_files(Box::new(MemoryFiles::default()));
    app.set_site_link(Box::<Friendly>::default());
    app.set_site_store(Box::new(Drawer(signed_in, VecDeque::new())));
    app.session.set_site_live(true);
    app.session.set_accounts_live(true);
    let mut h = harness_app(app, egui::vec2(1280.0, 800.0));
    h.run_steps(5);
    h
}

/// A site that takes every report and has a newer version.
#[derive(Default)]
struct Friendly(VecDeque<About>);

impl Link for Friendly {
    fn start(&mut self, request: Request) {
        self.0.push_back(request.about);
    }

    fn poll(&mut self) -> Option<Reply> {
        let about = self.0.pop_front()?;
        let (status, body) = match about {
            About::Notices => (200, NEWS.to_owned()),
            About::Report => (201, format!("{{\"id\": \"1\", \"url\": \"{PAGE}\"}}")),
            About::Account(step, _) => match step {
                Step::Code => (200, CODE.to_owned()),
                Step::Me => (
                    200,
                    "{\"name\": \"Ada L.\", \"email\": \"ada@example.org\"}".to_owned(),
                ),
                Step::List => (200, LIST.to_owned()),
                Step::One => (200, ONE.to_owned()),
                Step::SignOut => (204, String::new()),
                Step::Token => (400, "{\"error\": \"pending\"}".to_owned()),
                Step::Answer | Step::Claim => (503, "{\"error\": \"closed\"}".to_owned()),
            },
        };
        let answer = Some(Answer {
            status,
            retry_after: None,
            etag: None,
            media: Some("application/json".into()),
            body: body.into_bytes(),
        });
        Some(Reply { about, answer })
    }
}

pub(super) fn live() -> Harness<'static, App> {
    let mut h = harness();
    h.state_mut().set_site_link(Box::<Friendly>::default());
    h.state_mut().session.set_site_live(true);
    h.run_steps(5);
    h
}

pub(super) fn shown(h: &Harness<'static, App>, label: &str) -> bool {
    h.query_all_by_label_contains(label).next().is_some()
}

#[test]
fn without_the_site_nothing_of_it_shows() {
    let mut h = harness();
    h.state_mut().set_site_link(Box::<Friendly>::default());
    h.state_mut().session.set_site_live(false);
    h.state_mut().session.run("about");
    h.run_steps(5);
    assert!(!shown(&h, SUPPORT) && !shown(&h, "Notices") && !shown(&h, "Privacy"));
    h.state_mut().session.close_about();
    h.state_mut().session.run("close");
    h.run_steps(5);
    assert!(!shown(&h, SUPPORT));
    // A report begun by an agent shows, without a way to send it.
    h.state_mut().session.open_problem_report();
    h.run_steps(5);
    assert!(shown(&h, "Save as a File...") && !shown(&h, "It goes to"));
}

#[test]
fn a_report_is_written_sent_and_thanked_for() {
    let mut h = live();
    h.state_mut().session.run("report_problem");
    h.run_steps(5);
    assert!(shown(&h, "It goes to https://openkangal.com"));
    press(&mut h, "Send");
    assert!(shown(&h, "Write what happened first."));
    assert!(!shown(&h, SUPPORT), "not beside work or an error");
    let draft = h.state_mut().session.problem_report_mut();
    draft.expect("open").message = "The hole is gone.".into();
    h.run_steps(3);
    press(&mut h, "Send");
    h.run_steps(5);
    assert!(shown(&h, "The report has arrived."));
    assert!(shown(&h, PAGE) && shown(&h, SUPPORT));
    press(&mut h, "Close");
    assert!(h.state().session.problem_report().is_none());
}

#[test]
fn the_marks_of_the_site_show_and_can_be_hidden() {
    let mut h = live();
    h.state_mut().session.run("about");
    h.run_steps(5);
    assert!(shown(&h, SUPPORT) && shown(&h, "Privacy"));
    press(&mut h, "Hide");
    assert!(!shown(&h, SUPPORT));
}

#[test]
fn the_bell_leads_to_the_list_of_notices() {
    let mut h = live();
    h.state_mut().session.set_known_notices("{}");
    h.run_steps(3);
    assert!(shown(&h, "Once a day the program asks"));
    press(&mut h, "All Right");
    // Some runs of the tests have no clock, and then it does not ask by itself.
    h.state_mut().session.check_for_newer(1_802_217_600);
    h.run_steps(5);
    assert!(!shown(&h, "Once a day the program asks"));
    assert_eq!(h.state().session.unread_notices(), 2);
    press(&mut h, "Messages");
    assert!(shown(&h, "OpenKangal 900.1.0 is there") && shown(&h, "It is out"));
    assert_eq!(h.state().session.unread_notices(), 0);
    press(&mut h, "Skip This Version");
    press(&mut h, "Done");
    assert!(shown(&h, "There is nothing new."));
}

/// The question goes by itself and waits at the bell; at the next start it does not
/// come over the view again. Nothing is asked of the site before the answer.
#[test]
fn a_question_nobody_answers_waits_at_the_bell() {
    const WORD: &str = "Once a day the program asks";
    let mut h = live();
    h.state_mut().session.set_known_notices("{}");
    h.run_steps(3);
    assert!(shown(&h, WORD));
    h.state_mut().set_floats_left(0.01);
    h.run_steps(5);
    assert!(!shown(&h, WORD));
    assert_eq!(h.state().session.unread_notices(), 1);
    // What the preferences kept.
    let kept = r#"{"shown": true}"#;
    h.state_mut().session.set_known_notices(kept);
    h.run_steps(5);
    assert!(!shown(&h, WORD));
    h.state_mut().session.check_for_newer(1_802_217_600);
    h.run_steps(5);
    assert!(h.state().session.newer_version().is_none());
    press(&mut h, "Messages");
    assert!(shown(&h, WORD) && !shown(&h, "There is nothing new."));
    assert_eq!(
        h.state().session.unread_notices(),
        1,
        "read is not answered"
    );
    press(&mut h, "Do Not Ask");
    assert!(!shown(&h, WORD));
    assert_eq!(h.state().session.unread_notices(), 0);
}

#[test]
fn an_answer_to_a_report_stands_in_the_panel() {
    let mut h = with_accounts(true);
    h.state_mut().session.ask_my_reports(1);
    h.run_steps(5);
    assert_eq!(h.state().session.unread_answers(), 1);
    press(&mut h, "Messages");
    press(&mut h, "The hole is gone");
    h.run_steps(5);
    assert!(shown(&h, "Mended <b>now</b>"));
}

#[test]
fn the_code_stands_there_with_the_address_to_type() {
    let mut h = with_accounts(false);
    h.state_mut().session.open_account();
    h.run_steps(3);
    assert!(shown(&h, "Nothing in the program needs one."));
    assert!(shown(&h, "never sees it") && shown(&h, "Nothing about your files"));
    press(&mut h, "Sign In");
    h.run_steps(5);
    assert!(shown(&h, "KMTR-4827") && shown(&h, "https://openkangal.com/device"));
    assert!(shown(&h, "Privacy") && shown(&h, "Copy the Code"));
    assert!(shown(&h, "The code is valid for 10:00 more."));
    press(&mut h, "Cancel");
    assert!(!shown(&h, "KMTR-4827") && shown(&h, "Sign In"));
}

#[test]
fn a_person_who_is_signed_in_reads_the_answers() {
    let mut h = with_accounts(true);
    h.state_mut().session.run("report_problem");
    h.run_steps(5);
    assert!(shown(&h, "Send it as Ada L."));
    press(&mut h, "Close");
    h.state_mut().session.open_my_reports();
    h.run_steps(5);
    assert!(shown(&h, "New answer"));
    press(&mut h, "The hole is gone");
    h.run_steps(5);
    assert!(shown(&h, "Mended <b>now</b>") && shown(&h, "Solved"));
    press(&mut h, "Back to the List");
    h.state_mut().session.close_my_reports();
    h.state_mut().session.open_account();
    h.run_steps(3);
    press(&mut h, "Sign Out");
    h.run_steps(3);
    assert!(!h.state().session.signed_in() && shown(&h, "Sign In"));
}
