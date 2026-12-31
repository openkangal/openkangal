// SPDX-License-Identifier: AGPL-3.0-or-later
//! The account of the project's site (docs/design/site.md, "The account" and
//! "My reports"), with stand-ins for the network and the system's store.

use super::site_tests::{choose, live, StandIn, IMPOSTORS, NOW};
use crate::options::RowValue;
use crate::site::{
    About, AccountState, Kept, Method, Order, Outcome, Page, SignIn, State, Stays, Step, Store,
    ADDRESS,
};
use crate::workspace::Workspace;
use std::collections::VecDeque;

const HOME: &str = "https://openkangal.com";
const TOKEN: &str = "okp_0123456789abcdef";
const CODE: &str = r#"{"device_code": "dev-secret", "user_code": "KMTR-4827",
    "verification_url": "https://example.org/elsewhere", "expires_in": 600, "interval": 5}"#;
const YES: &str = r#"{"token": "okp_0123456789abcdef",
    "account": {"name": "Ada L.", "email": "ada@example.org", "language": "en"}}"#;
const PENDING: &str = r#"{"error": "pending"}"#;

/// A store that keeps, or one that is not there.
#[derive(Default)]
struct Drawer {
    /// The address and the sign-in.
    held: Vec<(String, SignIn)>,
    missing: bool,
    kept: VecDeque<Kept>,
}

impl Store for Drawer {
    fn start(&mut self, order: Order) {
        let (base, outcome) = match order {
            Order::Look { base } => {
                let own = self.held.iter().find(|(b, _)| *b == base);
                let found = own.map(|(_, s)| Outcome::Found(s.clone()));
                (base, found.unwrap_or(Outcome::NotFound))
            }
            Order::Keep { base, .. } if self.missing => (base, Outcome::NotStored),
            Order::Keep { base, sign_in } => {
                self.held.push((base.clone(), sign_in));
                (base, Outcome::Stored)
            }
            Order::Forget { base } => {
                self.held.retain(|(b, _)| *b != base);
                (base, Outcome::Forgotten)
            }
        };
        self.kept.push_back(Kept { base, outcome });
    }

    fn poll(&mut self) -> Option<Kept> {
        self.kept.pop_front()
    }
}

/// A session with its site and its store.
struct Desk {
    ws: Workspace,
    link: StandIn,
    drawer: Drawer,
    now: u64,
}

impl Desk {
    fn new(drawer: Drawer) -> Desk {
        let mut ws = live();
        ws.set_accounts_live(true);
        let mut desk = Desk {
            ws,
            link: StandIn::default(),
            drawer,
            now: NOW,
        };
        desk.serve();
        desk
    }

    fn serve(&mut self) {
        // What the store finds may lead to a question to the site.
        for _ in 0..3 {
            self.ws.serve_site(&mut self.link, self.now);
            self.ws.serve_store(&mut self.drawer);
        }
    }

    fn later(&mut self, seconds: u64) {
        self.now += seconds;
        self.serve();
    }

    /// What the site was asked last, if it was about the account.
    fn step(&self) -> Option<Step> {
        match self.link.asked.last()?.about {
            About::Account(step, _) => Some(step),
            _ => None,
        }
    }

    /// The site answers the last thing it was asked.
    fn answer(&mut self, status: u16, body: &str) {
        let about = self.link.asked.last().expect("nothing was asked").about;
        self.link.answer(about, status, body);
        self.serve();
    }

    /// Somebody in front of the site answers the last thing.
    fn impostor(&mut self, says: (u16, &str, &str)) {
        let about = self.link.asked.last().expect("nothing was asked").about;
        self.link.impostor(about, says);
        self.serve();
    }

    /// Asks for a code; the person sees it.
    fn sees_code(&mut self) {
        self.ws.sign_in();
        self.serve();
        self.answer(200, CODE);
    }

    fn signed_in() -> Desk {
        let mut desk = Desk::new(Drawer::default());
        desk.sees_code();
        desk.later(5);
        desk.answer(200, YES);
        assert!(desk.ws.signed_in());
        desk
    }

    fn body(&self) -> String {
        let body = self.link.asked.last().and_then(|r| r.body.as_ref());
        String::from_utf8(body.expect("a body").bytes.clone()).unwrap()
    }
}

