// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `part_bodies` that drills a mould and makes its pins
//! (docs/design/mould-details.md).

use crate::commands::MouldHolesCommand;
use crate::registry::{Cmd, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("mould_holes")
            .on(PD)
            .create(|_| Box::<MouldHolesCommand>::default())
            .order(997),
    );
    r.item("tb_bodies", 72, "mould_holes");
    r.feature(FeatureHooks {
        kind: "MouldHoles",
        command: Some("mould_holes"),
        tree_icon: "mould_holes",
    });
    r.help(crate::help::mould_holes::ENTRIES);
    r.strings(TEXT);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("mould_holes", "Mould Holes", ""),
    ("mould_holes_title", "Mould Holes", ""),
    ("prompt_mould_holes", "Select straight lines, edges or a sketch of lines for the water", ""),
    ("prompt_mh_points", "Select points or a sketch of points for the pins", ""),
    ("prompt_mh_pull", "Select the direction the pins push along: a line, an edge, an axis or a plane", ""),
    ("prompt_mh_of", "Select the Mould Holes the pins are for, in the tree", ""),
    ("f_mh_makes", "Makes", ""),
    ("mh_water", "Holes for water", ""),
    ("mh_pins", "Holes for ejector pins", ""),
    ("mh_pin_bodies", "The pins for such holes", ""),
    ("f_mh_places", "Lines", ""),
    ("f_mh_points", "Points", ""),
    ("f_mh_pull", "Pins push along (z if empty)", ""),
    ("f_mh_flip", "The other way", ""),
    ("f_mh_of", "Holes", ""),
    ("f_mh_diameter", "Diameter", ""),
    ("f_mh_from", "Drilled from", ""),
    ("mh_from_start", "Where the line starts", ""),
    ("mh_from_end", "Where it ends", ""),
    ("mh_from_both", "Both ends", ""),
    ("mh_drawn", "As drawn", ""),
    ("f_mh_from_help", "That end is carried on to the outside of the body. An end that meets another line runs on by a quarter of the diameter, as a drill does.", ""),
    ("f_mh_wall", "Least wall to the part", ""),
    ("f_mh_wall_help", "Between the hole and every face that is not the wall of a hole. One and a half diameters are proposed; your shop may want others. Less is told, the holes are made all the same.", ""),
    ("f_mh_apart", "Least wall to other holes", ""),
    ("f_mh_apart_help", "Half a diameter is proposed. Beside pins it holds for every face. Lines that meet are meant to.", ""),
    ("f_mh_play", "Hole larger than the pin by", ""),
    ("f_mh_guided", "Fits the pin over", ""),
    ("f_mh_guided_help", "Measured from the face of the part. Behind it the hole is wider, so that the pin runs freely. 0: it fits all through.", ""),
    ("f_mh_relief", "Wider behind by", ""),
    ("f_mh_behind", "Stands out at the back", ""),
    ("f_mh_foot_diameter", "Diameter of the foot", ""),
    ("f_mh_foot_height", "Height of the foot", ""),
    ("f_mh_flat", "Flat side against turning", ""),
    ("f_mh_flat_help", "A pin whose head is cut to a leaning face must not turn, or its edge stands out of the face.", ""),
    ("f_mh_to_face", "Thinnest wall to the part", ""),
    ("f_mh_to_hole", "Thinnest wall to a hole", ""),
    ("f_mh_circuit", "Ways of the water", ""),
    ("f_mh_circuit_help", "Lines that meet are one circuit. It needs one opening in and one out; plug the others.", ""),
    ("mh_circuit", "{} not joined to one another", ""),
    ("mh_rounds", "; {} times the water can take a shorter way", ""),
    ("f_mh_lengths", "Lengths of the pins", ""),
    ("f_mh_state", "Note", ""),
    ("err_mh_no_line", "Select at least one straight line", ""),
    ("err_mh_not_straight", "A drill goes straight: this curve does not", ""),
    ("err_mh_short", "This line is too short", ""),
    ("err_mh_no_way", "No way to the outside was found from the end of this line", ""),
    ("err_mh_no_point", "Select at least one point", ""),
    ("err_mh_beside", "A pin at this point does not go through the body", ""),
    ("err_mh_no_holes", "Select Mould Holes for ejector pins", ""),
    ("err_mh_unclear", "The walls beside the holes cannot be measured on this body", ""),
    ("err_mh_values", "The diameter must be above 0, the other values not below it", ""),
    ("err_mh_pin_pieces", "A pin would fall apart: another hole or an opening crosses its way", ""),
    ("err_mh_foot", "The foot must be wider than the pin", ""),
    ("warn_mh_breaks", "These holes break through the part more often than in and out", ""),
    ("warn_mh_close", "The wall is thinner than asked for", ""),
    ("warn_mh_turns", "The heads of these pins lean, but nothing keeps them from turning", ""),
];
