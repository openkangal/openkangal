// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `freeform`: the first free-form surface tools
//! (docs/design/freeform-core.md) on the FREEFORM tab of the Part Design
//! ribbon: Rebuild, Match Surface and Match Curve (group Surfaces) and
//! Control Points (group Control).

use crate::commands::{FfTool, FreeformCommand};
use crate::registry::{Cmd, FeatureHooks, Group, Place, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.share_group(PD, "tab_freeform", "tb_sketcher", 10);
    r.group(Group {
        name: "tb_ff_surfaces",
        place: Place::Ribbon(PD, "tab_freeform"),
        order: 210,
        large: &[],
        small: &[],
    });
    r.group(Group {
        name: "tb_ff_control",
        place: Place::Ribbon(PD, "tab_freeform"),
        order: 220,
        large: &[],
        small: &[],
    });
    r.help(crate::help::freeform::ENTRIES);
    r.strings(TEXT);
    r.command(
        Cmd::new("ff_rebuild")
            .on(PD)
            .create(|_| Box::new(FreeformCommand::new(FfTool::Rebuild)))
            .order(1010),
    );
    r.item("tb_ff_surfaces", 10, "ff_rebuild");
    r.feature(FeatureHooks {
        kind: "Rebuild",
        command: Some("ff_rebuild"),
        tree_icon: "ff_rebuild",
    });
    r.command(
        Cmd::new("ff_match_surface")
            .on(PD)
            .create(|_| Box::new(FreeformCommand::new(FfTool::MatchSurface)))
            .order(1011),
    );
    r.item("tb_ff_surfaces", 20, "ff_match_surface");
    r.feature(FeatureHooks {
        kind: "MatchSurface",
        command: Some("ff_match_surface"),
        tree_icon: "ff_match_surface",
    });
    r.command(
        Cmd::new("ff_match_curve")
            .on(PD)
            .create(|_| Box::new(FreeformCommand::new(FfTool::MatchCurve)))
            .order(1012),
    );
    r.item("tb_ff_surfaces", 30, "ff_match_curve");
    r.feature(FeatureHooks {
        kind: "MatchCurve",
        command: Some("ff_match_curve"),
        tree_icon: "ff_match_curve",
    });
    r.command(
        Cmd::new("ff_control_points")
            .on(PD)
            .create(|_| Box::new(FreeformCommand::new(FfTool::ControlPoints)))
            .order(1013),
    );
    r.item("tb_ff_control", 10, "ff_control_points");
    r.feature(FeatureHooks {
        kind: "ControlPoints",
        command: Some("ff_control_points"),
        tree_icon: "ff_control_points",
    });
}

