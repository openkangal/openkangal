// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way to the project's site (docs/design/site.md, "Sending"): carries
//! out what the session asks for, never on the thread of the window, and
//! keeps a sign-in in the store of the system. One file for each kind of
//! system; the rest of the program knows only [`Link`] and
//! [`kangal_core::site::Store`].

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(not(target_arch = "wasm32"))]
mod files;
#[cfg(not(target_arch = "wasm32"))]
mod http;
mod keep;

#[cfg(target_arch = "wasm32")]
pub use browser::Fetch;
#[cfg(not(target_arch = "wasm32"))]
pub use files::Files;
#[cfg(not(target_arch = "wasm32"))]
pub use http::{Http, Patience};

use kangal_core::site::{may_ask, Link};
pub use keep::store;

/// The largest answer that is read.
const MOST_ANSWER: u64 = 1024 * 1024;

/// Nothing is sent to an address that is not encrypted, wherever it came from.
const NOT_ENCRYPTED: &str = "its address is not encrypted";

/// The head `Retry-After`, in seconds; a date does not count.
fn wait(head: Option<String>) -> Option<u64> {
    head?.trim().parse().ok()
}

/// The link of this system.
pub fn link() -> Box<dyn Link> {
    #[cfg(target_arch = "wasm32")]
    return Box::<Fetch>::default();
    #[cfg(not(target_arch = "wasm32"))]
    return Box::<Http>::default();
}
