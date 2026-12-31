// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts and the icon of Mould Numbers (docs/design/mould-details.md):
//! `(key, English, Turkish)`; English only for now.

use crate::registry::icon::{Icon, Ink::*, Stroke};

#[rustfmt::skip]
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("make_mould_numbers", "Mould Numbers", ""),
    ("prompt_make_mould_numbers", "Choose what is asked for and type the values", ""),
    ("f_mn_kind", "Of", ""),
    ("mn_cooling", "Cooling holes", ""),
    ("mn_ejection", "Ejector pins", ""),
    ("mn_runner", "Runners", ""),
    ("f_mn_hole", "Diameter of the holes", ""),
    ("f_mn_pitch", "From hole to hole", ""),
    ("f_mn_depth", "From the wall to their middle", ""),
    ("f_mn_depth_help", "At least one and a half times the diameter, and the holes at least three times it apart: within that the formula was held against a computed temperature field.", ""),
    ("f_mn_heat", "Heat into the wall, W/mm2", ""),
    ("f_mn_heat_help", "The mean over the whole cycle: the heat of one shot over the area of the wall and the time of the cycle.", ""),
    ("f_mn_conductivity", "Conductivity of the mould, W/(mm K)", ""),
    ("f_mn_transfer", "Transfer into the water, W/(mm2 K)", ""),
    ("f_mn_transfer_help", "0: the wall of the hole is not compared with the water.", ""),
    ("f_mn_uneven", "Hottest over coldest place of the wall", ""),
    ("f_mn_mean", "Wall of the cavity over wall of the hole", ""),
    ("f_mn_water", "Wall of the hole over the water", ""),
    ("f_mn_core", "Diameter of the core", ""),
    ("f_mn_long", "Length on the core", ""),
    ("f_mn_wall", "Wall of the part", ""),
    ("f_mn_draft", "Draft of the core", ""),
    ("f_mn_shrink", "Shrinkage when it opens, %", ""),
    ("f_mn_shrink_help", "How much shorter the part would be if the core were not there, at the moment the mould opens. No usual value is proposed: it depends on the plastic and the cycle.", ""),
    ("f_mn_plastic", "Stiffness of the plastic then, MPa", ""),
    ("f_mn_plastic_help", "At the temperature the mould opens at; much less than when cold.", ""),
    ("f_mn_friction", "Friction at the start", ""),
    ("f_mn_pins", "Pins", ""),
    ("f_mn_pin", "Diameter of a pin", ""),
    ("f_mn_free", "Length free to bend", ""),
    ("f_mn_steel", "Stiffness of the pins, MPa", ""),
    ("f_mn_closed", "Closed at one end", ""),
    ("f_mn_closed_help", "The part is held along the core as well: by a bottom, or because the core is long.", ""),
    ("f_mn_sideways", "Poisson's ratio of the plastic", ""),
    ("f_mn_pressure", "Pressure on the core", ""),
    ("f_mn_force", "Force to push it off", ""),
    ("f_mn_free_from", "Falls off by itself from a draft of", ""),
    ("f_mn_under", "Pressure under each pin", ""),
    ("f_mn_under_help", "It must stay below what the plastic bears at that temperature, or the pins leave marks.", ""),
    ("f_mn_bears", "Force one pin may carry", ""),
    ("f_mn_bears_help", "A third of the force it would bend aside at.", ""),
    ("f_mn_taps", "Branches", ""),
    ("f_mn_flow", "Flow into each, mm3/s", ""),
    ("f_mn_main", "Radius of the main runner", ""),
    ("f_mn_stretch", "From branch to branch", ""),
    ("f_mn_tap", "Length of a branch", ""),
    ("f_mn_last", "Radius of the last branch", ""),
    ("f_mn_thickness", "Consistency of the melt, MPa s^n", ""),
    ("f_mn_thickness_help", "Shear stress = consistency x shear rate ^ n. For a melt that does not thin n is 1 and this is its viscosity in MPa s.", ""),
    ("f_mn_power", "Exponent n of the melt", ""),
    ("f_mn_radii", "Radii of the branches", ""),
    ("f_mn_radii_help", "In the order the melt comes to them, so that every gate gets the same flow at the same pressure. Check the result with a filling study: cooling in the runner is not in it.", ""),
    ("f_mn_needs", "Pressure from the first branch on", ""),
    ("f_mn_state", "Note", ""),
    ("mn_type_cooling", "Type the heat and the conductivity", ""),
    ("mn_no_cooling", "Outside of what the formula holds for: depth from 1.5 diameters, holes from 3 diameters apart", ""),
    ("mn_type_ejection", "Type the shrinkage, the stiffness of the plastic and the friction", ""),
    ("mn_no_ejection", "Outside of what the formula holds for: a wall up to a fifth of the core's radius", ""),
    ("mn_falls_off", "The draft is so large that the part falls off by itself", ""),
    ("mn_bends_aside", "The pins would bend aside: more of them, thicker or shorter ones", ""),
    ("mn_type_runner", "Type the consistency and the exponent of the melt", ""),
    ("mn_no_runner", "No radii come out: all values must be above 0 and the exponent at most 1", ""),
];

pub(super) const ICONS: &[Icon] = &[("make_mould_numbers", HOLES)];

/// A wall, and a row of holes under it.
const HOLES: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.06, 0.2), (0.94, 0.2), (0.94, 0.86), (0.06, 0.86)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.18, 0.5), (0.3, 0.5), (0.3, 0.62), (0.18, 0.62)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.44, 0.5), (0.56, 0.5), (0.56, 0.62), (0.44, 0.62)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.7, 0.5), (0.82, 0.5), (0.82, 0.62), (0.7, 0.62)],
    ),
];
