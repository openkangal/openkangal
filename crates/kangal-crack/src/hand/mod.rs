// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stress intensity by formulas (docs/design/cracks.md, "By formula").
//!
//! The curved cracks are those of J. C. Newman and I. S. Raju,
//! "Stress-intensity factor equations for cracks in three-dimensional finite
//! bodies subjected to tension and bending loads", NASA TM-85793 (1984), one
//! file each. The straight ones and the test pieces name their source in
//! their files.

mod corner;
mod ellipse;
mod embedded;
mod hole;
pub mod specimen;
mod straight;
mod surface;

use crate::crack::{check, Crack, Shape, Wall};
use crate::doubt::Doubt;
use crate::error::CrackError;
use crate::stress::{Split, Stress};
use std::f64::consts::{FRAC_PI_2, PI};

/// Places along a curved front at which it is looked for the largest value.
const ALONG: usize = 19;

/// K1 (MPa·√mm) of `crack` at the angle `angle` of its ellipse: 0 where it
/// meets the face, a quarter turn at its deepest point. A straight crack has
/// one value.
pub fn stress_intensity(
    crack: &Crack,
    wall: &Wall,
    stress: &Stress,
    angle: f64,
) -> Result<f64, CrackError> {
    check(crack, wall)?;
    if !stress.is_sound() {
        return Err(CrackError::Input("the stress"));
    }
    Ok(of_split(crack, wall, stress.on_crack(crack, wall), angle))
}

/// Of the stress as a line; `crack` is known to fit into `wall`.
pub(crate) fn of_split(crack: &Crack, wall: &Wall, s: Split, angle: f64) -> f64 {
    let angle = angle.clamp(0.0, FRAC_PI_2);
    match crack.shape {
        Shape::Surface => surface::k(crack, wall, s, angle),
        Shape::Corner => corner::k(crack, wall, s, angle),
        Shape::Embedded => embedded::k(crack, wall, s, angle),
        Shape::HoleCorner => hole::corner(crack, wall, s, angle),
        Shape::HoleSurface => hole::surface(crack, wall, s, angle),
        Shape::Through | Shape::Edge | Shape::HoleThrough => {
            straight::factor(crack, wall) * s.largest() * (PI * crack.length).sqrt()
        }
    }
}

/// The values along the front as angle and K1; one of a straight crack.
pub(crate) fn along(crack: &Crack, wall: &Wall, s: Split) -> Vec<[f64; 2]> {
    let count = if crack.shape.is_curved() { ALONG } else { 1 };
    (0..count)
        .map(|i| FRAC_PI_2 * i as f64 / (ALONG - 1) as f64)
        .map(|angle| [angle, of_split(crack, wall, s, angle)])
        .collect()
}

/// K1 along the front: the angle of the ellipse and the value.
pub fn along_front(
    crack: &Crack,
    wall: &Wall,
    stress: &Stress,
) -> Result<Vec<[f64; 2]>, CrackError> {
    stress_intensity(crack, wall, stress, 0.0)?;
    Ok(along(crack, wall, stress.on_crack(crack, wall)))
}

/// What of `crack` lies outside the range its formula was made for.
pub fn doubts(crack: &Crack, wall: &Wall, stress: &Stress) -> Vec<Doubt> {
    let mut out = Vec::new();
    let mut say = |doubt, holds: bool| {
        if holds {
            out.push(doubt);
        }
    };
    let slender = crack.depth / crack.length;
    let deep = crack.depth / wall.reach(crack.shape);
    let long = match crack.shape {
        s if s.is_at_hole() => (wall.hole + crack.length) / (wall.width / 2.0),
        s => crack.length / wall.room(s),
    };
    if crack.shape.is_curved() {
        let least = match crack.shape {
            Shape::Surface | Shape::Embedded => 0.0,
            _ => 0.2,
        };
        say(Doubt::Slender, slender < least || slender > 2.0);
        say(Doubt::NearlyThrough, deep > 0.8);
    }
    // The formulas for a strip without a hole hold for any width.
    if crack.shape.is_curved() || crack.shape == Shape::HoleThrough {
        say(Doubt::Wide, long > 0.5);
    }
    if matches!(crack.shape, Shape::HoleCorner | Shape::HoleSurface) {
        let hole = wall.hole / wall.reach(crack.shape);
        say(Doubt::HoleSize, !(0.5..=2.0).contains(&hole));
    }
    let bends = stress.on_crack(crack, wall).bending.abs() > 0.0;
    let no_bending = matches!(
        crack.shape,
        Shape::Embedded | Shape::HoleSurface | Shape::Through | Shape::Edge | Shape::HoleThrough
    );
    say(Doubt::BendingOnSafeSide, bends && no_bending);
    out
}
