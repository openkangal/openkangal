// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bolted joints by rules, after the way of VDI 2230: the preload with its
//! scatter against what the joint must not do. Design:
//! `docs/design/fastening.md`, "Bolts".

mod joint;
mod shank;
#[cfg(test)]
mod shank_tests;
#[cfg(test)]
mod tests;
mod thread;
mod tightening;

pub use joint::{judge_bolt, BoltCase, BoltVerdict, Clamped, Loads};
pub use shank::{thread_holds, Plate, Row};
pub use thread::{Engagement, Strengths, Thread};
pub use tightening::{Preload, Tightening};