#[test]
fn without_the_switch_there_is_no_account() {
    let mut ws = live();
    ws.set_accounts_live(false);
    let (mut link, mut drawer) = (StandIn::default(), Drawer::default());
    drawer.held.push((HOME.into(), SignIn(TOKEN.into())));
    ws.sign_in();
    ws.open_account();
    ws.open_my_reports();
    assert!(!ws.serve_site(&mut link, NOW) && !ws.serve_store(&mut drawer));
    assert!(link.asked.is_empty());
    assert!(!ws.signed_in() && !ws.account_open() && !ws.my_reports_open());
    assert_eq!(ws.account_state(), AccountState::Out);
}

#[test]
fn a_person_signs_in_by_comparing_a_code() {
    let mut d = Desk::new(Drawer::default());
    assert!(d.link.asked.is_empty(), "nothing is asked before");
    d.ws.sign_in();
    d.serve();
    assert_eq!(d.ws.account_state(), AccountState::Asking);
    let asked = d.link.asked.last().unwrap();
    assert_eq!(asked.url, format!("{HOME}/api/v1/device"));
    assert!(d.body().contains("\"name\":\"OpenKangal on "));
    d.answer(200, CODE);
    let AccountState::Waiting {
        code,
        address,
        left,
    } = d.ws.account_state()
    else {
        panic!("{:?}", d.ws.account_state());
    };
    assert_eq!((code, address), ("KMTR-4827", format!("{HOME}/device")));
    assert_eq!(left, 600);
    // The page is of the site itself, whatever the answer names.
    let page = d.ws.take_open_url().unwrap();
    let wanted = format!("{HOME}/device?code=KMTR-4827&lang=en&v=");
    assert!(page.starts_with(&wanted), "{page}");

    d.later(4);
    assert_eq!(d.link.asked.len(), 1, "not before the interval");
    d.later(1);
    assert_eq!(d.step(), Some(Step::Token));
    assert_eq!(d.body(), "{\"device_code\":\"dev-secret\"}");
    d.answer(400, PENDING);
    d.later(4);
    assert_eq!(d.link.asked.len(), 2);
    d.later(1);
    d.answer(400, "{\"error\": \"slow_down\"}");
    d.later(9);
    assert_eq!(d.link.asked.len(), 3, "five seconds more from now on");
    d.later(1);
    d.answer(200, YES);
    let AccountState::In { who, stays } = d.ws.account_state() else {
        panic!("{:?}", d.ws.account_state());
    };
    assert_eq!((who.unwrap().shown(), stays), ("Ada L.", Stays::Stored));
    assert_eq!(d.drawer.held, [(HOME.to_owned(), SignIn(TOKEN.into()))]);
}

/// A site told to be asked again never, or ever more slowly, is still asked in
/// time, and never at once.
#[test]
fn a_time_to_wait_has_an_end() {
    let mut d = Desk::new(Drawer::default());
    d.sees_code();
    d.later(5);
    let asked = d.link.asked.len();
    d.link.answer(
        About::Account(Step::Token, 1),
        503,
        "{\"error\": \"closed\"}",
    );
    let answer = d.link.replies.back_mut().and_then(|r| r.answer.as_mut());
    answer.unwrap().retry_after = Some(u64::MAX);
    d.serve();
    d.later(60);
    assert_eq!(d.link.asked.len(), asked, "a day at most, but not at once");
}

#[test]
fn a_sign_in_that_does_not_come_says_why() {
    for (status, body, note) in [
        (400, "{\"error\": \"denied\"}", "acct_denied"),
        (400, "{\"error\": \"expired\"}", "acct_expired"),
        (404, "", "acct_failed"),
        (503, "{\"error\": \"closed\"}", "acct_closed"),
    ] {
        let mut d = Desk::new(Drawer::default());
        d.sees_code();
        d.later(5);
        d.answer(status, body);
        assert_eq!(d.ws.account_state(), AccountState::Out);
        assert_eq!(d.ws.account_note(), Some(note));
        assert!(!crate::i18n::tr(d.ws.lang, note).starts_with("acct_"));
    }
    // The code runs out while nobody answers.
    let mut d = Desk::new(Drawer::default());
    d.sees_code();
    d.later(600);
    assert_eq!(d.ws.account_note(), Some("acct_expired"));
    let mut d = Desk::new(Drawer::default());
    d.ws.sign_in();
    d.serve();
    d.answer(503, "{\"error\": \"closed\"}");
    assert_eq!(d.ws.account_note(), Some("acct_closed"));
    // The site gives no code.
    let mut d = Desk::new(Drawer::default());
    d.ws.sign_in();
    d.serve();
    d.answer(429, "");
    assert_eq!(d.ws.account_note(), Some("acct_often"));
}

