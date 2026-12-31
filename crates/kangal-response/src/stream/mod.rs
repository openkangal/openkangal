// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forces of a stream on blades that swing, and of gusts on blades at rest
//! (docs/design/blades-in-the-stream.md): each strip of a blade is a thin
//! plate that lies along a stream of even density, alone ([`alone`]) or in
//! an endless row ([`Row`]). [`Strip`] brings them onto the motions of a
//! wheel, [`wake_harmonic`] makes gusts of the wakes of the row before.
//!
//! Lengths of a plate are in **half chords** `b`, speeds in that of the
//! stream `W`, everything goes with `exp(i w t)` and `k = w b / W`. `x` runs
//! along the plate from -1 (front) to 1 (back). Blades are counted against the
//! turning; blade `n` moves ahead of the first by `n` times the **step**.
//!
//! It holds for thin blades with little load in a stream far slower than
//! sound that stays on them. It knows no meshes.

mod alone;
mod row;
mod strip;
mod wake;

pub use alone::{alone, sears, theodorsen};
pub use row::Row;
pub use strip::{Moves, Strip};
pub use wake::{ringing, wake_harmonic};

use crate::Complex;

/// Above this `k` the few functions of the load do not follow the waves on
/// the plate any more.
pub const FASTEST: f64 = 10.0;

/// The force across the plate over `rho W² b` of its width, and the moment
/// that turns its nose up over `rho W² b²`, about its middle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    pub lift: Complex,
    pub moment: Complex,
}

/// What the stream answers to three things of size 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pushes {
    /// The plate moves down by a half chord.
    pub down: Push,
    /// It turns its nose up by 1 rad about its middle.
    pub turned: Push,
    /// The plate rests in a gust upwards, `W exp(i (w t - k x))`.
    pub gust: Push,
}
