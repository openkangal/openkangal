// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wire of a coil on a core, by the laws the alternating field has for it
//! ([`RoundWire`]): the field in the window rises evenly through the coil.

use kangal_electro::magnetic::RoundWire;
use kangal_electro::MU_0;
use std::f64::consts::{PI, SQRT_2};

/// Round strands side by side in a turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strands {
    pub count: usize,
    /// mm, of the metal.
    pub diameter: f64,
}

/// Ω·mm of copper at 20 °C, and what a degree adds.
const COPPER: f64 = 1.724e-5;
const BY_DEGREE: f64 = 0.003_93;

/// Resisting more than this against the alternating current, a wire is parted
/// into thinner strands.
const ENOUGH: f64 = 1.3;
/// Thinner strands than this are not offered, mm.
const THINNEST: f64 = 0.05;
const COUNTS: [usize; 16] = [
    1, 2, 3, 5, 7, 12, 20, 35, 60, 100, 160, 250, 400, 630, 1000, 1600,
];
/// Waves of a square current, and the part of the period its edges take.
const WAVES: usize = 99;
const EDGE: f64 = 0.02;

pub(super) fn resistivity(celsius: f64) -> f64 {
    COPPER * (1.0 + BY_DEGREE * (celsius - 20.0))
}

impl Strands {
    /// How many times more than against a steady current a coil of `turns`,
    /// `high` along the leg, resists at a frequency.
    pub fn factor(&self, frequency: f64, celsius: f64, turns: f64, high: f64) -> f64 {
        let wire = RoundWire {
            diameter: self.diameter,
            strands: self.count as f64,
            conductivity: 1.0 / resistivity(celsius),
        };
        // For 1 A: the field on the full side of the coil, whose square is
        // a third as large in the mean; and the heat of the current itself.
        let full = MU_0 * turns / high;
        let own = resistivity(celsius) / wire.section().powi(2);
        wire.crowding(frequency) + wire.drawn(frequency) * full * full / 3.0 / own
    }

    /// The same for a square current with slanted edges.
    pub fn factor_of_square(&self, frequency: f64, celsius: f64, turns: f64, high: f64) -> f64 {
        let (mut heat, mut all) = (0.0, 0.0);
        for n in (1..=WAVES).step_by(2) {
            let n = n as f64;
            let slant = PI * n * EDGE;
            let size = 4.0 / (SQRT_2 * PI * n) * slant.sin() / slant;
            heat += size * size * self.factor(n * frequency, celsius, turns, high);
            all += size * size;
        }
        heat / all
    }
}

/// The fewest strands with `metal` mm² in all that resist a frequency little
/// more than a steady current.
pub(super) fn strands(metal: f64, frequency: f64, celsius: f64, turns: f64, high: f64) -> Strands {
    let of = |count: usize| Strands {
        count,
        diameter: (4.0 * metal / (PI * count as f64)).sqrt(),
    };
    let mut best = of(1);
    let mut least = best.factor(frequency, celsius, turns, high);
    for count in COUNTS {
        let own = of(count);
        if own.diameter < THINNEST || least <= ENOUGH {
            break;
        }
        let factor = own.factor(frequency, celsius, turns, high);
        if factor < least {
            (best, least) = (own, factor);
        }
    }
    best
}