#[test]
fn a_sign_in_that_comes_after_cancel_is_withdrawn() {
    let mut d = Desk::new(Drawer::default());
    d.sees_code();
    d.later(5);
    let late = d.link.asked.last().unwrap().about;
    d.ws.cancel_sign_in();
    d.ws.sign_in();
    d.serve();
    d.link.answer(late, 200, YES);
    d.serve();
    assert!(!d.ws.signed_in() && d.drawer.held.is_empty());
    let asked = d.link.asked.last().unwrap();
    assert_eq!(asked.method, Method::Delete);
    assert_eq!(asked.url, format!("{HOME}/api/v1/me/token"));
    assert_eq!(asked.sign_in, Some(SignIn(TOKEN.into())));
    // The new one goes on.
    assert_eq!(d.ws.account_state(), AccountState::Asking);
}

#[test]
fn a_kept_sign_in_is_there_at_the_next_start_without_a_question() {
    let held = vec![(HOME.to_owned(), SignIn(TOKEN.into()))];
    let mut d = Desk::new(Drawer {
        held,
        ..Drawer::default()
    });
    assert!(d.ws.signed_in());
    assert!(d.link.asked.is_empty());
    // A window that shows who it is asks.
    d.ws.open_account();
    d.serve();
    assert_eq!(d.step(), Some(Step::Me));
    d.answer(200, "{\"name\": \"\", \"email\": \"ada@example.org\"}");
    let AccountState::In { who, .. } = d.ws.account_state() else {
        panic!("{:?}", d.ws.account_state());
    };
    assert_eq!(who.unwrap().shown(), "ada@example.org");
}

#[test]
fn without_a_store_it_lasts_until_the_program_ends() {
    let mut d = Desk::new(Drawer {
        missing: true,
        ..Drawer::default()
    });
    d.sees_code();
    d.later(5);
    d.answer(200, YES);
    let AccountState::In { stays, .. } = d.ws.account_state() else {
        panic!("{:?}", d.ws.account_state());
    };
    assert_eq!(stays, Stays::ThisRun);
}

#[test]
fn signing_out_forgets_here_and_on_the_site() {
    let mut d = Desk::signed_in();
    d.ws.sign_out();
    d.serve();
    assert!(!d.ws.signed_in() && d.drawer.held.is_empty());
    let asked = d.link.asked.last().unwrap();
    assert_eq!(asked.method, Method::Delete);
    assert_eq!(asked.sign_in, Some(SignIn(TOKEN.into())));
    d.answer(204, "");
    assert_eq!(d.ws.account_note(), None);
    let mut d = Desk::signed_in();
    d.ws.close_account();
    d.ws.sign_out();
    d.serve();
    d.answer(503, "");
    assert_eq!(d.ws.account_note(), Some("acct_not_withdrawn"));
    // The window is closed: it stands among the messages.
    d.ws.follow_messages();
    let told = d.ws.messages().iter().next().unwrap();
    assert!(told.text.contains("the site was not reached"), "{told:?}");
}

#[test]
fn a_sign_in_goes_to_the_site_that_gave_it_and_to_no_other() {
    let mut d = Desk::signed_in();
    let other = "http://localhost:8000";
    choose(&mut d.ws, &ADDRESS, RowValue::Text(other.into()));
    assert!(!d.ws.signed_in(), "at once, before the next frame");
    let before = d.link.asked.len();
    d.ws.open_my_reports();
    d.ws.open_account();
    d.serve();
    assert!(!d.ws.signed_in());
    assert_eq!(d.link.asked.len(), before);
    d.ws.close_my_reports();
    d.ws.close_account();
    // Back at its own site it is taken from the store again.
    choose(&mut d.ws, &ADDRESS, RowValue::Text(String::new()));
    d.serve();
    assert!(d.ws.signed_in());
}

/// A report with a message.
fn written(d: &mut Desk) {
    assert!(d.ws.run("report_problem"));
    d.ws.problem_report_mut().unwrap().message = "The hole is gone.".into();
    d.serve();
}

