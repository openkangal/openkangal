// SPDX-License-Identifier: AGPL-3.0-or-later
//! Goal search over dimensions, for goals that take minutes to compute
//! (docs/design/goal-search.md).
//!
//! A [`Study`] names the variables with their ranges, one or two goals and
//! the limits. A [`Search`] says which points to compute next and is told
//! what came out, or that a point failed; the caller computes them, one by
//! one or several side by side. It lays the first points evenly
//! ([`sampling`]), fits a smooth surface to every value ([`surface`]) and
//! puts further points where that surface promises most ([`propose`]). Slopes
//! that come with the values spare it points, unless they mislead
//! ([`foretold`]); with them it can also just go downhill from the start ([`steps`]).
//! [`plans`] lays runs that are to be computed whatever comes out of them.
//! [`scatter`] says how many parts fail when the inputs scatter.
//! [`Trust`] says which input matters, and whether the runs can be believed.
//! [`found_back`] finds unknown inputs from measured values.
//! [`search`] is the loop for goals at hand as a function.
//!
//! Everything is deterministic for a given seed. No document, no geometry:
//! the numbers may come from any study.

mod bounds;
mod foretold;
mod found_back;
mod front;
mod moments;
mod normal;
mod place;
pub mod plans;
mod point;
mod propose;
mod random;
mod reading;
mod sampling;
pub mod scatter;
mod search;
mod slopes;
mod steps;
mod study;
mod surface;
mod trust;

pub use foretold::Foretold;
pub use found_back::{found_back, Back, NotFound};
pub use front::hypervolume;
pub use moments::{along_a_line, in_order, Moments};
pub use point::{Answer, Point, Values};
pub use search::{least_points, search, Search, Settings, Told};
pub use study::{Goal, Limit, Sense, Study, StudyError, Variable};
pub use trust::{runs_needed, shares, Fit, Level, NoTrust, Shares, Trust};
