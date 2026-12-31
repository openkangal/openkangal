// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is read from a computed flow: forces, lines of flow, quality.

mod carry_over;
mod doubt;
mod ending;
mod even;
mod follow;
mod followed;
mod forces;
mod means;
mod near;
mod pieces;
mod quality;
mod reader;
mod tracks;

pub(crate) use carry_over::parents;
pub use doubt::{doubt_of_mean, Told};
pub use ending::{ending, told, Ending};
pub(crate) use ending::{is_known, stands};
pub use even::EvenWalls;
pub use follow::{jumps, to_halve, Budget, For, Measures};
pub use forces::Force;
pub(crate) use means::Gathered;
pub use means::{Means, Tone};
pub use pieces::WallPieces;
pub(crate) use quality::Judged;
pub use quality::{extrapolate, Extrapolated, Finding, Quality, Verdict};
pub use reader::Reader;
pub(crate) use tracks::{settling_time, slower, Chance, Hit, Leg, Rider};
pub use tracks::{
    Eddies, Entered, Flight, Inlet, Particle, Sizes, Strike, Track, TrackEnd, Tracks,
};

#[cfg(test)]
mod flight_tests;
#[cfg(test)]
#[path = "../read_tests.rs"]
mod tests;