#[test]
fn a_report_goes_with_the_account_or_without_as_the_person_says() {
    let mut d = Desk::signed_in();
    written(&mut d);
    assert!(d.ws.problem_report().unwrap().with_account);
    assert_eq!(d.ws.send_problem_report(), Ok(()));
    d.serve();
    let asked = d.link.asked.last().unwrap();
    assert_eq!(asked.sign_in, Some(SignIn(TOKEN.into())));
    assert!(!d.body().contains("okp_"), "it is in the head only");
    d.answer(
        201,
        "{\"id\": \"1\", \"url\": \"https://openkangal.com/r/a\"}",
    );
    d.ws.close_problem_report();

    written(&mut d);
    d.ws.problem_report_mut().unwrap().with_account = false;
    assert_eq!(d.ws.send_problem_report(), Ok(()));
    d.serve();
    assert_eq!(d.link.asked.last().unwrap().sign_in, None);
}

#[test]
fn a_dead_sign_in_is_forgotten_and_the_report_can_still_go() {
    let mut d = Desk::signed_in();
    written(&mut d);
    assert_eq!(d.ws.send_problem_report(), Ok(()));
    d.serve();
    d.answer(401, "{\"error\": \"signed_out\"}");
    assert!(!d.ws.signed_in() && d.drawer.held.is_empty());
    assert_eq!(d.ws.account_note(), Some("acct_signed_out"));
    let draft = d.ws.problem_report().unwrap();
    assert!(!draft.with_account);
    let State::Failed(failure) = draft.state() else {
        panic!("{:?}", draft.state());
    };
    assert_eq!(failure.why, "site_failed_signed_out");
    assert_eq!(d.ws.send_problem_report(), Ok(()));
    d.serve();
    assert_eq!(d.link.asked.last().unwrap().sign_in, None);
}

#[test]
fn a_report_does_not_lose_its_account_unseen() {
    let mut d = Desk::signed_in();
    written(&mut d);
    let other = "http://localhost:8000";
    choose(&mut d.ws, &ADDRESS, RowValue::Text(other.into()));
    assert_eq!(d.ws.send_problem_report(), Err("err_site_signed_out"));
    assert_eq!(d.ws.send_problem_report(), Ok(()));
}

const LIST: &str = r#"{"page": 1, "pages": 2, "reports": [
    {"id": "7", "message": "The hole is gone.", "state": "seen", "unread": true},
    {"id": "6", "message": "Slow.", "state": "closed", "unread": false}]}"#;

#[test]
fn my_reports_are_read_answered_and_taken_in() {
    let mut d = Desk::signed_in();
    // Unanswered, the first question would count at the bell too.
    d.ws.told_of_notices();
    d.ws.open_my_reports();
    d.serve();
    let asked = d.link.asked.last().unwrap();
    assert_eq!(asked.url, format!("{HOME}/api/v1/reports?page=1"));
    assert!(asked.sign_in.is_some());
    d.answer(200, LIST);
    assert_eq!(d.ws.my_reports().list().len(), 2);
    assert_eq!((d.ws.unread_answers(), d.ws.unread_notices()), (1, 1));

    let before = d.link.asked.len();
    d.ws.read_my_report("8");
    d.serve();
    assert_eq!(d.link.asked.len(), before, "it is not in the list");
    d.ws.read_my_report("7");
    d.serve();
    let one = r#"{"id": "7", "message": "The hole is gone.", "state": "seen",
        "answers": [{"from": "project", "text": "Which hole?"}]}"#;
    d.answer(200, one);
    assert_eq!(d.ws.my_reports().one().unwrap().answers.len(), 1);
    assert_eq!(d.ws.unread_answers(), 0);

    d.ws.answer_my_report();
    let why = |d: &Desk| d.ws.my_reports().failure().map(|f| f.why);
    assert_eq!(why(&d), Some("err_site_no_message"));
    d.ws.my_reports_mut().answer = " The left \"one\". ".into();
    d.ws.answer_my_report();
    d.serve();
    let asked = d.link.asked.last().unwrap();
    assert_eq!(asked.url, format!("{HOME}/api/v1/reports/7/answers"));
    assert_eq!(d.body(), r#"{"text":"The left \"one\"."}"#);
    d.answer(503, "");
    assert_eq!(why(&d), Some("site_failed_closed"));
    assert!(!d.ws.my_reports().answer.is_empty(), "the text stays");
    for (status, note) in [(409, "mr_closed"), (404, "mr_gone")] {
        d.ws.answer_my_report();
        d.serve();
        d.answer(status, "");
        assert_eq!(why(&d), Some(note));
        assert_ne!(crate::i18n::tr(d.ws.lang, note), note);
    }
    d.ws.answer_my_report();
    d.serve();
    d.answer(201, "{\"from\": \"person\", \"text\": \"The left one.\"}");
    assert!(d.ws.my_reports().answer.is_empty());
    assert_eq!(d.step(), Some(Step::One), "it is read again");
    d.answer(200, one);
    d.ws.leave_my_report();

    for bad in ["", "https://example.org/r/abc", "https://openkangal.com/r/"] {
        d.ws.my_reports_mut().claim = bad.into();
        d.ws.claim_report();
        assert_eq!(why(&d), Some("mr_claim_address"), "{bad}");
    }
    for (status, note) in [(409, "mr_claim_other"), (404, "mr_claim_address")] {
        d.ws.my_reports_mut().claim = format!("{HOME}/r/abc");
        d.ws.claim_report();
        d.serve();
        assert_eq!(d.body(), format!("{{\"url\":\"{HOME}/r/abc\"}}"));
        d.answer(status, "");
        assert_eq!(why(&d), Some(note));
    }
    d.ws.claim_report();
    d.serve();
    d.answer(200, "{\"id\": \"5\"}");
    assert_eq!(d.step(), Some(Step::List));
}

