// SPDX-License-Identifier: AGPL-3.0-or-later
//! The reports of the person who is signed in, with their answers
//! (docs/design/site.md, "My reports").

use super::account::Step;
use super::{plain, Failure};
use serde_json::Value;

/// The longest text of a report or an answer, in characters.
pub(super) const MOST_TEXT: usize = 10_000;

/// The most answers to one report that are read.
const MOST_ANSWERS: usize = 200;

/// A report in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyReport {
    pub id: String,
    /// Its beginning.
    pub message: String,
    /// How far the project is with it (a text key).
    pub state: &'static str,
    /// `2027-02-01`.
    pub sent: Option<String>,
    /// There is an answer the person has not read.
    pub unread: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// The project says it, not the person.
    pub by_project: bool,
    pub text: String,
    pub sent: Option<String>,
}

/// A report with all that was said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WholeReport {
    pub id: String,
    pub message: String,
    pub state: &'static str,
    pub sent: Option<String>,
    pub version: String,
    pub answers: Vec<Said>,
}

#[derive(Debug, Default)]
pub struct MyReports {
    /// The answer and the address of an earlier report, as they are written.
    pub answer: String,
    pub claim: String,
    pub(super) open: bool,
    pub(super) list: Vec<MyReport>,
    /// The page of the list, from 1; 0: nothing was read yet.
    pub(super) page: u64,
    pub(super) pages: u64,
    pub(super) one: Option<WholeReport>,
    /// What the site is asked now; one thing at a time.
    pub(super) busy: Option<Step>,
    pub(super) failure: Option<Failure>,
}

impl MyReports {
    pub fn list(&self) -> &[MyReport] {
        &self.list
    }

    /// The page of the list and how many there are.
    pub fn page(&self) -> (u64, u64) {
        (self.page, self.pages)
    }

    /// The report being read.
    pub fn one(&self) -> Option<&WholeReport> {
        self.one.as_ref()
    }

    pub fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    /// Why the last thing did not work.
    pub fn failure(&self) -> Option<Failure> {
        self.failure
    }

    /// Nothing of a person stays when the account is left; the window does.
    pub(super) fn forget(&mut self) {
        *self = MyReports {
            open: self.open,
            ..MyReports::default()
        };
    }

    pub(super) fn take_list(&mut self, body: &[u8]) -> Option<()> {
        let v: Value = serde_json::from_slice(body).ok()?;
        let reports = v.get("reports")?.as_array()?;
        self.list = reports.iter().take(100).filter_map(row).collect();
        let number = |key: &str| v.get(key).and_then(Value::as_u64).unwrap_or(1).max(1);
        self.page = number("page");
        self.pages = number("pages").max(self.page);
        Some(())
    }

    pub(super) fn take_one(&mut self, body: &[u8]) -> Option<()> {
        let v: Value = serde_json::from_slice(body).ok()?;
        let answers = v.get("answers").and_then(Value::as_array);
        let one = WholeReport {
            id: id(&v)?,
            message: plain::lines(v.get("message")?.as_str()?, MOST_TEXT),
            state: state(&v),
            sent: plain::day(&v["sent"]),
            version: plain::line(v["version"].as_str().unwrap_or_default(), 40),
            answers: (answers.into_iter().flatten())
                .take(MOST_ANSWERS)
                .filter_map(said)
                .collect(),
        };
        for row in self.list.iter_mut().filter(|r| r.id == one.id) {
            row.unread = false;
        }
        self.one = Some(one);
        Some(())
    }
}

fn row(v: &Value) -> Option<MyReport> {
    Some(MyReport {
        id: id(v)?,
        message: plain::line(v.get("message")?.as_str()?, 200),
        state: state(v),
        sent: plain::day(&v["sent"]),
        unread: v["unread"].as_bool().unwrap_or(false),
    })
}

fn said(v: &Value) -> Option<Said> {
    Some(Said {
        by_project: v.get("from")?.as_str()? == "project",
        text: plain::lines(v.get("text")?.as_str()?, MOST_TEXT),
        sent: plain::day(&v["sent"]),
    })
}

/// The number or word of a report. It becomes a piece of an address.
fn id(v: &Value) -> Option<String> {
    let id = match v.get("id")? {
        Value::Number(n) => n.to_string(),
        id => id.as_str()?.to_owned(),
    };
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    (!id.is_empty() && id.len() <= 64 && id.bytes().all(plain)).then_some(id)
}

fn state(v: &Value) -> &'static str {
    match v["state"].as_str() {
        Some("new") => "mr_state_new",
        Some("seen") => "mr_state_seen",
        Some("in_work") => "mr_state_in_work",
        Some("solved") => "mr_state_solved",
        Some("closed") => "mr_state_closed",
        _ => "mr_state_unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_read_without_rows_that_make_no_sense() {
        let mut r = MyReports::default();
        let text = r#"{"page": 1, "pages": 3, "reports": [
            {"id": 7, "message": "a\nb", "state": "in_work", "sent": "2027-02-01T09:00:00Z", "unread": true},
            {"id": "../me", "message": "x"}, {"message": "x"}, 3,
            {"id": "k-1", "message": "<b>", "state": "odd"}]}"#;
        assert!(r.take_list(text.as_bytes()).is_some());
        let [a, b] = r.list() else {
            panic!("{:?}", r.list());
        };
        assert_eq!(
            (a.id.as_str(), a.message.as_str(), a.unread),
            ("7", "a b", true)
        );
        assert_eq!(
            (a.state, a.sent.as_deref()),
            ("mr_state_in_work", Some("2027-02-01"))
        );
        assert_eq!((b.message.as_str(), b.state), ("<b>", "mr_state_unknown"));
        assert_eq!(r.page(), (1, 3));
        assert!(r.take_list(b"{}").is_none());
        assert_eq!(r.list().len(), 2, "what was read stays");
    }

    #[test]
    fn a_report_that_is_read_is_no_longer_unread() {
        let mut r = MyReports::default();
        r.take_list(br#"{"reports": [{"id": "7", "message": "a", "unread": true}]}"#);
        let text = r#"{"id": "7", "message": "a\nb", "state": "solved", "version": "0.3.0",
            "answers": [{"from": "project", "text": "Thanks."}, {"from": "person", "text": "ok"}]}"#;
        assert!(r.take_one(text.as_bytes()).is_some());
        let one = r.one().unwrap();
        assert_eq!(one.message, "a\nb");
        let who: Vec<bool> = one.answers.iter().map(|a| a.by_project).collect();
        assert_eq!(who, [true, false]);
        assert!(!r.list()[0].unread);
    }
}
