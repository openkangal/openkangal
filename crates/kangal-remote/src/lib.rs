// SPDX-License-Identifier: AGPL-3.0-or-later
//! Computing on another computer of the house (docs/design/other-computers.md).
//!
//! Two programs become friends once, by a code one shows and a person types
//! at the other; from then on each knows the key of the other, and both prove
//! theirs on every line (TLS 1.3 with bare keys). A [`Host`] computes for its
//! friends, a [`There`] sends a job to one. What crosses the line is in
//! [`wire`]: no command, no path, no program text.
//!
//! Nothing here opens a port or connects by itself: a [`Host`] listens from
//! [`Host::open`] until it is dropped, and a line is made for a job or a
//! pairing alone.
#![cfg(not(target_arch = "wasm32"))]

mod build;
mod code;
mod friends;
mod gate;
mod host;
mod identity;
mod jobs;
mod line;
mod pairing;
mod pieces;
mod place;
mod there;
mod wire;

pub use build::{processor, says_source, source};
pub use code::Code;
pub use friends::{Friend, Friends};
pub use host::{Host, Limits, Shown, LIMITS_ARGUMENT, PORT};
pub use identity::Identity;
pub use pairing::{Pairing, Step};
pub use place::Home;
pub use there::{pair, There};

/// Why something with another computer did not come about, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteError {
    /// It could not be reached, or the line broke.
    Line(String),
    /// It is not who it should be.
    Stranger,
    /// It said no, and why.
    Refused(String),
    /// What came makes no sense.
    Garbage(String),
    /// A file or the store of the key.
    Files(String),
    /// The job is to stop.
    Stopped,
}

impl std::fmt::Display for RemoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RemoteError::Line(why) => write!(f, "no line to it: {why}"),
            RemoteError::Stranger => write!(f, "another computer answers at that address"),
            RemoteError::Refused(why) | RemoteError::Garbage(why) => write!(f, "{why}"),
            RemoteError::Files(why) => write!(f, "a file: {why}"),
            RemoteError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for RemoteError {}

pub(crate) type Hash = [u8; 32];

pub(crate) fn hash(bytes: &[u8]) -> Hash {
    let own = ring::digest::digest(&ring::digest::SHA256, bytes);
    let mut out = [0; 32];
    out.copy_from_slice(own.as_ref());
    out
}

/// Bytes nobody can foresee.
pub(crate) fn chance<const N: usize>() -> Result<[u8; N], RemoteError> {
    use ring::rand::SecureRandom as _;
    let mut out = [0; N];
    let filled = ring::rand::SystemRandom::new().fill(&mut out);
    filled.map_err(|_| RemoteError::Files("the system gives no random numbers".into()))?;
    Ok(out)
}
