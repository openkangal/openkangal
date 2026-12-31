// SPDX-License-Identifier: AGPL-3.0-or-later
//! The force of a cut, and how far a wall, a tool and a vice let the part give
//! way under it (docs/design/manufacturability.md, "Under the cut"). Lengths
//! in mm, forces in N, moduli and cutting numbers in MPa.

use std::f64::consts::PI;

/// The exponent of the thickness of the chip that steels and aluminium share.
pub const USUAL_EXPONENT: f64 = 0.25;
/// Pushed at its free edge far from its ends, a wall held at its foot gives
/// way as a strip this many times as wide as it is high.
pub const STRIP: f64 = 2.002;
/// The same at the end of the wall: on the safe side.
pub const STRIP_AT_END: f64 = 1.0;
/// The core of an end mill over its diameter.
pub const CORE: f64 = 0.8;

/// The cutting number and the exponent of a metal. The numbers are averages:
/// 30 percent to either side is usual, and alloys of aluminium in use take more
/// than the pure one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub name: &'static str,
    pub number: f64,
    pub exponent: f64,
}

pub const CUTS: [Cut; 7] = [
    cut("Steel, less than 0.55 % carbon", 1500.0, 0.25),
    cut("Steel with more carbon, soft low alloy steel", 1700.0, 0.25),
    cut("Tool steel", 2900.0, 0.25),
    cut("Stainless steel", 2800.0, 0.21),
    cut("Grey cast iron", 1100.0, 0.28),
    cut("Aluminium, pure", 350.0, 0.25),
    cut("Titanium, pure", 1300.0, 0.23),
];

const fn cut(name: &'static str, number: f64, exponent: f64) -> Cut {
    Cut {
        name,
        number,
        exponent,
    }
}

/// The force on a chip of the width and the thickness, along the way of the
/// cut.
pub fn force(number: f64, exponent: f64, width: f64, chip: f64) -> f64 {
    number * chip.powf(1.0 - exponent) * width
}

/// How far a wall held at its foot gives way under a force across it at its
/// free edge, where a strip of the width `strip` carries it.
pub fn wall_gives(
    force: f64,
    height: f64,
    thick: f64,
    [young, poisson]: [f64; 2],
    strip: f64,
) -> f64 {
    let plate = young * thick.powi(3) / (12.0 * (1.0 - poisson * poisson));
    force * height.powi(3) / (3.0 * plate * strip)
}

/// How far the tip of a round tool gives way that stands out by `out`; `core`:
/// the diameter that carries.
pub fn tool_gives(force: f64, out: f64, core: f64, young: f64) -> f64 {
    64.0 * force * out.powi(3) / (3.0 * PI * young * core.powi(4))
}

/// The force of a vice that holds against `force` along its jaws, both of them
/// rubbing; `doubt`: so many times more than needed.
pub fn vice(force: f64, friction: f64, doubt: f64) -> f64 {
    doubt * force / (2.0 * friction)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, part: f64) {
        assert!((a - b).abs() <= part * b.abs(), "{a}, expected {b}");
    }

    #[test]
    fn a_wall_and_a_tool_under_a_cut_worked_out_by_hand() {
        let aluminium = CUTS[5];
        let f = force(aluminium.number, aluminium.exponent, 5.0, 0.05);
        near(f, 185.04, 1e-3);
        // Half of it across a wall 30 high and 2 thick.
        let elastic = [70_000.0, 0.3];
        let w = wall_gives(0.5 * f, 30.0, 2.0, elastic, STRIP * 30.0);
        near(w, 0.270, 0.01);
        // The factor of an endless plate, by a Fourier sum along it.
        let plate = 70_000.0 * 8.0 / (12.0 * 0.91);
        near(w * plate / (0.5 * f * 900.0), 0.1665, 0.01);
        near(tool_gives(100.0, 60.0, 10.0, 600_000.0), 0.024_45, 1e-3);
        near(vice(800.0, 0.2, 2.0), 4000.0, 1e-12);
    }
}