/// `(key, English, Turkish)`: the UI is English only for now, so both
/// columns hold the English text.
const TEXT: &[(&str, &str, &str)] = &[
    ("tab_freeform", "FREEFORM", "FREEFORM"),
    ("tb_ff_surfaces", "SURFACES", "SURFACES"),
    ("tb_ff_control", "CONTROL", "CONTROL"),
    // The commands and their dialogs.
    ("ff_rebuild", "Rebuild", "Rebuild"),
    ("ff_rebuild_title", "Rebuild Definition", "Rebuild Definition"),
    ("ff_control_points", "Control Points", "Control Points"),
    ("ff_control_points_title", "Control Points", "Control Points"),
    ("ff_match_curve", "Match Curve", "Match Curve"),
    ("ff_match_curve_title", "Match Curve", "Match Curve"),
    ("ff_match_surface", "Match Surface", "Match Surface"),
    ("ff_match_surface_title", "Match Surface", "Match Surface"),
    // Prompts.
    (
        "prompt_ff_element",
        "Select a curve, a surface or a face to rebuild; then OK",
        "Select a curve, a surface or a face to rebuild; then OK",
    ),
    (
        "prompt_ff_cp_element",
        "Select a curve or an untrimmed surface",
        "Select a curve or an untrimmed surface",
    ),
    (
        "prompt_ff_cp_point",
        "Click a control point; set the move; Apply or OK",
        "Click a control point; set the move; Apply or OK",
    ),
    (
        "prompt_ff_curve",
        "Select the curve to change",
        "Select the curve to change",
    ),
    (
        "prompt_ff_target_curve",
        "Select the curve to meet; then OK",
        "Select the curve to meet; then OK",
    ),
    (
        "prompt_ff_at",
        "Select a point to meet the target near it instead of at its end, or press OK",
        "Select a point to meet the target near it instead of at its end, or press OK",
    ),
    (
        "prompt_ff_edge",
        "Select the boundary edge of the surface to change",
        "Select the boundary edge of the surface to change",
    ),
    (
        "prompt_ff_target_edge",
        "Select the boundary edge to meet; then OK",
        "Select the boundary edge to meet; then OK",
    ),
    // Rows.
    ("f_ff_element", "Element", "Element"),
    ("f_ff_curve", "Curve", "Curve"),
    ("f_ff_edge", "Edge", "Edge"),
    ("f_ff_target", "Target", "Target"),
    ("f_ff_at", "At point (optional)", "At point (optional)"),
    ("f_ff_other_way", "Other way", "Other way"),
    (
        "f_ff_edge2",
        "Second edge (optional)",
        "Second edge (optional)",
    ),
    (
        "f_ff_target2",
        "Second target (optional)",
        "Second target (optional)",
    ),
    (
        "prompt_ff_edge2",
        "Select another edge of the same surface to match too, or press OK",
        "Select another edge of the same surface to match too, or press OK",
    ),
    (
        "err_ff_match_second",
        "Every further edge must be another side of the same surface",
        "Every further edge must be another side of the same surface",
    ),
    (
        "err_ff_match_half",
        "Give both a further edge and its target, or neither",
        "Give both a further edge and its target, or neither",
    ),
    (
        "f_ff_edge3",
        "Third edge (optional)",
        "Third edge (optional)",
    ),
    (
        "f_ff_target3",
        "Third target (optional)",
        "Third target (optional)",
    ),
    (
        "f_ff_edge4",
        "Fourth edge (optional)",
        "Fourth edge (optional)",
    ),
    (
        "f_ff_target4",
        "Fourth target (optional)",
        "Fourth target (optional)",
    ),
    (
        "f_ff_order2",
        "Continuity of the second",
        "Continuity of the second",
    ),
    (
        "f_ff_order3",
        "Continuity of the third",
        "Continuity of the third",
    ),
    (
        "f_ff_order4",
        "Continuity of the fourth",
        "Continuity of the fourth",
    ),
    (
        "opt_ff_as_first",
        "As the first",
        "As the first",
    ),
    (
        "f_ff_both",
        "Both surfaces change",
        "Both surfaces change",
    ),
    (
        "f_ff_match_tension",
        "Tension",
        "Tension",
    ),
    (
        "f_ff_match_depth",
        "Rows that move (0: all)",
        "Rows that move (0: all)",
    ),
    (
        "f_ff_used_part",
        "Only the part inside the outline",
        "Only the part inside the outline",
    ),
    (
        "f_ff_cp_net_now",
        "Net (degree)",
        "Net (degree)",
    ),
    (
        "f_ff_cp_add_u",
        "Add Row U",
        "Add Row U",
    ),
    (
        "f_ff_cp_add_v",
        "Add Row V",
        "Add Row V",
    ),
    (
        "f_ff_cp_raise_u",
        "Raise Degree U",
        "Raise Degree U",
    ),
    (
        "f_ff_cp_raise_v",
        "Raise Degree V",
        "Raise Degree V",
    ),
    (
        "f_ff_cp_add_back",
        "Take Back Rows",
        "Take Back Rows",
    ),
    (
        "err_ff_match_rate",
        "G3 is made for one side or two whole ones by one order only: choose G2, or leave out tension, depth and further sides",
        "G3 is made for one side or two whole ones by one order only: choose G2, or leave out tension, depth and further sides",
    ),
    (
        "err_ff_match_tension",
        "The tension must be between 0.3 and 3",
        "The tension must be between 0.3 and 3",
    ),
    (
        "err_ff_match_both",
        "Both surfaces change at one side only, and it must be a whole side of two untrimmed faces",
        "Both surfaces change at one side only, and it must be a whole side of two untrimmed faces",
    ),
    (
        "err_ff_part_of_side",
        "The edge is only a piece of a side of the outline: a trimmed face is matched along whole sides between its four corners",
        "The edge is only a piece of a side of the outline: a trimmed face is matched along whole sides between its four corners",
    ),
    (
        "err_ff_used_part",
        "The part of the face inside its outline has not four sides: cut it so that it has four corners, or rebuild the whole surface",
        "The part of the face inside its outline has not four sides: cut it so that it has four corners, or rebuild the whole surface",
    ),
    (
        "warn_ff_match_corner",
        "Two sides ask for different tangent planes at their corner; no surface can meet both there",
        "Two sides ask for different tangent planes at their corner; no surface can meet both there",
    ),
    (
        "warn_ff_match_part",
        "Made of the used part of a trimmed face, which was refitted within",
        "Made of the used part of a trimmed face, which was refitted within",
    ),
    ("f_ff_count_u", "Control points U", "Control points U"),
    ("f_ff_count_v", "Control points V", "Control points V"),
    ("f_ff_degree_u", "Degree U", "Degree U"),
    ("f_ff_degree_v", "Degree V", "Degree V"),
    ("f_ff_pin_start", "Start constraint", "Start constraint"),
    ("f_ff_pin_end", "End constraint", "End constraint"),
    ("f_ff_pin_boundary", "Keep boundary", "Keep boundary"),
    ("f_ff_deviation", "Max deviation", "Max deviation"),
    ("f_ff_cp_mode", "Move", "Move"),
    ("f_ff_cp_law", "Law", "Law"),
    ("f_ff_cp_radius", "Reach (points)", "Reach (points)"),
    ("f_ff_cp_i", "Point U", "Point U"),
    ("f_ff_cp_j", "Point V", "Point V"),
    (
        "prompt_ff_half",
        "Select the plane this half ends on; its image on the other side is shown",
        "Select the plane this half ends on; its image on the other side is shown",
    ),
    (
        "f_ff_half",
        "Half ends on (optional)",
        "Half ends on (optional)",
    ),
    (
        "f_ff_half_smooth",
        "Smooth at the middle",
        "Smooth at the middle",
    ),
    (
        "f_ff_cp_pick",
        "A click takes",
        "A click takes",
    ),
    (
        "f_ff_cp_alike",
        "Same reach along V",
        "Same reach along V",
    ),
    (
        "f_ff_cp_law_v",
        "Law along V",
        "Law along V",
    ),
    (
        "f_ff_cp_radius_v",
        "Reach along V (points)",
        "Reach along V (points)",
    ),
    (
        "f_ff_cp_angle",
        "Angle",
        "Angle",
    ),
    (
        "f_ff_cp_about",
        "About",
        "About",
    ),
    (
        "f_ff_cp_factor_x",
        "Factor X",
        "Factor X",
    ),
    (
        "f_ff_cp_factor_y",
        "Factor Y",
        "Factor Y",
    ),
    (
        "f_ff_cp_factor_z",
        "Factor Z",
        "Factor Z",
    ),
    (
        "f_ff_cp_rounds",
        "Strength",
        "Strength",
    ),
    (
        "f_ff_cp_held_u0",
        "Rows held at U start",
        "Rows held at U start",
    ),
    (
        "f_ff_cp_held_u1",
        "Rows held at U end",
        "Rows held at U end",
    ),
    (
        "f_ff_cp_held_v0",
        "Rows held at V start",
        "Rows held at V start",
    ),
    (
        "f_ff_cp_held_v1",
        "Rows held at V end",
        "Rows held at V end",
    ),
    (
        "f_ff_cp_step",
        "Step of the arrow keys",
        "Step of the arrow keys",
    ),
    (
        "f_ff_cp_show_moved",
        "Show how far it moved",
        "Show how far it moved",
    ),
    (
        "f_ff_cp_net_move",
        "Largest move of a point",
        "Largest move of a point",
    ),
    (
        "f_ff_cp_out",
        "Furthest out",
        "Furthest out",
    ),
    (
        "f_ff_cp_in",
        "Furthest in",
        "Furthest in",
    ),
    (
        "f_ff_cp_joints",
        "Joints",
        "Joints",
    ),
    (
        "f_ff_cp_hold",
        "Hold the joints",
        "Hold the joints",
    ),
    (
        "opt_ff_take_one",
        "The point alone",
        "The point alone",
    ),
    (
        "opt_ff_take_more",
        "One more point",
        "One more point",
    ),
    (
        "opt_ff_take_row_u",
        "The row along U",
        "The row along U",
    ),
    (
        "opt_ff_take_row_v",
        "The row along V",
        "The row along V",
    ),
    (
        "opt_ff_take_box",
        "All up to it",
        "All up to it",
    ),
    (
        "opt_ff_mode_turn",
        "Turn",
        "Turn",
    ),
    (
        "opt_ff_mode_scale",
        "Scale",
        "Scale",
    ),
    (
        "opt_ff_mode_flatten",
        "Lay on a mean plane",
        "Lay on a mean plane",
    ),
    (
        "opt_ff_mode_smooth",
        "Smooth",
        "Smooth",
    ),
    (
        "opt_ff_mode_between",
        "Lay between the points around",
        "Lay between the points around",
    ),
    (
        "opt_ff_about_normal",
        "Normal at the middle",
        "Normal at the middle",
    ),
    (
        "opt_ff_about_x",
        "X",
        "X",
    ),
    (
        "opt_ff_about_y",
        "Y",
        "Y",
    ),
    (
        "opt_ff_about_z",
        "Z",
        "Z",
    ),
    (
        "ff_side_u0",
        "U start",
        "U start",
    ),
    (
        "ff_side_u1",
        "U end",
        "U end",
    ),
    (
        "ff_side_v0",
        "V start",
        "V start",
    ),
    (
        "ff_side_v1",
        "V end",
        "V end",
    ),
    (
        "ff_joint_met",
        "met",
        "met",
    ),
    (
        "ff_joint_tangent",
        "tangent",
        "tangent",
    ),
    (
        "ff_joint_bend",
        "curvature continuous",
        "curvature continuous",
    ),
    (
        "ff_joints_kept",
        "All joints are as they were.",
        "All joints are as they were.",
    ),
    (
        "ff_joint_lost",
        "{side} was {level} to {name} ({was}), now {now}: hold {rows} rows.",
        "{side} was {level} to {name} ({was}), now {now}: hold {rows} rows.",
    ),
    (
        "err_ff_cp_held",
        "Every point picked lies on a held row: hold fewer rows or pick others",
        "Every point picked lies on a held row: hold fewer rows or pick others",
    ),
    (
        "err_ff_cp_flat_few",
        "Pick at least three points that do not lie on one line",
        "Pick at least three points that do not lie on one line",
    ),
    (
        "err_ff_cp_flat_unclear",
        "The points picked have no clear mean plane",
        "The points picked have no clear mean plane",
    ),
    (
        "err_ff_cp_between",
        "There must be a row of points on every side of those picked",
        "There must be a row of points on every side of those picked",
    ),
    (
        "err_ff_cp_no_axis",
        "There is no normal at the middle of the points picked: choose X, Y or Z",
        "There is no normal at the middle of the points picked: choose X, Y or Z",
    ),
    (
        "err_ff_half_border",
        "No border of the net runs along the plane",
        "No border of the net runs along the plane",
    ),
    (
        "err_ff_half_fold",
        "The half folds over the plane: the row beside its border must lie on one side of it",
        "The half folds over the plane: the row beside its border must lie on one side of it",
    ),
    ("f_ff_cp_distance", "Distance", "Distance"),
    ("f_ff_cp_x", "X", "X"),
    ("f_ff_cp_y", "Y", "Y"),
    ("f_ff_cp_z", "Z", "Z"),
    ("f_ff_cp_edits", "Edits", "Edits"),
    ("f_ff_cp_new", "New Edit", "New Edit"),
    ("f_ff_cp_remove", "Remove Edit", "Remove Edit"),
    ("f_ff_cp_apply", "Apply", "Apply"),
    ("f_ff_end", "End", "End"),
    ("f_ff_order", "Continuity", "Continuity"),
    ("f_ff_keep_other", "Keep other end", "Keep other end"),
    ("f_ff_keep_opposite", "Keep opposite edge", "Keep opposite edge"),
    ("f_ff_project_ends", "Project ends", "Project ends"),
    ("f_ff_gap", "Gap (G0)", "Gap (G0)"),
    ("f_ff_angle", "Angle (G1)", "Angle (G1)"),
    ("f_ff_curvature", "Curvature (G2)", "Curvature (G2)"),
    ("f_ff_rate", "Change of curvature (G3)", "Change of curvature (G3)"),
    ("f_ff_check", "Connect check", "Connect check"),
    ("f_ff_state", "Note", "Note"),
    // Options.
    ("opt_ff_pin_free", "Free", "Free"),
    ("opt_ff_pin_position", "Point", "Point"),
    ("opt_ff_pin_tangent", "Tangent", "Tangent"),
    ("opt_ff_pin_curvature", "Curvature", "Curvature"),
    ("opt_ff_g0", "G0 Point", "G0 Point"),
    ("opt_ff_g1", "G1 Tangent", "G1 Tangent"),
    ("opt_ff_g2", "G2 Curvature", "G2 Curvature"),
    ("opt_ff_g3", "G3", "G3"),
    ("opt_ff_end_start", "Start", "Start"),
    ("opt_ff_end_end", "End", "End"),
    ("opt_ff_mode_normal", "Normal", "Normal"),
    ("opt_ff_mode_plane", "Compass plane", "Compass plane"),
    ("opt_ff_mode_mesh", "Mesh lines", "Mesh lines"),
    ("opt_ff_mode_straight_u", "Straighten row along U", "Straighten row along U"),
    ("opt_ff_mode_straight_v", "Straighten row along V", "Straighten row along V"),
    ("opt_ff_law_constant", "Constant", "Constant"),
    ("opt_ff_law_linear", "Linear", "Linear"),
    ("opt_ff_law_concave", "Concave", "Concave"),
    ("opt_ff_law_convex", "Convex", "Convex"),
    ("opt_ff_law_bell", "Bell", "Bell"),
    (
        "ff_check_within",
        "Within the connect checker limits",
        "Within the connect checker limits",
    ),
    (
        "ff_check_outside",
        "Outside the connect checker limits",
        "Outside the connect checker limits",
    ),
    // Errors and warnings.
    ("err_ff_missing", "Select the inputs", "Select the inputs"),
    (
        "err_ff_input",
        "Select a curve or a surface",
        "Select a curve or a surface",
    ),
    (
        "err_ff_one_element",
        "Select one curve or one face",
        "Select one curve or one face",
    ),
    (
        "err_ff_not_bspline",
        "The face has no B-spline form (no exact or fitted conversion of its surface)",
        "The face has no B-spline form (no exact or fitted conversion of its surface)",
    ),
    (
        "err_ff_degenerate",
        "The curve or surface is degenerate",
        "The curve or surface is degenerate",
    ),
    (
        "err_ff_count",
        "The control point count does not fit the degree and the constraints",
        "The control point count does not fit the degree and the constraints",
    ),
    (
        "err_ff_degree",
        "The degree is not usable here",
        "The degree is not usable here",
    ),
    (
        "err_ff_order",
        "The continuity is above what this match makes",
        "The continuity is above what this match makes",
    ),
    (
        "err_ff_rational",
        "This curve or surface carries weights the tool cannot move: rebuild it (Rebuild) for a plain control net",
        "This curve or surface carries weights the tool cannot move: rebuild it (Rebuild) for a plain control net",
    ),
    (
        "err_ff_periodic",
        "Closed (periodic) surfaces are not supported here",
        "Closed (periodic) surfaces are not supported here",
    ),
    (
        "err_ff_failed",
        "The freeform feature cannot be built",
        "The freeform feature cannot be built",
    ),
    (
        "err_ff_trimmed",
        "The surface is trimmed: rebuild it first (Rebuild) to edit its control points",
        "The surface is trimmed: rebuild it first (Rebuild) to edit its control points",
    ),
    ("err_ff_need_curve", "Select a curve", "Select a curve"),
    (
        "err_ff_pick_edge",
        "Select a boundary edge of a surface",
        "Select a boundary edge of a surface",
    ),
    (
        "err_ff_not_iso",
        "The edge is not a whole boundary of an untrimmed face: pick an edge that runs a whole side of its face, or rebuild the surface first (Rebuild)",
        "The edge is not a whole boundary of an untrimmed face: pick an edge that runs a whole side of its face, or rebuild the surface first (Rebuild)",
    ),
    (
        "err_ff_no_normal",
        "The surface has no normal at a point of the matched edge (a collapsed or folded spot): the continuity cannot be read",
        "The surface has no normal at a point of the matched edge (a collapsed or folded spot): the continuity cannot be read",
    ),
    (
        "warn_ff_no_normal",
        "Made, but the continuity cannot be read: a surface has no normal at a point of the edge (a collapsed or folded spot)",
        "Made, but the continuity cannot be read: a surface has no normal at a point of the edge (a collapsed or folded spot)",
    ),
    (
        "warn_ff_cp_stale",
        "Stale: the input's control net changed, the edits are not applied",
        "Stale: the input's control net changed, the edits are not applied",
    ),
];
