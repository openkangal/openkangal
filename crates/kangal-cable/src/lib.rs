// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bundles of wires as machine parts, without their electricity: the line a
//! run lies on, how thick it is, the way and the length of every wire, and the
//! whole bundle laid flat. Design: `docs/design/cable-bundles.md`.
//!
//! * `line.rs`: the middle line of a run that is tight or has slack.
//! * `equations.rs`: the linear equations of that.
//! * `hanging.rs`: a line without stiffness, in closed form.
//! * `thickness.rs`: of a run from its wires, and what is wound round it.
//! * `net.rs`: runs, the ways of the wires through them, their lengths.
//! * `flat.rs`: laid out on a board.
//! * `round.rs`: the same with round corners.
//!
//! Units: mm, N and MPa.

mod equations;
mod flat;
mod hanging;
mod line;
mod net;
mod round;
mod thickness;

pub use flat::{lay, NotFlat};
pub use hanging::Hanging;
pub use line::{tight, Ends, Fault, Hanger, Line};
pub use net::{Net, Run, Way, Wire};
pub use round::{lay_round, Flat, FlatRun};
pub use thickness::{of_wires, Tape};
