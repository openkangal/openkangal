// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the laws of stuff that crushes, cracks and breaks ask for: foam,
//! honeycomb, ground, concrete, cast iron, glass; and metal that warms, tears
//! by its holes or breaks by the state of stress.

use super::kinds::{needed, usual, TURN_X, TURN_Y, TURN_Z};
use super::Allowed::*;
use super::{CurveOf, NumberOf};

const fn curve(
    key: &'static str,
    label: &'static str,
    axes: [&'static str; 2],
    needed: bool,
    says: &'static str,
) -> CurveOf {
    CurveOf {
        key,
        label,
        axes,
        needed,
        says,
    }
}

const SOLID: &str = "Only without a curve: the pressure is then estimated from the solid";

pub(super) const FOAM: &[NumberOf] = &[
    usual(0.0, needed("pull", "Strength pulled", "MPa", FromZero, "0: half of the pressure it starts to crush at, which is a guess")),
    usual(0.0, needed("returns", "Springs back", "", FromZero, "Share of the pressure it gives back, 0 to 1; 0: it stays crushed")),
    usual(0.0, needed("filled", "Filled share", "", FromZero, "Density of the foam over that of its solid. Only without a curve, with one of the three values below")),
    usual(0.0, needed("solid_yields", "Yield stress of the solid", "MPa", FromZero, SOLID)),
    usual(0.0, needed("solid_young", "Stiffness of a solid like rubber", "MPa", FromZero, SOLID)),
    usual(0.0, needed("solid_bends", "Bending strength of a brittle solid", "MPa", FromZero, SOLID)),
];
pub(super) const FOAM_CURVES: &[CurveOf] = &[
    curve(
        "crush",
        "Block pressed",
        ["Crushing, 1 - V / V0", "Pressure, MPa"],
        false,
        "From 0 on. Beyond its end the foam is full and as stiff as its elastic modulus",
    ),
    curve(
        "faster",
        "Factor at speed",
        ["Crushing by the second", "Factor of the pressure"],
        false,
        "Not given: the same at every speed",
    ),
];

const SURFACE: &str =
    "The surface is q^2 / A^2 + p^2 / B^2 = 1, A = A0 + A1 f^A2 by the filled share f";
pub(super) const FOAM_ALL_ROUND: &[NumberOf] = &[
    needed(
        "filled",
        "Filled share",
        "",
        AboveZero,
        "Density of the foam over that of its solid",
    ),
    needed("shape0", "A0", "MPa", AboveZero, SURFACE),
    usual(0.0, needed("shape1", "A1", "MPa", FromZero, SURFACE)),
    usual(1.0, needed("shape2", "A2", "", FromZero, SURFACE)),
    needed(
        "mean0",
        "B0",
        "MPa",
        AboveZero,
        "B = B0 + B1 f^B2 when pressed; B0 when pulled",
    ),
    usual(
        0.0,
        needed(
            "mean1",
            "B1",
            "MPa",
            FromZero,
            "B = B0 + B1 f^B2 when pressed",
        ),
    ),
    usual(
        1.0,
        needed("mean2", "B2", "", FromZero, "B = B0 + B1 f^B2 when pressed"),
    ),
];

const ALONE: &str = "Of this stress alone, before it crushes";
pub(super) const APART: &[NumberOf] = &[
    needed("stiff_x", "Stiffness, x", "MPa", AboveZero, ALONE),
    needed("stiff_y", "Stiffness, y", "MPa", AboveZero, ALONE),
    needed("stiff_z", "Stiffness, z", "MPa", AboveZero, ALONE),
    needed("stiff_yz", "Stiffness in shear yz", "MPa", AboveZero, ALONE),
    needed("stiff_xz", "Stiffness in shear xz", "MPa", AboveZero, ALONE),
    needed("stiff_xy", "Stiffness in shear xy", "MPa", AboveZero, ALONE),
    needed(
        "full_at",
        "Full at a crushing of",
        "",
        AboveZero,
        "1 - V / V0, below 1; from there on it is its solid",
    ),
    needed(
        "solid_young",
        "Stiffness of the solid",
        "MPa",
        AboveZero,
        "Once it is full",
    ),
    usual(
        0.3,
        needed(
            "solid_poisson",
            "Poisson's ratio of the solid",
            "",
            FromZero,
            "Once it is full, below 0.5",
        ),
    ),
    needed(
        "solid_yields",
        "Yield stress of the solid",
        "MPa",
        AboveZero,
        "Once it is full",
    ),
    TURN_Z,
    TURN_Y,
    TURN_X,
];
const BY_CRUSHING: [&str; 2] = ["Crushing, 1 - V / V0", "Stress, MPa"];
const PUSHED: &str = "What it bears pressed along this axis, over how far it is crushed";
const PULLED: &str = "Not given: as pressed";
const SHEARED: &str = "What it bears in this shear, over how far it is crushed";
pub(super) const APART_CURVES: &[CurveOf] = &[
    curve("push_x", "Pressed, x", BY_CRUSHING, true, PUSHED),
    curve("push_y", "Pressed, y", BY_CRUSHING, true, PUSHED),
    curve("push_z", "Pressed, z", BY_CRUSHING, true, PUSHED),
    curve("pull_x", "Pulled, x", BY_CRUSHING, false, PULLED),
    curve("pull_y", "Pulled, y", BY_CRUSHING, false, PULLED),
    curve("pull_z", "Pulled, z", BY_CRUSHING, false, PULLED),
    curve("shear_yz", "Sheared, yz", BY_CRUSHING, true, SHEARED),
    curve("shear_xz", "Sheared, xz", BY_CRUSHING, true, SHEARED),
    curve("shear_xy", "Sheared, xy", BY_CRUSHING, true, SHEARED),
];

pub(super) const GROUND: &[NumberOf] = &[
    needed("friction", "Friction angle", "\u{b0}", FromZero, "How the shear it bears rises with the pressure"),
    needed("cohesion", "Cohesion", "MPa", AboveZero, "The shear it bears without pressure"),
    needed("opening", "Angle of opening", "\u{b0}", FromZero, "How it swells where it shears; at most the friction angle, 0 where nothing is known"),
    needed("edge", "Which strength", "", FromZero, "0: that of a pressed test piece; 1: that of a pulled one, the lower: for tunnels, slopes and walls"),
    usual(0.0, needed("hardens", "Hardening", "MPa", FromZero, "Gained for a plastic strain of 1")),
    usual(0.0, needed("pull", "Largest mean pull", "MPa", FromZero, "It opens there; 0: where the friction law ends")),
];

pub(super) const CONCRETE: &[NumberOf] = &[
    needed(
        "pull",
        "Strength pulled",
        "MPa",
        AboveZero,
        "It cracks there",
    ),
    needed(
        "energy",
        "Energy of a crack",
        "N/mm",
        AboveZero,
        "By the area of the crack, until nothing holds it any more",
    ),
    usual(
        0.0,
        needed(
            "push",
            "Strength pressed",
            "MPa",
            FromZero,
            "0: it never crushes",
        ),
    ),
    usual(
        0.0,
        needed(
            "both",
            "Strength pressed two ways",
            "MPa",
            FromZero,
            "0: 1.16 times that pressed one way",
        ),
    ),
    usual(
        0.0,
        needed(
            "opening",
            "Angle of opening",
            "\u{b0}",
            FromZero,
            "How it swells where it is crushed",
        ),
    ),
];

const BY_STRAIN: [&str; 2] = ["Plastic strain", "Yield stress, MPa"];
pub(super) const IRON_CURVES: &[CurveOf] = &[
    curve(
        "pulled",
        "Pulled",
        BY_STRAIN,
        true,
        "Of a pulled bar, from a plastic strain of 0 on",
    ),
    curve(
        "pressed",
        "Pressed",
        BY_STRAIN,
        true,
        "Of a pressed one; it begins several times higher",
    ),
];

pub(super) const GLASS: &[NumberOf] = &[
    needed(
        "strength",
        "Strength",
        "MPa",
        AboveZero,
        "The pull at which 63 % of the pieces tested broke",
    ),
    needed(
        "area",
        "Area of the pieces",
        "mm\u{b2}",
        AboveZero,
        "Of each piece tested, where it was pulled",
    ),
    needed(
        "seconds",
        "Time of the test",
        "s",
        AboveZero,
        "How long that pull stood",
    ),
    needed(
        "scatter",
        "Weibull modulus",
        "",
        AboveZero,
        "The larger, the less the strength scatters",
    ),
    needed(
        "tires",
        "Tiring, n",
        "",
        AboveZero,
        "Its life goes as the pull to minus n",
    ),
    usual(
        0.0,
        needed(
            "toughened",
            "Push in its skin",
            "MPa",
            FromZero,
            "Of toughened glass; taken from every pull",
        ),
    ),
    usual(
        0.0,
        needed(
            "stands",
            "The load stands for",
            "s",
            FromZero,
            "In a static study; 0: as long as in the test",
        ),
    ),
];

pub(super) const HEATED: &[NumberOf] = &[
    needed("first", "A", "MPa", AboveZero, "Yield stress = (A + B p^n) (1 + C ln(v / v0)) (1 - h^m), p the plastic strain, h from the room (0) to melting (1)"),
    needed("gain", "B", "MPa", FromZero, "Gained with the plastic strain"),
    needed("exponent", "n", "", FromZero, "How it is gained"),
    usual(0.0, needed("by_speed", "C", "", FromZero, "How it rises with the speed; 0: the same at every speed")),
    usual(1.0, needed("speed", "v0", "1/s", AboveZero, "The speed of the values A, B and n")),
    usual(1.0, needed("softens", "m", "", AboveZero, "How it falls with the temperature")),
    usual(20.0, needed("room", "Temperature of the values", "\u{b0}C", Any, "Of A, B and n")),
    needed("melts", "Melts at", "\u{b0}C", Any, "Nothing holds there"),
    usual(0.95, needed("share", "Work that becomes heat", "", FromZero, "0 to 1. A part stays in the metal, so the usual value is rather high")),
];

pub(super) const HOLES: &[NumberOf] = &[
    needed(
        "starts",
        "Holes at the start",
        "",
        FromZero,
        "Their share of the volume, f0",
    ),
    needed(
        "born",
        "Holes born",
        "",
        FromZero,
        "Their share when all are there, fN; 0: none",
    ),
    usual(
        0.3,
        needed(
            "born_at",
            "They are born at",
            "",
            FromZero,
            "Plastic strain around which, eN",
        ),
    ),
    usual(
        0.1,
        needed("born_spread", "Spread around it", "", AboveZero, "sN"),
    ),
    needed("joins", "They run together from", "", AboveZero, "Share fc"),
    needed("tears", "It tears at", "", AboveZero, "Share fF, below 1"),
    usual(
        1.5,
        needed("q1", "q1", "", AboveZero, "Of the yield surface"),
    ),
    usual(
        1.0,
        needed("q2", "q2", "", AboveZero, "Of the yield surface"),
    ),
    usual(
        2.25,
        needed(
            "q3",
            "q3",
            "",
            AboveZero,
            "Of the yield surface; the square of q1 is usual",
        ),
    ),
];

const ENERGY: NumberOf = usual(0.0, needed("energy", "Energy of a crack", "N/mm", FromZero, "By its area, while it lets go; 0: it lets go at once. A study in steps breaks only with it"));
const NONE_BELOW: NumberOf = usual(
    -1000.0,
    needed(
        "none_below",
        "Never breaks below",
        "",
        Any,
        "Mean stress over equivalent stress; pressed one way it is -0.33",
    ),
);
const FITTED: NumberOf = usual(0.0, needed("fitted", "Found with elements of", "mm", FromZero, "The strains hold for that size; with it they are carried to other sizes. 0: taken as they are"));
const NECK: NumberOf = usual(
    0.0,
    needed(
        "neck",
        "A neck begins at",
        "",
        FromZero,
        "Plastic strain. Only what comes after it goes with the size of the elements",
    ),
);

pub(super) const BY_POINTS: &[NumberOf] = &[ENERGY, NONE_BELOW, FITTED, NECK];
const BY_STATE: [&str; 2] = [
    "Mean stress over equivalent stress",
    "Plastic strain at break",
];
pub(super) const BY_POINTS_CURVES: &[CurveOf] = &[
    curve(
        "pulled",
        "Pulled bars",
        BY_STATE,
        true,
        "A smooth bar is at 0.33, notched ones higher",
    ),
    curve(
        "sheared",
        "Sheared",
        BY_STATE,
        false,
        "Plain shear is at 0. Not given: as pulled bars",
    ),
    curve(
        "pressed",
        "Pressed, or pulled two ways",
        BY_STATE,
        false,
        "Not given: as pulled bars",
    ),
];

const FORMULA: &str = "Strain at break = (D1 + D2 exp(D3 s)) (1 + D4 ln(v / v0)) (1 + D5 h), s the mean stress over the equivalent one, h from the temperature of the values (0) to melting (1)";
pub(super) const BY_FORMULA: &[NumberOf] = &[
    needed("d1", "D1", "", Any, FORMULA),
    needed("d2", "D2", "", Any, FORMULA),
    needed(
        "d3",
        "D3",
        "",
        Any,
        "Below zero: the more it is pulled from all sides, the earlier it breaks",
    ),
    usual(0.0, needed("d4", "D4", "", Any, "By the speed")),
    usual(0.0, needed("d5", "D5", "", Any, "By the temperature")),
    usual(
        1.0,
        needed("speed", "v0", "1/s", AboveZero, "The speed of the values"),
    ),
    usual(
        20.0,
        needed("room", "Temperature of the values", "\u{b0}C", Any, ""),
    ),
    usual(
        1500.0,
        needed("melts", "Melts at", "\u{b0}C", Any, "Only for D5"),
    ),
    ENERGY,
    NONE_BELOW,
    FITTED,
    NECK,
];

const PLANE: &str = "It breaks on the plane where the shear and c1 times the pull reach c2";
pub(super) const BY_PLANE: &[NumberOf] = &[
    needed("friction", "c1", "", FromZero, PLANE),
    needed("strength", "c2", "MPa", AboveZero, PLANE),
    needed(
        "flows",
        "A of the metal",
        "MPa",
        AboveZero,
        "Its true stress is A p^n, p the plastic strain",
    ),
    needed(
        "exponent",
        "n of the metal",
        "",
        AboveZero,
        "Its true stress is A p^n",
    ),
    ENERGY,
    NONE_BELOW,
    FITTED,
    NECK,
];
