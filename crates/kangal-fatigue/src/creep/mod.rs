// SPDX-License-Identifier: AGPL-3.0-or-later
//! Life of hot parts: creep rupture, creep strain and their sum with fatigue
//! over a mission (docs/design/fatigue.md, "Hot parts").
//!
//! Temperatures are in kelvin, times in hours, stresses in MPa.

mod course;
mod larson_miller;
mod least_squares;
mod material;
mod mission;
mod norton;

#[cfg(test)]
mod course_tests;
#[cfg(test)]
mod creep_tests;
#[cfg(test)]
mod mission_tests;

pub use course::{Course, CreepLaws, Moment, Piece, Used, Warmth};
pub use larson_miller::{LarsonMiller, RuptureTest};
pub use mission::{
    centrifugal, compute_mission, Interaction, Mission, MissionNote, MissionResult, RuptureStress,
    Stage, Temperature,
};
pub use norton::{Norton, RateTest};

use kangal_matdata::Quality;

/// Where creep values come from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Origin {
    pub quality: Quality,
    pub source: String,
}

impl Origin {
    pub fn new(quality: Quality, source: &str) -> Origin {
        Origin {
            quality,
            source: source.into(),
        }
    }
}
