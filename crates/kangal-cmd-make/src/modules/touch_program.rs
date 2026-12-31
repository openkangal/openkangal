// SPDX-License-Identifier: AGPL-3.0-or-later
//! Touch Program: its place in the ribbon, texts and icon (docs/design/
//! touch-program.md): `(key, English, Turkish)`; English only for now.

use crate::commands::touch_program::TouchProgram;
use crate::registry::icon::{Icon, Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign;

pub(super) fn register(r: &mut Registrar, group: &'static str) {
    r.command(
        Cmd::new("make_touch_program")
            .on(PartDesign)
            .create(|_| Box::<TouchProgram>::default())
            .order(1529),
    );
    r.item(group, 34, "make_touch_program");
    r.help(crate::help::touch_program::ENTRIES);
    r.icons(ICONS);
    r.strings(TEXT);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("make_touch_program", "Touch Program", ""),
    ("prompt_tou", "Say what the ball touches and where it is in your program", ""),
    ("f_tou_kind", "What is touched", ""),
    ("tou_hole", "A round hole, from inside", ""),
    ("tou_edge", "An edge", ""),
    ("tou_corner", "An outer corner", ""),
    ("f_tou_side", "Side of the part", ""),
    ("tou_left", "Left: the ball goes along +X", ""),
    ("tou_right", "Right: the ball goes along -X", ""),
    ("tou_front", "Front: the ball goes along +Y", ""),
    ("tou_back", "Back: the ball goes along -Y", ""),
    ("f_tou_corner", "Corner", ""),
    ("tou_front_left", "Front left", ""),
    ("tou_front_right", "Front right", ""),
    ("tou_back_left", "Back left", ""),
    ("tou_back_right", "Back right", ""),
    ("f_tou_x", "X in your program", ""),
    ("f_tou_y", "Y in your program", ""),
    ("f_tou_place_help", "Where the middle of the hole, the edge or the corner is in the program that comes after. 0 when the zero is there.", ""),
    ("f_tou_ball", "Diameter of the ball", ""),
    ("f_tou_ball_help", "Measured in your spindle: half its error goes into an edge, all of it into the size of a hole.", ""),
    ("f_tou_reach", "Looks for the metal over", ""),
    ("f_tou_reach_help", "When the ball meets nothing on this way, the control stops with an error.", ""),
    ("f_tou_back", "Back before the slow touch", ""),
    ("f_tou_beside", "Starts beside the edges, about", ""),
    ("f_tou_beside_help", "So far outside of both edges you set the ball by hand. It goes round the corner at this distance.", ""),
    ("f_tou_inside", "Touches this far from the corner", ""),
    ("f_tou_quick", "First touch, mm/min", ""),
    ("f_tou_slow", "Second touch, mm/min", ""),
    ("f_tou_set", "Set the zero", ""),
    ("f_tou_set_help", "Off: it is only measured, for example after the cut; the zero stays as it is.", ""),
    ("f_tou_said", "Before you start", ""),
    ("tou_start_hole", "Set the ball by hand about in the middle of the hole, lower than its edge. It touches four times. Its diameter is in parameter #105 afterwards.", ""),
    ("tou_start_edge", "Set the ball by hand beside the edge, lower than the top. The place of the edge, told from the zero there was, is in parameter #105 afterwards.", ""),
    ("tou_start_corner", "Set the ball by hand outside of the corner, beside both edges and lower than the top, with nothing in its way round it. The place of the corner, told from the zero there was, is in #105 and #106 afterwards.", ""),
    ("tou_sets", "X and Y of the zero are set by what was touched, for an edge only the one across it. Z is not: set it as you do now.", ""),
    ("tou_only", "Nothing is set.", ""),
    ("tou_control", "Only for a control that reads RS274 with G38.2, numbered parameters and G10 L20; another one refuses these words or does something else. Not proved on a machine: try it with a hand on the stop.", ""),
    ("tou_file", "touch", ""),
    ("err_tou_sizes", "The sizes do not fit: the ball must be free of both edges where it starts and touches, and look farther than it goes back", ""),
];

const ICONS: &[Icon] = &[("make_touch_program", TOUCH)];

/// A ball on a stem that touches a wall.
const TOUCH: &[Stroke] = &[
    Stroke::Line(Accent, &[(0.36, 0.06), (0.36, 0.5)]),
    Stroke::Closed(
        Accent,
        &[
            (0.36, 0.5),
            (0.5, 0.56),
            (0.56, 0.7),
            (0.5, 0.84),
            (0.36, 0.9),
            (0.22, 0.84),
            (0.16, 0.7),
            (0.22, 0.56),
        ],
    ),
    Stroke::Closed(
        Plain,
        &[(0.56, 0.4), (0.94, 0.4), (0.94, 0.94), (0.56, 0.94)],
    ),
];
