// SPDX-License-Identifier: AGPL-3.0-or-later
//! Growth under repeated load (docs/design/cracks.md, "Growth").

mod front;
mod law;
mod run;
mod slowing;
mod tear;

pub use front::{follow, Grown, GrownHistory, Steps};
pub use law::{Law, Rate, Threshold};
pub use run::{grow, Block, End, Growing, History, Moment};
pub use slowing::Slowing;
pub use tear::{Holds, Tearing, Torn};
