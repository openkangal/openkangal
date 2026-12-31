// SPDX-License-Identifier: AGPL-3.0-or-later
//! What makes an answer less certain than it looks.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// Depth over length outside the range of the formula.
    Slender,
    /// More than 0.8 of the wall is cracked.
    NearlyThrough,
    /// More than half of the width is cracked.
    Wide,
    /// The hole is small or large beside the thickness.
    HoleSize,
    /// Bending is taken with its largest stress.
    BendingOnSafeSide,
    /// The wall is close to yielding through, or does.
    LargeYielding,
    /// Without a yield strength only the toughness is looked at.
    NoStrength,
    /// The rings around the front do not agree.
    RingsDiffer,
}

impl fmt::Display for Doubt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Doubt::Slender => {
                "the depth over the length of the crack is outside the range of the formula"
            }
            Doubt::NearlyThrough => {
                "the crack takes more than 0.8 of the wall, where the formula is only an estimate"
            }
            Doubt::Wide => "the crack takes more than half of the width",
            Doubt::HoleSize => {
                "the formula is for a hole with a radius of 0.5 to 2 times the thickness"
            }
            Doubt::BendingOnSafeSide => {
                "bending counts with its largest stress over the crack, on the safe side"
            }
            Doubt::LargeYielding => {
                "the wall beside the crack is close to yielding: growth goes faster than computed"
            }
            Doubt::NoStrength => {
                "yielding of the wall is not judged: the material has no yield and tensile strength"
            }
            Doubt::RingsDiffer => {
                "the rings of elements around the front do not agree: make the mesh there finer"
            }
        })
    }
}