#[test]
fn an_answer_half_written_outlives_a_dead_sign_in() {
    let mut d = Desk::signed_in();
    d.ws.open_my_reports();
    d.serve();
    d.answer(200, LIST);
    d.ws.my_reports_mut().answer = "The left one.".into();
    d.ws.ask_my_reports(2);
    d.serve();
    d.answer(401, "");
    assert!(d.ws.my_reports().list().is_empty());
    assert_eq!(d.ws.my_reports().answer, "The left one.");
}

#[test]
fn answers_are_looked_for_with_the_notices() {
    let mut d = Desk::signed_in();
    d.ws.told_of_notices();
    let before = d.link.asked.len();
    d.ws.ask_for_notices(d.now);
    d.serve();
    let asked = &d.link.asked[before..];
    let [notices, reports] = asked else {
        panic!("{asked:?}");
    };
    assert_eq!(notices.about, About::Notices);
    assert_eq!(notices.sign_in, None, "it does not say who asks");
    assert!(matches!(reports.about, About::Account(Step::List, _)));
}

#[test]
fn the_sign_in_stands_nowhere_but_in_the_store() {
    let work = || {
        let mut d = Desk::signed_in();
        written(&mut d);
        d.ws.problem_report_mut().unwrap().with_log = true;
        assert_eq!(d.ws.send_problem_report(), Ok(()));
        d.serve();
        d.answer(503, "");
        d.ws.open_my_reports();
        d.serve();
        d.answer(200, LIST);
        d
    };
    let (mut d, logged) = crate::diag::logger::capture(work);
    let mut places: Vec<(String, String)> = Vec::new();
    let mut put = |name: &str, text: String| places.push((name.to_owned(), text));
    put("settings", d.ws.cx.options.to_whole_json());
    put("own settings", d.ws.cx.options.to_json());
    put("journal", d.ws.journal().text());
    put("notices", d.ws.take_notices_change().unwrap_or_default());
    let lines = logged
        .iter()
        .map(|l| format!("{} {:?}", l.message, l.fields));
    put("log", lines.collect::<Vec<_>>().join("\n"));
    put("asked", format!("{:?}", d.link.asked));
    put("held", format!("{:?}", d.drawer.held));
    put("state", format!("{:?}", d.ws.account_state()));
    put("reports", format!("{:?}", d.ws.my_reports()));
    for part in d.ws.problem_report().unwrap().parts() {
        put(part.name, String::from_utf8_lossy(part.bytes).into_owned());
    }
    for (name, bytes) in d.ws.bug_report_files() {
        put(&name, String::from_utf8_lossy(&bytes).into_owned());
    }
    assert!(places.len() > 12);
    for (name, text) in &places {
        for secret in ["okp_", "dev-secret", "ada@example.org", "Ada L."] {
            assert!(!text.contains(secret), "{name} holds {secret}");
        }
    }
    assert!(Page::named("device").is_none(), "agents are not told of it");
}

