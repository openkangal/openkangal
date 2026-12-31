// SPDX-License-Identifier: AGPL-3.0-or-later
//! The account of a person who wants one (docs/design/site.md, "The
//! account"). Signing in is by a short code the person agrees to on the site
//! (after RFC 8628): the program never sees a password.

use super::keep::Order;
use super::link::Answer;
use super::my_reports::MyReports;
use super::{plain, SignIn};
use serde_json::Value;
use std::fmt;

/// Who is signed in. It is not printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Who {
    pub name: String,
    pub email: String,
}

impl fmt::Debug for Who {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Who(..)")
    }
}

impl Who {
    pub(super) fn read(v: &Value) -> Option<Who> {
        let text = |key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default();
        let who = Who {
            name: plain::line(text("name"), 100),
            email: plain::line(text("email"), 254),
        };
        (!who.name.is_empty() || !who.email.is_empty()).then_some(who)
    }

    /// The name to show.
    pub fn shown(&self) -> &str {
        match self.name.is_empty() {
            true => &self.email,
            false => &self.name,
        }
    }
}

/// How long a sign-in stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stays {
    /// The store has not answered yet.
    Unknown,
    Stored,
    /// There is no store: until the program ends.
    ThisRun,
}

/// How far a person is, for the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountState<'a> {
    Out,
    /// The site is asked for a code.
    Asking,
    /// The person compares the code on the page at `address` and agrees.
    Waiting {
        code: &'a str,
        address: String,
        /// Seconds until the code runs out.
        left: u64,
    },
    In {
        who: Option<&'a Who>,
        stays: Stays,
    },
}

/// What the site is asked for an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Code,
    Token,
    Me,
    SignOut,
    List,
    One,
    Answer,
    Claim,
}

/// A code the person has to agree to.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Waiting {
    pub user_code: String,
    /// What the program asks with whether the person agreed: a secret.
    pub device_code: SignIn,
    /// Seconds between two questions.
    pub interval: u64,
    pub next_at: u64,
    pub until: u64,
    /// A question is on its way.
    pub asking: bool,
    /// The last so many questions had no answer of the site.
    pub missed: u32,
}

impl Waiting {
    pub fn read(answer: &Answer, now: u64) -> Option<Waiting> {
        let v: Value = serde_json::from_slice(&answer.body).ok()?;
        let user_code = v.get("user_code")?.as_str()?;
        let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
        if user_code.is_empty() || user_code.len() > 16 || !user_code.bytes().all(plain) {
            return None;
        }
        let device_code = v.get("device_code")?.as_str().filter(|c| !c.is_empty())?;
        let seconds = |key: &str, otherwise: u64| {
            let given = v.get(key).and_then(Value::as_u64);
            given.unwrap_or(otherwise)
        };
        let interval = seconds("interval", 5).clamp(1, 60);
        Some(Waiting {
            user_code: user_code.to_owned(),
            device_code: SignIn(device_code.to_owned()),
            interval,
            next_at: now + interval,
            until: now + seconds("expires_in", 600).clamp(30, 3600),
            asking: false,
            missed: 0,
        })
    }
}

/// What the site says to whether the person agreed.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Agreed {
    Yes(SignIn, Option<Who>),
    /// Ask again after this many seconds more than usual.
    NotYet(u64),
    /// As before, and from now on more slowly.
    Slower,
    /// Why not (a text key).
    No(&'static str),
}

impl Agreed {
    pub fn read(answer: &Answer) -> Agreed {
        let v: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
        match (answer.status, v["error"].as_str()) {
            (200, _) => match v["token"].as_str().and_then(checked) {
                Some(sign_in) => Agreed::Yes(sign_in, Who::read(&v["account"])),
                None => Agreed::No("acct_failed"),
            },
            (_, Some("pending")) => Agreed::NotYet(0),
            (_, Some("slow_down")) => Agreed::Slower,
            (_, Some("expired")) => Agreed::No("acct_expired"),
            (_, Some("denied")) => Agreed::No("acct_denied"),
            // Without a time to come back it is no pause.
            (503, Some("closed")) if answer.retry_after.is_none() => Agreed::No("acct_closed"),
            (429 | 500..=599, _) => Agreed::NotYet(answer.retry_after.unwrap_or(0)),
            _ => Agreed::No("acct_failed"),
        }
    }
}

/// `text` as a sign-in of the site, if it looks like one: it goes into a head
/// of the request.
pub(super) fn checked(text: &str) -> Option<SignIn> {
    let plain = text.bytes().all(|b| b.is_ascii_graphic());
    let fits = text.starts_with("okp_") && text.len() > 4 && text.len() <= 512;
    (plain && fits).then(|| SignIn(text.to_owned()))
}

