// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which facets a node may touch soon, and which of its own body it may touch
//! at all: the search over skins that all engines share
//! ([`kangal_fe::skins`]).

pub(crate) use kangal_fe::skins::{nearest, Bounds, Grid, OwnSkin};
