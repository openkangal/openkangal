// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program with a real site, by hand (docs/design/site.md, "Trial"):
//! `cargo test -p kangal-app site_trial -- --ignored --nocapture`.
//!
//! Nothing of a trial stands here: another address and the way to agree to a code
//! come from the environment ([`SITE`], [`AGREE`]).

use kangal_core::site::{AccountState, Check, Kept, Order, Outcome, SignIn, State, Store};
use kangal_core::workspace::Workspace;
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

const LOCAL: &str = "http://127.0.0.1:8000";
/// The address of the site, else [`LOCAL`]. `http` on this computer only.
const SITE: &str = kangal_core::name::variable!("TRIAL_SITE");
/// A program that agrees to a code in the place of the person; it is given the
/// address of the page and the code. Without one the person does it in the browser.
const AGREE: &str = kangal_core::name::variable!("TRIAL_AGREE");

/// A store of its own, so that the trial leaves nothing in that of the system.
#[derive(Clone, Default)]
struct Drawer {
    held: BTreeMap<String, SignIn>,
    told: VecDeque<Kept>,
}

impl Store for Drawer {
    fn start(&mut self, order: Order) {
        let (base, outcome) = match order {
            Order::Look { base } => {
                let held = self.held.get(&base).cloned();
                (base, held.map_or(Outcome::NotFound, Outcome::Found))
            }
            Order::Keep { base, sign_in } => {
                self.held.insert(base.clone(), sign_in);
                (base, Outcome::Stored)
            }
            Order::Forget { base } => {
                self.held.remove(&base);
                (base, Outcome::Forgotten)
            }
        };
        self.told.push_back(Kept { base, outcome });
    }

    fn poll(&mut self) -> Option<Kept> {
        self.told.pop_front()
    }
}

/// Serves the site until `done`, half a minute at most.
fn served(ws: &mut Workspace, done: impl Fn(&Workspace) -> bool) {
    served_with(ws, &mut Drawer::default(), 30, done);
}

fn served_with(
    ws: &mut Workspace,
    store: &mut Drawer,
    seconds: u64,
    done: impl Fn(&Workspace) -> bool,
) {
    let mut link = kangal_net::link();
    let begun = Instant::now();
    loop {
        let now = kangal_core::platform::now_secs().expect("a clock");
        ws.serve_site(&mut *link, now);
        ws.serve_store(store);
        if done(ws) {
            return;
        }
        assert!(begun.elapsed() < Duration::from_secs(seconds), "no answer");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn program() -> Workspace {
    kangal_core::platform::use_system_clock();
    let mut ws = Workspace::new();
    ws.set_site_live(true);
    ws.told_of_notices();
    ws
}

/// The program with the site of the trial.
fn on_trial() -> Workspace {
    let mut ws = program();
    let row = &kangal_core::site::ADDRESS;
    let site = std::env::var(SITE).unwrap_or_else(|_| LOCAL.into());
    let address = kangal_core::options::RowValue::Text(site.clone());
    ws.cx.options.set(row, &address).expect("an address");
    let taken = kangal_core::site::base(&ws.cx.options);
    assert_eq!(taken, site.trim_end_matches('/'), "no address for a trial");
    ws
}

#[test]
#[ignore = "asks the site of the project"]
fn the_open_site_answers_about_notices() {
    let mut ws = program();
    ws.check_for_newer(kangal_core::platform::now_secs().unwrap());
    served(&mut ws, |ws| {
        !matches!(ws.notices_check(), Check::None | Check::Asking)
    });
    println!("{:?}, newer {:?}", ws.notices_check(), ws.newer_version());
    assert_eq!(ws.notices_check(), Check::Answered);
}

#[test]
#[ignore = "needs the site running on this computer"]
fn a_report_reaches_the_site_on_this_computer() {
    let mut ws = on_trial();
    ws.open_problem_report();
    ws.problem_report_mut().unwrap().message = "Trial of the program with the site.".into();
    ws.send_problem_report().expect("it is on its way");
    let state = |ws: &Workspace| ws.problem_report().unwrap().state().clone();
    served(&mut ws, |ws| !matches!(state(ws), State::Sending));
    println!("{:?}", state(&ws));
    assert!(matches!(state(&ws), State::Sent(_)));
}

/// The whole way of a person: Sign In, the code, a report in their name, the next
/// start, Sign Out, and a sign-in that is dead after that.
#[test]
#[ignore = "needs the site running on this computer, and a person or a program that agrees"]
fn a_person_signs_in_and_out_at_the_site_of_the_trial() {
    let mut store = Drawer::default();
    let mut ws = on_trial();
    ws.sign_in();
    served_with(&mut ws, &mut store, 30, |ws| {
        !matches!(ws.account_state(), AccountState::Asking)
    });
    let AccountState::Waiting {
        code,
        address,
        left,
    } = ws.account_state()
    else {
        panic!("no code: {:?}", ws.account_note());
    };
    println!("Agree at {address} to the code {code}, within {left} s.");
    if let Ok(program) = std::env::var(AGREE) {
        let run = std::process::Command::new(program)
            .args([address.as_str(), code])
            .status();
        assert!(run.expect("the program that agrees").success());
    }
    served_with(&mut ws, &mut store, left + 30, |ws| {
        !matches!(ws.account_state(), AccountState::Waiting { .. })
    });
    assert!(ws.signed_in(), "{:?}", ws.account_note());
    let is_in = |ws: &Workspace| ws.signed_in();
    let is_known =
        |ws: &Workspace| matches!(ws.account_state(), AccountState::In { who: Some(_), .. });
    served_with(&mut ws, &mut store, 30, is_known);

    let message = "Trial of the program with an account.";
    ws.open_problem_report();
    let draft = ws.problem_report_mut().unwrap();
    assert!(draft.with_account, "it goes in the person's name");
    draft.message = message.into();
    ws.send_problem_report().expect("it is on its way");
    served_with(&mut ws, &mut store, 30, |ws| {
        let state = ws.problem_report().unwrap().state();
        assert!(!matches!(state, State::Failed(_)), "{state:?}");
        matches!(state, State::Sent(_))
    });
    ws.open_my_reports();
    served_with(&mut ws, &mut store, 30, |ws| {
        let failure = ws.my_reports().failure();
        assert!(failure.is_none(), "{:?}", failure.map(|f| f.why));
        ws.my_reports().list().iter().any(|r| r.message == message)
    });

    // The next start finds the sign-in, and asks who it is once a window shows it.
    let mut next = on_trial();
    served_with(&mut next, &mut store, 30, is_in);
    next.open_account();
    served_with(&mut next, &mut store, 30, is_known);
    let mut dead = store.clone();
    next.sign_out();
    assert!(!next.signed_in());
    let begun = Instant::now();
    served_with(&mut next, &mut store, 30, |_| {
        begun.elapsed() > Duration::from_secs(5)
    });
    assert_eq!(next.account_note(), None, "the site was told");
    assert!(store.held.is_empty());

    let mut late = on_trial();
    served_with(&mut late, &mut dead, 30, is_in);
    late.open_account();
    served_with(&mut late, &mut dead, 30, |ws| !ws.signed_in());
    assert_eq!(late.account_note(), Some("acct_signed_out"));
    println!("Signed in, reported, signed out, and the old sign-in is dead.");
}