#[test]
fn what_stands_in_front_of_the_site_signs_nobody_in() {
    for says in IMPOSTORS {
        let mut d = Desk::new(Drawer::default());
        d.ws.sign_in();
        d.serve();
        d.impostor(says);
        assert_eq!(d.ws.account_state(), AccountState::Out, "{says:?}");
        assert_eq!(d.ws.account_note(), Some("acct_unreached"), "{says:?}");

        // While it waits it asks a few times, more and more slowly.
        d.sees_code();
        let before = d.link.asked.len();
        d.later(5);
        for (nth, pause) in [10, 20, 40].into_iter().enumerate() {
            d.impostor(says);
            d.later(pause - 1);
            assert_eq!(d.link.asked.len(), before + 1 + nth, "{says:?}");
            d.later(1);
            assert_eq!(d.link.asked.len(), before + 2 + nth, "{says:?}");
        }
        d.impostor(says);
        assert_eq!(d.ws.account_state(), AccountState::Out);
        assert_eq!(d.ws.account_note(), Some("acct_unreached"));
        d.later(300);
        assert_eq!(d.link.asked.len(), before + 4, "it has stopped");
    }
    // One answer of the site and it counts anew.
    let mut d = Desk::new(Drawer::default());
    d.sees_code();
    for _ in 0..3 {
        d.later(5);
        d.impostor(IMPOSTORS[0]);
        d.later(10);
        d.answer(400, PENDING);
    }
    d.later(5);
    d.answer(200, YES);
    assert!(d.ws.signed_in());
}

#[test]
fn what_stands_in_front_of_the_site_signs_nobody_out() {
    for says in IMPOSTORS {
        let mut d = Desk::signed_in();
        let held = d.drawer.held.clone();
        let why = |d: &Desk| d.ws.my_reports().failure().map(|f| f.why);
        let unreached = Some("site_failed_unreached");
        d.ws.open_my_reports();
        d.serve();
        d.impostor(says);
        assert_eq!(why(&d), unreached, "{says:?}");
        d.ws.ask_my_reports(1);
        d.serve();
        d.answer(200, LIST);
        d.ws.read_my_report("7");
        d.serve();
        d.impostor(says);
        assert_eq!(why(&d), unreached, "{says:?}");
        assert!(d.ws.my_reports().one().is_none());
        d.ws.read_my_report("7");
        d.serve();
        d.answer(200, r#"{"id": "7", "message": "m", "answers": []}"#);
        d.ws.my_reports_mut().answer = "The left one.".into();
        d.ws.answer_my_report();
        d.serve();
        d.impostor(says);
        assert_eq!(why(&d), unreached, "{says:?}");
        d.ws.my_reports_mut().claim = format!("{HOME}/r/abc");
        d.ws.claim_report();
        d.serve();
        d.impostor(says);
        assert_eq!(why(&d), unreached, "{says:?}");
        let texts = d.ws.my_reports();
        assert!(!texts.answer.is_empty() && !texts.claim.is_empty());

        written(&mut d);
        assert_eq!(d.ws.send_problem_report(), Ok(()));
        d.serve();
        d.impostor(says);
        let draft = d.ws.problem_report().unwrap();
        assert!(matches!(draft.state(), State::Failed(f) if Some(f.why) == unreached));
        assert!(draft.with_account);
        assert!(d.ws.signed_in(), "{says:?}");
        assert_eq!(d.drawer.held, held, "{says:?}");

        // Signing out is the person's wish: it holds here, and the person
        // hears that the site does not know.
        d.ws.sign_out();
        d.serve();
        d.impostor(says);
        assert!(!d.ws.signed_in() && d.drawer.held.is_empty());
        assert_eq!(d.ws.account_note(), Some("acct_not_withdrawn"));
    }
}

#[test]
fn who_is_signed_in_is_asked_again_after_a_wrong_answer() {
    for says in IMPOSTORS {
        let mut d = Desk::new(Drawer {
            held: vec![(HOME.to_owned(), SignIn(TOKEN.into()))],
            ..Drawer::default()
        });
        for _ in 0..2 {
            d.ws.open_account();
            d.serve();
            assert_eq!(d.step(), Some(Step::Me));
            d.impostor(says);
            assert!(d.ws.signed_in(), "{says:?}");
        }
        assert_eq!(d.link.asked.len(), 2);
    }
}
