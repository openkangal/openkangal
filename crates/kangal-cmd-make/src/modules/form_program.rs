// SPDX-License-Identifier: AGPL-3.0-or-later
//! Form Program: its place in the ribbon, texts and icon (docs/design/
//! tool-paths-forms.md): `(key, English, Turkish)`; English only for now.

use crate::commands::form_program::FormProgram;
use crate::registry::icon::{Icon, Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign;

pub(super) fn register(r: &mut Registrar, group: &'static str) {
    r.command(
        Cmd::new("make_form_program")
            .on(PartDesign)
            .create(|_| Box::<FormProgram>::default())
            .order(1526),
    );
    r.item(group, 22, "make_form_program");
    r.help(crate::help::form_program::ENTRIES);
    r.icons(ICONS);
    r.strings(TEXT);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("make_form_program", "Form Program", ""),
    ("prompt_frm_face", "Select a flat face of the part: the one it lies on, or the one that looks up", ""),
    ("prompt_frm_away", "Select the faces the cutter keeps away from; a second click takes one out", ""),
    ("f_frm_lies", "The face", ""),
    ("f_frm_lies_help", "Which way the part is clamped. It is cut from above.", ""),
    ("frm_up", "Looks up", ""),
    ("frm_down", "Lies on the table", ""),
    ("f_frm_kind", "Way of cutting", ""),
    ("f_frm_kind_help", "By layers takes the bulk of the metal away. By lines and by height give the last cut: lines suit flat places, heights steep ones.", ""),
    ("frm_layers", "By layers, rough", ""),
    ("frm_lines", "By lines", ""),
    ("frm_height", "By height", ""),
    ("frm_corners", "Along inner corners", ""),
    ("f_frm_corners", "Ways to each side of a corner", ""),
    ("f_frm_corners_help", "One way runs in each corner where two faces meet hollow; so many lie beside it on both sides.", ""),
    ("err_frm_corners", "No inner corner is seen from above that this cutter stands in", ""),
    ("f_frm_corner", "Radius of its corners", ""),
    ("f_frm_corner_help", "Half the diameter is a ball, 0 a flat cutter.", ""),
    ("f_frm_left", "Left on the part", ""),
    ("f_frm_left_help", "On all sides, for a later cut. 0 for the last one.", ""),
    ("f_frm_rows", "Between rows, % of the diameter", ""),
    ("f_frm_rows_help", "The first row of a layer and every place between two walls cut over the full width: choose depth and feed for that.", ""),
    ("f_frm_by", "Lines lie", ""),
    ("frm_by_ridge", "As close as a ridge asks for", ""),
    ("frm_by_apart", "At a distance", ""),
    ("f_frm_ridge", "Height of the ridge", ""),
    ("f_frm_ridge_help", "What the rounded cutter leaves between two lines on a flat face. Lines keep it up to this slope, heights from it on. On a raised round of the radius R the ridge is higher by the share r / R.", ""),
    ("f_frm_slope", "Slope", ""),
    ("f_frm_split", "Only on this side of the slope", ""),
    ("f_frm_split_help", "Lines only where the part is flatter than that slope, heights only where it is steeper, both two steps farther so that they meet. Off: over the whole part.", ""),
    ("f_frm_apart", "Distance, seen from above or in height", ""),
    ("f_frm_before", "Only what a cutter left of the diameter", ""),
    ("f_frm_before_help", "A larger cutter that went over the whole part before, with the radius of its corners. Only places where it left more than told are cut now. 0: everywhere.", ""),
    ("f_frm_before_corner", "Radius of the corners of that one", ""),
    ("f_frm_least", "More than", ""),
    ("err_frm_before", "The cutter before must be larger than this one", ""),
    ("f_frm_compute", "Work out the path", ""),
    ("f_frm_angle", "Direction of the lines to X", ""),
    ("f_frm_one_way", "All lines in one direction", ""),
    ("f_frm_away", "Faces to keep away from", ""),
    ("f_frm_away_help", "The cutter comes no nearer to them than told.", ""),
    ("f_frm_away_by", "By", ""),
    ("f_frm_tolerance", "How exactly the form is followed", ""),
    ("f_frm_tolerance_help", "The way of the cutter is made of short straight pieces. Smaller: smoother, and a longer program.", ""),
    ("f_frm_beside", "Raw piece beside the part", ""),
    ("f_frm_lowest", "Not lower than, above the lowest place", ""),
    ("f_frm_lowest_help", "Beside the part the cutter goes down so far, and no farther: keep it above the table.", ""),
    ("f_frm_ramp", "Down into the metal on a ramp", ""),
    ("f_frm_holder", "Diameter of the holder", ""),
    ("f_frm_holder_help", "Of the widest thing above the cutter, and how far the cutter stands out of it. It is then looked at along the whole path. 0: not looked at.", ""),
    ("f_frm_sticks", "The cutter stands out by", ""),
    ("frm_file", "form", ""),
    ("frm_part", "Box of the part", ""),
    ("frm_apart_said", "{} from one way to the next", ""),
    ("frm_sticks_said", "The cutter must stand out of its holder by at least {}", ""),
    ("frm_air", "Neither the cutter nor a holder of the told size goes into the part. Not proved on a machine: run it in air first. Clamps are not known.", ""),
    ("frm_in", "The cutter would stand {} too low in the part, near X {}, Y {}", ""),
    ("frm_holder_in", "The holder would stand {} too low in the part, near X {}, Y {}: let the cutter stand out farther", ""),
    ("f_tab_on", "On a table that turns and tilts", ""),
    ("f_tab_on_help", "The part stands on a plate that turns about Z (C) on a cradle that tilts about X (A). The program begins with the spindle up and the table turned so that the side looks at the tool.", ""),
    ("f_tab_other", "The other way of two", ""),
    ("f_tab_other_help", "A side looks at the tool with the table tilted to one side or, turned by half, to the other. Usually the shorter turn is taken.", ""),
    ("f_tab_plate_x", "Middle of the plate, X", ""),
    ("f_tab_plate_y", "Middle of the plate, Y", ""),
    ("f_tab_tilt_y", "Tilting axis, Y", ""),
    ("f_tab_tilt_z", "Tilting axis, Z", ""),
    ("f_tab_plate_help", "Of your machine, in its own coordinates, with the table at A 0 and C 0.", ""),
    ("f_tab_part_x", "Origin of the part, X", ""),
    ("f_tab_part_y", "Origin of the part, Y", ""),
    ("f_tab_part_z", "Origin of the part, Z", ""),
    ("f_tab_part_turn", "Part turned on the plate by", ""),
    ("f_tab_part_help", "Where the origin of the part stands in the coordinates of the machine, with the table at A 0 and C 0 and the Z axis of the part upright.", ""),
    ("f_tab_from", "It tilts from", ""),
    ("f_tab_to", "It tilts to", ""),
    ("f_tab_travel_help", "How far A goes on your machine.", ""),
    ("tab_said", "Table: A {}, C {}. Set the zero of this program to X {}, Y {}, Z {} of the machine. Turning, the part needs {} of room round the tilting axis; clamps and machine are not looked at", ""),
    ("err_tab_travel", "The table does not tilt so far for this side", ""),
    ("err_frm_face", "Select a flat face of the part first", ""),
    ("err_frm_away", "A face to keep away from is no longer on this part: clear the box and select them again", ""),
    ("err_frm_round", "A flat cutter leaves steps, no ridge: tell a radius of its corners, or the distance", ""),
    ("err_frm_compute", "Work out the path first", ""),
];

const ICONS: &[Icon] = &[("make_form_program", FORM)];

/// A ball on a wavy part, and the lines it leaves.
const FORM: &[Stroke] = &[
    Stroke::Line(
        Accent,
        &[
            (0.42, 0.06),
            (0.42, 0.32),
            (0.45, 0.4),
            (0.52, 0.43),
            (0.59, 0.4),
            (0.62, 0.32),
            (0.62, 0.06),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.06, 0.94),
            (0.06, 0.62),
            (0.2, 0.52),
            (0.34, 0.5),
            (0.52, 0.45),
            (0.7, 0.56),
            (0.94, 0.7),
            (0.94, 0.94),
            (0.06, 0.94),
        ],
    ),
    Stroke::Line(Accent, &[(0.2, 0.68), (0.5, 0.62), (0.8, 0.78)]),
];
