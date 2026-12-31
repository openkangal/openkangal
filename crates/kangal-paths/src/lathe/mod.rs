// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turning (docs/design/turning-paths.md): everything lies in a half plane
//! through the axis. A place is (z, r): z along the axis, 0 at the front, the
//! chuck below; r away from it. mm.
//!
//! - [`outline`]: the part as r over z.
//! - [`insert`]: the cutting edge, and what it reaches of an outline.
//! - [`passes`]: rough, along the outline, across the front, parting off.
//! - [`groove`]: straight in where the insert left metal.
//! - [`thread`]: the cuts of a thread.
//! - [`speed`]: turns with an even speed at the skin, and the time.
//! - [`bar`]: the raw bar, cut move by move; does the insert go into the part?
//! - [`words`]: the program, written and read back.

pub mod bar;
pub mod groove;
pub mod insert;
pub mod outline;
pub mod passes;
pub mod speed;
pub mod thread;
pub mod words;

use glam::DVec2;

/// What the tool does; places are those of the point that is measured: the
/// corner of the box round the nose, nearest to chuck and axis.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Rapid(DVec2),
    /// `feed` in mm a turn.
    Cut {
        to: DVec2,
        feed: f64,
    },
    /// So far along the axis with each turn.
    Thread {
        to: DVec2,
        lead: f64,
    },
}

impl Step {
    pub fn end(&self) -> DVec2 {
        match self {
            Step::Rapid(to) | Step::Cut { to, .. } | Step::Thread { to, .. } => *to,
        }
    }
}
