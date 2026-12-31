// SPDX-License-Identifier: AGPL-3.0-or-later
//! The project's site (docs/design/site.md): its address and pages, the
//! switch that says whether it is there, what it tells everybody, a
//! problem report the person sends to it, and the account of a person who
//! wants one.
//!
//! While the switch is off the program is as it was before there was a site:
//! nothing here is shown and nothing is asked of the network. The session
//! never reaches the network itself: it hands a [`Request`] to the [`Link`]
//! of the window and takes the [`Reply`]; a sign-in is kept by its [`Store`].

mod account;
mod address;
mod genuine;
mod home;
mod keep;
mod link;
mod my_reports;
mod news;
mod notices;
pub mod pages;
mod plain;
mod report;
mod session;
mod session_account;
mod session_my_reports;
mod session_notices;
mod session_report;

pub use account::{AccountState, Stays, Step, Who};
use address::on_trial;
pub use address::{base, may_ask, ADDRESS, EVENTS, NEWER, NEWS, RELEASES, ROWS, SUPPORT};
pub use keep::{Kept, Order, Outcome, Store};
pub use link::{About, Answer, Body, Link, Method, Reply, Request, SignIn};
pub use my_reports::{MyReport, MyReports, Said, WholeReport};
pub use news::Check;
pub use notices::{Kind, Newer, Notice};
pub use pages::{Page, Place};
pub use report::{Draft, Failure, Part, State, MOST_BYTES};

/// Is the site there? The one place to turn it on or off for everybody.
pub const LIVE: bool = true;

/// Can a person sign in to an account of the site? Nothing in the program ever needs
/// one: it is for the answers to one's own reports.
pub const ACCOUNTS: bool = true;

/// What a session keeps of the site.
#[derive(Debug)]
pub(crate) struct Site {
    live: bool,
    accounts: bool,
    /// Seconds since 1970, as the window said last.
    now: u64,
    news: news::News,
    report: Option<Draft>,
    account: account::Account,
    /// Asked for, and not handed to the link yet.
    to_send: Vec<Request>,
    /// Handed over and not answered yet.
    open: usize,
}

impl Default for Site {
    fn default() -> Site {
        Site {
            live: LIVE,
            accounts: ACCOUNTS,
            now: 0,
            news: Default::default(),
            report: None,
            account: Default::default(),
            to_send: Vec::new(),
            open: 0,
        }
    }
}
