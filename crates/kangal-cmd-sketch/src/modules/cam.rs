// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `cam`: Cam from a Lift, beside Curve from Formulas.

use crate::commands::cam::Cam;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Sketcher as SK;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("sketch_cam")
            .on(SK)
            .create(|_| Box::new(Cam::default()))
            .order(1064),
    );
    r.item("tb_profile", 172, "sketch_cam");
    r.help(crate::help::cam::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, second language)`.
const TEXT: &[(&str, &str, &str)] = &[
    ("sketch_cam", "Cam from a Lift", ""),
    ("sketch_cam_title", "Cam from a Lift", ""),
    (
        "prompt_sketch_cam",
        "Type or paste how far the follower is lifted over a turn of the cam; click where its axis is",
        "",
    ),
    ("f_cam_table", "Lift over a turn", ""),
    ("cam_col_angle", "Angle", ""),
    ("cam_col_lift", "Lift", ""),
    ("f_cam_add", "Add Row", ""),
    ("f_cam_remove", "Remove Row", ""),
    ("f_cam_way", "Between the rows", ""),
    ("f_cam_base", "Base radius", ""),
    ("f_cam_follower", "Follower", ""),
    ("cam_roller", "Roller", ""),
    ("cam_flat", "Flat plate", ""),
    ("f_cam_roller", "Radius of the roller", ""),
    ("f_cam_beside", "Its way beside the axis", ""),
    ("f_cam_other_way", "Cam turns clockwise", ""),
    ("f_cam_h", "Axis H", ""),
    ("f_cam_v", "Axis V", ""),
    ("f_cam_angle", "Turned by", ""),
    ("f_cam_tolerance", "Allowed error", ""),
    ("f_cam_kept", "Keep the table: the curve follows it", ""),
    ("f_cam_rigid", "Hold its shape", ""),
    ("f_cam_note", "Cam", ""),
    ("cam_sharpest", "Least radius {}.", ""),
    (
        "cam_reach",
        "The plate has to reach {} to each side.",
        "",
    ),
    ("cam_leans", "The push leans by up to {}\u{b0}.", ""),
    (
        "cam_binds",
        "That is much: above about 30\u{b0} a follower may bind in its guide. A larger base radius or a slower lift helps.",
        "",
    ),
    (
        "cam_beyond",
        "Between the rows the lift goes up to {} beyond them.",
        "",
    ),
    ("err_cam_table", "The table needs two rows at least", ""),
    ("err_cam_order", "Two rows of the table have the same angle", ""),
    ("err_cam_turn", "The table goes over more than one turn", ""),
    (
        "err_cam_ends",
        "After a whole turn the lift must be that of the beginning",
        "",
    ),
    (
        "err_cam_smooth",
        "Without a jerk the table needs three rows at least",
        "",
    ),
    (
        "err_cam_size",
        "The base radius and the roller must be greater than 0, and the way of the roller must pass over the cam",
        "",
    ),
    (
        "err_cam_sharp",
        "With this base radius the cam would come to a point and lose lift: make it larger",
        "",
    ),
    (
        "err_cam_roller",
        "The roller is too large for the bend of the cam and would lose lift: make it smaller or the base radius larger",
        "",
    ),
];
