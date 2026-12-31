// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: programs over free forms (docs/design/tool-paths-forms.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "make_form_program",
    summary: en("Writes a program that mills a part of any form from above with three axes: rough by layers, then finished by lines or by height."),
    when: en("For moulds, housings and other parts with curved or slanted faces that lie on a flat one."),
    steps: &[
        en("Select a flat face, and say whether the part lies on it or it looks up."),
        en("Take By layers with a large cutter first and leave some metal."),
        en("Press Work out the path, look at the picture and at what is said, and write the program."),
        en("Then finish with a ball: By lines where the part is flat, By height where it is steep. Leave nothing now."),
        en("Run each program in air above the part first."),
    ],
    inputs: &[
        en("Along inner corners: a rounded cutter runs once where two faces meet hollow, with ways beside it when told."),
        en("Radius of its corners: half the diameter is a ball, 0 a flat cutter."),
        en("Height of the ridge: what a ball leaves between two lines on a flat place, up to the slope told (for heights: from that slope on). On a raised round the ridge is a little higher, in a hollow lower."),
        en("Only on this side of the slope: lines leave out what is steeper, heights what is flatter, so that the two programs share the part."),
        en("Faces to keep away from: the cutter stays so far from them. A second click takes a face out."),
        en("Only what a cutter left (under More): the diameter and corners of the larger one before; the way then keeps to narrow places it could not reach."),
        en("On a table that turns and tilts (under More): every side of a part in one clamping, each side a program with a zero of its own. The window tells the angles and where that zero is on your machine."),
        en("Under More: the direction of the lines, the lowest place, the raw piece, how exactly the form is followed, the holder of the tool, and the words your control wants."),
    ],
    creates: en("A program file; the document does not change. Each way of cutting is a program of its own."),
    shortcuts: NONE,
    tips: en("Only what is seen from above is cut: below an overhang metal stays. Every program is looked at against the part, with the holder when its size is told, and read back before it is saved; nothing is saved when something would go into the part. The rows of a layer cut at full width in places: choose depth and feed for that. Clamps are not known."),
    dev: Dev {
        code: "commands::form_program::FormProgram, commands::{form_path, lying, program}, kangal_paths::form",
        files: &[
            "crates/kangal-cmd-make/src/commands/form_program.rs",
            "crates/kangal-cmd-make/src/commands/form_path.rs",
            "crates/kangal-cmd-make/src/commands/lying.rs",
            "crates/kangal-cmd-make/src/commands/turned_table.rs",
            "crates/kangal-paths/src/sides.rs",
            "crates/kangal-paths/src/form/skin.rs",
            "crates/kangal-paths/src/form/rough.rs",
            "crates/kangal-paths/src/form/finish.rs",
            "crates/kangal-paths/src/form/check.rs",
            "crates/kangal-paths/src/form/holder.rs",
        ],
        events: "run; click (SelFilter::Face); set_field f_frm_corners (Integer), f_frm_lies / f_frm_kind / f_frm_by / f_tpa_zero (Choice), f_mil_cutter / f_frm_corner / f_mil_feed / f_frm_left / f_mil_deep / f_frm_ridge / f_frm_apart / f_frm_before / f_frm_before_corner / f_frm_least / f_frm_away_by / f_frm_lowest / f_mil_raw / f_frm_beside / f_frm_tolerance / f_frm_holder / f_frm_sticks (Length), f_frm_slope / f_frm_angle / f_mil_angle (Angle), f_tpa_speed / f_frm_rows / f_mil_down (Number), f_frm_one_way / f_frm_split / f_frm_ramp / f_mil_climb (Bool), f_tab_on / f_tab_other (Bool), f_tab_plate_x / _y, f_tab_tilt_y / _z, f_tab_part_x / _y / _z (Length), f_tab_part_turn / f_tab_from / f_tab_to (Angle), f_frm_away (Slot, takes the clicks); press f_frm_compute works the path out, f_tpa_write -> FileRequest::Export (nc); ok keeps the settings / cancel",
        data: "none",
        kernel: "tessellate_within, extents::along",
        tests: &[
            "crates/kangal-commands/tests/making/session_form_program_tests.rs::a_slanted_part_is_roughed_and_finished",
            "crates/kangal-paths/src/form/tests.rs::a_ball_that_rests_touches_and_does_not_go_in",
            "crates/kangal-paths/src/sides.rs::five_sides_of_a_block",
            "crates/kangal-paths/src/form/tests.rs::what_stays_after_layers_is_less_than_one_of_them",
        ],
        notes: &["docs/design/tool-paths-forms.md"],
    },
}];
