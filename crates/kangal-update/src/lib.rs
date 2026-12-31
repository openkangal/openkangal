// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program takes a newer version of itself when the person presses Update
//! (docs/design/site.md, "The update").
//!
//! 1. The site gives a small list with a signature ([`list`]). Only the owner of
//!    the project can sign it, so neither the site nor anything in front of it can
//!    make a program run something else.
//! 2. The package for this system comes from an address the program allows
//!    ([`address`], [`fetch`]) and has the size and the hash of the list.
//! 3. It is looked through and unpacked beside the program ([`package`],
//!    [`place`]). [`work`] does all this on a thread of its own, and only one program
//!    at a time does it ([`hold`]).
//! 4. When the window is closed the files are exchanged and the new program is
//!    started; unless it reports itself, everything goes back ([`swap`], [`start`]),
//!    also after a power cut in between (`moving`).
//!
//! Nothing here reaches the network by itself: [`fetch::Net`] is `kangal-net`.

#[cfg(not(target_arch = "wasm32"))]
pub mod address;
#[cfg(not(target_arch = "wasm32"))]
pub mod fetch;
#[cfg(not(target_arch = "wasm32"))]
pub mod hold;
#[cfg(not(target_arch = "wasm32"))]
pub mod key;
#[cfg(not(target_arch = "wasm32"))]
pub mod list;
#[cfg(not(target_arch = "wasm32"))]
pub mod make;
#[cfg(not(target_arch = "wasm32"))]
mod moving;
#[cfg(not(target_arch = "wasm32"))]
pub mod package;
#[cfg(not(target_arch = "wasm32"))]
pub mod place;
#[cfg(not(target_arch = "wasm32"))]
pub mod start;
#[cfg(not(target_arch = "wasm32"))]
pub mod swap;
#[cfg(not(target_arch = "wasm32"))]
mod why;
#[cfg(not(target_arch = "wasm32"))]
pub mod work;

#[cfg(not(target_arch = "wasm32"))]
pub use why::Why;