#[derive(Debug)]
pub(super) struct Member {
    pub sign_in: SignIn,
    pub who: Option<Who>,
    /// The site is being asked who it is.
    pub asked_who: bool,
    pub stays: Stays,
}

#[derive(Debug, Default)]
pub(super) enum Stage {
    #[default]
    Out,
    Asking,
    Waiting(Waiting),
    In(Member),
}

/// What a session keeps of the account.
#[derive(Debug, Default)]
pub(super) struct Account {
    /// The site all of this belongs to; `None`: the store was not asked yet.
    pub base: Option<String>,
    /// Counts the sign-ins, so that a late answer is known as one.
    pub turn: u32,
    pub stage: Stage,
    /// Codes given up while a question was on its way, with their site: a
    /// sign-in that comes yet is withdrawn.
    pub given_up: Vec<(u32, String)>,
    /// What the person has to know (a text key).
    pub note: Option<&'static str>,
    pub open: bool,
    pub orders: Vec<Order>,
    /// Orders handed to the store and not answered yet.
    pub orders_open: usize,
    pub reports: MyReports,
    /// The list is to be read for answers once somebody is signed in.
    pub looks_for_answers: bool,
}

impl Account {
    /// Ends what there is, without a word to the site or the store.
    pub fn leave(&mut self) {
        if let Stage::Waiting(Waiting { asking: true, .. }) = self.stage {
            let base = self.base.clone().unwrap_or_default();
            self.given_up.push((self.turn, base));
        }
        self.turn += 1;
        self.stage = Stage::Out;
        self.reports.forget();
    }

    pub fn member(&self) -> Option<&Member> {
        match &self.stage {
            Stage::In(member) => Some(member),
            _ => None,
        }
    }

    pub fn member_mut(&mut self) -> Option<&mut Member> {
        match &mut self.stage {
            Stage::In(member) => Some(member),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, body: &str) -> Answer {
        Answer {
            status,
            body: body.into(),
            ..Answer::default()
        }
    }

    #[test]
    fn a_code_is_read_with_its_times_in_bounds() {
        let read = |body: &str| Waiting::read(&answer(200, body), 1000);
        let w = read(
            r#"{"device_code": "s", "user_code": "KMTR-4827", "expires_in": 600, "interval": 5}"#,
        );
        let w = w.unwrap();
        assert_eq!((w.next_at, w.until, w.interval), (1005, 1600, 5));
        let hasty = r#"{"device_code": "s", "user_code": "A", "expires_in": 0, "interval": 0}"#;
        let w = read(hasty).unwrap();
        assert_eq!((w.next_at, w.until), (1001, 1030));
        for odd in [
            r#"{"device_code": "s", "user_code": "A B"}"#,
            r#"{"device_code": "s", "user_code": "A&x=1"}"#,
            r#"{"device_code": "", "user_code": "A"}"#,
            r#"{"user_code": "A"}"#,
            "",
        ] {
            assert_eq!(read(odd), None, "{odd}");
        }
    }

    #[test]
    fn only_a_clear_no_ends_the_waiting() {
        let read = |status, body| Agreed::read(&answer(status, body));
        assert_eq!(read(400, r#"{"error": "pending"}"#), Agreed::NotYet(0));
        assert_eq!(read(400, r#"{"error": "slow_down"}"#), Agreed::Slower);
        assert_eq!(read(503, ""), Agreed::NotYet(0));
        let closed = read(503, r#"{"error": "closed"}"#);
        assert_eq!(closed, Agreed::No("acct_closed"));
        let expired = read(400, r#"{"error": "expired"}"#);
        assert_eq!(expired, Agreed::No("acct_expired"));
        assert_eq!(
            read(400, r#"{"error": "denied"}"#),
            Agreed::No("acct_denied")
        );
        assert_eq!(read(404, ""), Agreed::No("acct_failed"));
        for odd in ["{}", r#"{"token": "x"}"#, r#"{"token": "okp_a\r\nb"}"#] {
            assert_eq!(read(200, odd), Agreed::No("acct_failed"), "{odd}");
        }
        let yes = read(200, r#"{"token": "okp_a", "account": {"name": "Ada"}}"#);
        let Agreed::Yes(SignIn(token), Some(who)) = yes else {
            panic!("{yes:?}");
        };
        assert_eq!((token.as_str(), who.shown()), ("okp_a", "Ada"));
    }
}
