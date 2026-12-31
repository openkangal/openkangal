// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a vault records: settings, items, revisions, iterations, locks and
//! the event log. All of it is plain JSON, one file per item, readable by
//! hand (docs/design/vault.md).

use serde::{Deserialize, Serialize};
use std::fmt;

/// The version of the vault layout (`vault.json`).
pub const LAYOUT_VERSION: u32 = 1;

/// `vault.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub version: u32,
    pub name: String,
    pub created: String,
    /// `letters` (A, B, ... without I O Q S X Z) is the only scheme so far.
    pub revision_scheme: String,
    /// May an agent Release or make Obsolete? Default false: those two moves
    /// need a human.
    #[serde(default)]
    pub agents_may_release: bool,
}

/// The lifecycle state of a revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    InWork,
    Frozen,
    Released,
    Obsolete,
}

impl State {
    pub const KEYS: [&'static str; 4] = ["in_work", "frozen", "released", "obsolete"];
    pub fn key(self) -> &'static str {
        Self::KEYS[self as usize]
    }
    /// The state a Promote moves to; `None` for Obsolete.
    pub fn next(self) -> Option<State> {
        match self {
            State::InWork => Some(State::Frozen),
            State::Frozen => Some(State::Released),
            State::Released => Some(State::Obsolete),
            State::Obsolete => None,
        }
    }
    /// The state a Demote moves to: only Frozen goes back to In Work.
    pub fn previous(self) -> Option<State> {
        (self == State::Frozen).then_some(State::InWork)
    }
}

/// A pinned link: the exact iteration of another item that a document was
/// checked in against.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    /// The permanent id of the linked document.
    pub id: String,
    pub name: String,
    /// `B.2`; absent when the linked document was not in the vault.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// One saved state of a revision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Iteration {
    pub number: u32,
    /// The content hash: the key of the object.
    pub hash: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_number: Option<String>,
    pub author: String,
    /// The agent that did it, when one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub date: String,
    pub comment: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Pin>,
}

/// A revision: a letter, a state and its iterations (never removed).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Revision {
    pub letter: String,
    pub state: State,
    pub iterations: Vec<Iteration>,
}

/// The item a document is in the vault.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// The document's permanent id.
    pub id: String,
    /// `kpart`, `kproduct` or `kdraw`.
    pub kind: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_number: Option<String>,
    pub created: String,
    pub revisions: Vec<Revision>,
}

impl Item {
    pub fn latest(&self) -> Option<&Revision> {
        self.revisions.last()
    }
    pub fn revision(&self, letter: &str) -> Option<&Revision> {
        self.revisions.iter().find(|r| r.letter == letter)
    }
    /// The iteration `label` (`B.2`) names.
    pub fn iteration(&self, label: &str) -> Option<(&Revision, &Iteration)> {
        let (letter, n) = crate::revision::split(label)?;
        let r = self.revision(letter)?;
        Some((r, r.iterations.iter().find(|i| i.number == n)?))
    }
    /// The label of the newest iteration of the newest revision.
    pub fn latest_label(&self) -> Option<String> {
        let r = self.latest()?;
        Some(crate::revision::label(
            &r.letter,
            r.iterations.last()?.number,
        ))
    }
}

/// `locks/<id>.lock`: who has an item checked out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lock {
    pub item: String,
    pub user: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub date: String,
    /// Where the working copy was written.
    pub work_path: String,
    /// The label checked out (`A.3`).
    pub label: String,
}

/// One line of the event log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub date: String,
    pub user: String,
    /// The agent (MCP client name) that made it; absent: a person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub action: String,
    pub item: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

/// Who acts. In a local vault a name from Options (default: the operating
/// system's user name); there is no authentication.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Actor {
    pub name: String,
    pub email: Option<String>,
    /// Set when an agent acts (the MCP session's client name).
    pub agent: Option<String>,
}

/// An actor and the time (RFC 3339 UTC), told by the caller: the core has no
/// clock.
#[derive(Clone, Debug)]
pub struct Ctx {
    pub actor: Actor,
    pub now: String,
}

/// Which iteration of an item to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// The pinned iteration.
    AsSaved,
    /// The newest iteration of the newest revision.
    Latest,
    /// The newest iteration of the newest Released revision.
    LatestReleased,
}

impl Rule {
    pub const KEYS: [&'static str; 3] = ["rule_as_saved", "rule_latest", "rule_latest_released"];
    pub const ALL: [Rule; 3] = [Rule::AsSaved, Rule::Latest, Rule::LatestReleased];
}

/// Why a vault operation did not happen.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Store(String),
    /// A file that is not a document of ours, or a damaged vault file.
    Invalid(String),
    AlreadyInVault(String),
    NotInVault(String),
    NoVault,
    /// Checked out by someone: user, date.
    CheckedOutBy(String, String),
    NotCheckedOut,
    NotCheckedOutByYou(String),
    /// The revision is not In Work: Check Out and edits are refused.
    NotInWork(State),
    /// The document is not the one the item is.
    WrongDocument,
    /// The item is checked out: check it in first.
    StillCheckedOut(String),
    /// A move the lifecycle does not have.
    BadMove(State, &'static str),
    /// Release and Obsolete need a human (`agents_may_release`).
    HumanOnly(State),
    /// A Release whose pinned links are not all Released (`Blocker`s).
    ReleaseBlocked(Vec<crate::vault::Blocker>),
    NoSuchRevision(String),
    VaultExists,
    /// Someone else changed the item while it was being changed.
    Changed(String),
    /// A baseline or change request of that name is there already.
    NameTaken(String),
    /// A move a change request does not have.
    BadChange(crate::change::ChangeState, &'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Store(m) => write!(f, "the vault cannot be read or written: {m}"),
            Error::Invalid(m) => write!(f, "{m}"),
            Error::AlreadyInVault(n) => write!(f, "{n} is already in the vault"),
            Error::NotInVault(n) => write!(f, "{n} is not in the vault"),
            Error::NoVault => write!(f, "no vault is open"),
            Error::CheckedOutBy(u, d) => write!(f, "checked out by {u} since {d}"),
            Error::NotCheckedOut => write!(f, "the item is not checked out"),
            Error::NotCheckedOutByYou(u) => write!(f, "the item is checked out by {u}, not you"),
            Error::NotInWork(s) => {
                write!(f, "the revision is {}: it cannot be checked out", s.key())
            }
            Error::WrongDocument => write!(f, "this document is not the item"),
            Error::StillCheckedOut(u) => {
                write!(f, "the item is checked out by {u}: check it in first")
            }
            Error::BadMove(s, what) => write!(f, "a {} revision cannot be {what}", s.key()),
            Error::HumanOnly(s) => write!(f, "only a person may make a revision {}", s.key()),
            Error::ReleaseBlocked(b) => {
                write!(f, "{} linked document(s) are not Released", b.len())
            }
            Error::NoSuchRevision(l) => write!(f, "there is no revision or iteration {l}"),
            Error::VaultExists => write!(f, "there is a vault here already"),
            Error::Changed(n) => {
                write!(f, "{n} was changed by someone else just now: try again")
            }
            Error::NameTaken(n) => write!(f, "there is one called {n} already"),
            Error::BadChange(s, what) => {
                write!(f, "a {} change request cannot be {what}", s.key())
            }
        }
    }
}

impl std::error::Error for Error {}
