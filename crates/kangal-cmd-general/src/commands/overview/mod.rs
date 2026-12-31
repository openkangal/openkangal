// SPDX-License-Identifier: AGPL-3.0-or-later
//! Windows that show the part as a whole: how long each feature takes, and
//! what reads what (docs/design/small-helps.md). They change nothing.

mod net;
mod times;

pub use net::DependenceNet;
pub use times::FeatureTimes;
