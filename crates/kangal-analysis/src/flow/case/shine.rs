// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is told of walls that shine at each other, and of the sun on them.

use glam::DVec3;

/// Warm walls shine at each other through the fluid (docs/design/flow-shine.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shines {
    /// The part of a black body's light that a wall sends out and takes up, where nothing else
    /// is told of it ([`super::Does::Shines`]).
    pub walls: f64,
    /// The fluid swallows this part of the light on each metre, 1/m, and gives off its own;
    /// 0: it is clear.
    pub swallows: f64,
    /// How warm is what is seen through the openings or far away, °C; `None`: as what would
    /// come in from there.
    pub around: Option<f64>,
    pub sun: Option<SunOn>,
}

impl Shines {
    /// Paint, plastics and oxides through clear air.
    pub const USUAL: Shines = Shines {
        walls: 0.9,
        swallows: 0.0,
        around: None,
        sun: None,
    };
}

/// The light of the sun where the bodies are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunOn {
    /// The way to the sun, of any length.
    pub towards: DVec3,
    /// Away from the ground.
    pub up: DVec3,
    /// W/m² square to its way.
    pub beam: f64,
    /// W/m² that the sky brings to flat ground, and that ground throws up.
    pub sky: f64,
    pub ground: f64,
    /// The part of it that walls take up, where nothing else is told of them.
    pub taken: f64,
}
