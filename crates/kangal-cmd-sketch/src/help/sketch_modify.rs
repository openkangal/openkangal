// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the Sketcher's MODIFY group (the operations).

use super::{en, Dev, Text, ToolHelp, NONE, STICKY};

const MODIFY: &str = "crates/kangal-cmd-sketch/src/commands/modify.rs";
const CORNER: &str = "crates/kangal-cmd-sketch/src/commands/corner.rs";
const TRIM: &str = "crates/kangal-cmd-sketch/src/commands/trim.rs";
const TRANSFORM: &str = "crates/kangal-cmd-sketch/src/commands/transform.rs";
const GEOM2: &str = "crates/kangal-sketch/src/geom2.rs";

/// Shared wording: how constraints follow a replaced element.
const FOLLOW: Text = en("Constraints on a kept end stay with the piece that has it; those on a removed end are dropped; dimensions are measured again. One undo step.");

const CLICK_EVENTS: &str =
    "run / run_sticky; point(p, tol): the element under the click is found with \
                            Cx::pick_tol (modify::element_at); cancel";

const fn trim_dev(code: &'static str, tests: &'static [&'static str]) -> Dev {
    Dev {
        code,
        files: &[TRIM, MODIFY, GEOM2],
        events: CLICK_EVENTS,
        data: "replaces SketchEntity elements by pieces (modify::replace, Piece); ConstraintKind::Coincident at joints",
        kernel: "geom2::intersections / split / piece_at (2D curve geometry in kangal-core)",
        tests,
        notes: &[],
    }
}

const DIALOG_EVENTS: &str = "run; click_element / click_point fill the active selection box; point (clicked \
                             values); set_field (f_elements, f_axis, f_center, f_length, f_angle, f_cx, f_cy, \
                             f_factor, f_distance, f_reversed, f_duplicate, f_instances); ok / cancel";

const fn transform_dev(
    code: &'static str,
    data: &'static str,
    tests: &'static [&'static str],
) -> Dev {
    Dev {
        code,
        files: &[TRANSFORM, MODIFY, GEOM2],
        events: DIALOG_EVENTS,
        data,
        kernel: "",
        tests,
        notes: &[],
    }
}

/// Shared steps of the dialog tools.
const DIALOG_STEPS: Text = en("Selection first: select the elements, then click the tool; the selection fills the Elements box. Command first: click the tool, the dialog opens with empty boxes; click elements in the view (each click adds or removes one). Click a box to make it the one the next pick fills.");

const DIALOG_TIPS: Text = en("OK with an empty box is refused with a message; the dialog stays open. Enter is OK, Esc is Cancel. Double-click the button to repeat.");

const ELEMENTS_FIELD: Text =
    en("Elements: the selection box of the elements to work on; Selected: how many.");

const DUPLICATE_FIELDS: Text = en("Duplicate mode (on by default): make copies instead of moving; untick it to move the elements; Instances: how many copies, each one step further.");

const SCALE_DUPLICATE: Text = en("Duplicate mode (off by default): one resized copy instead of resizing; Scale has no Instances.");

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "corner",
        summary: en("Rounds the corner where two elements meet (or would meet) with a tangent arc."),
        when: en("For fillets in a profile."),
        steps: &[
            en("Click Corner, then the two elements, or the point where they meet (selection first works too)."),
            en("Move the mouse: the arc follows; click to place it. Or type the radius in the tool's window: with only one possible corner it is made at once; with crossing lines the click says which corner."),
            en("All corners at once: select three or more elements first, click Corner, then click or type the radius; every place where two of them meet is rounded, equal to the first."),
        ],
        inputs: &[en("Trim row: Trim all elements (the default), Trim first element, No trim, Standard lines trim, Construction lines trim, Construction lines no trim; the mode used last comes back. Value field: Radius (a typed radius becomes a dimension)."), en("Second radius (under More): two lines are joined by two arcs, the first with Radius at the first line; 0 is one arc."), en("Same size for the next ones (under More): the first typed size goes to the ones made after it, equal to the first, so one dimension drives them all.")],
        creates: en("An arc tangent to both elements and coincident with their new ends; both elements are cut back to it in Trim all elements. Trim first element cuts the first pick only and No trim neither: the arc's end lies on an element left whole. Standard lines trim and Construction lines trim keep the cut off parts, as standard or construction elements; Construction lines no trim keeps each whole element as a construction line beside its kept part. Kept parts meet at the old corner. A Radius dimension for a typed radius. When something else held the corner (the diagonal of a Centered Rectangle, a dimension, an end on an axis), a construction point stays there on both elements and keeps it, so the sketch stays as defined as before. One undo step."),
        shortcuts: STICKY,
        tips: en("A fully constrained rectangle stays fully constrained after a typed corner. Lines, arcs and circles can be joined; a circle stays whole and need not touch the other element. Splines and ellipses are not rounded: Connect joins them. The arc's centre is a point like any other, so no extra centre point is made."),
        dev: Dev {
            code: "commands::corner::Corner::corner (Command: settings / set_setting sk_corner_trim, pick, point, hover, live_fields, set_live; ToolMemory::corner_trim)",
            files: &[CORNER, MODIFY, GEOM2],
            events: "run; click_element / click_point (SelFilter::SketchGeometry) for the two picks; hover; point; set_live(lf_radius)",
            data: "SketchEntity::Arc; ConstraintKind::Tangent, Coincident, Radius; the picked elements replaced (modify::replace)",
            kernel: "geom2::carrier_intersections and fillet geometry (2D, kangal-core)",
            tests: &[
                "crates/kangal-commands/tests/sketch/session_clash_and_curve_tests.rs::a_corner_of_two_radii",
                "crates/kangal-commands/tests/sketch/session_corner_chain_tests.rs::all_corners_of_a_selected_chain_are_rounded_with_one_dimension",
                "crates/kangal-commands/tests/sketch/session_corner_chain_tests.rs::a_circle_and_a_line_are_joined_and_the_circle_stays_whole",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::a_typed_radius_rounds_a_rectangle_corner_and_it_stays_fully_constrained",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::a_corner_by_clicks_takes_its_radius_from_the_mouse",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::crossing_lines_wait_for_the_click_that_chooses_the_corner",
                "crates/kangal-app/src/app_modify_tests.rs::corner_by_clicks_rounds_the_clicked_corner",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::trim_first_element_cuts_only_the_first_pick",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::no_trim_leaves_both_elements_whole_and_the_mode_comes_back",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::construction_lines_trim_keeps_the_cut_off_parts_as_construction",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::construction_lines_no_trim_keeps_the_whole_elements_as_construction",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "chamfer",
        summary: en("Bevels the corner where two lines or arcs meet (or would meet) with a straight line."),
        when: en("For bevelled corners."),
        steps: &[
            en("Click Chamfer, then the two elements, or the point where they meet."),
            en("Choose the mode in the tool's settings row: Angle and hypotenuse (the default), First and second length, or Angle and first length. The mode used last comes back."),
            en("Move the mouse and click to place the bevel, or type the two values of the mode."),
        ],
        inputs: &[en("Trim row, as for Corner (Trim all elements first); Mode row; value fields of the mode: Length (the bevel's own length) and Angle, First length and Second length (along the first and second line from the corner), or First length and Angle. Typed values become dimensions; a bevel placed by the mouse gets none."), en("Same size for the next ones (under More): the first typed size goes to the ones made after it, equal to the first, so one dimension drives them all.")],
        creates: en("A line joining the two cut-back lines with coincidences; the dimensions of the mode for typed values, so what was typed is what is stored: the bevel's Length and Angle, or the distances from a construction point kept at the corner (on both lines) to the bevel's ends, with the Angle in the third mode. The Angle dimension is always positive, whichever line was picked first. As with Corner, a construction point keeps the old corner when something else held it. One undo step."),
        shortcuts: STICKY,
        tips: en("On an arc a length is measured along the arc from the corner; it is kept as the length of a construction arc. An angle against an arc shapes the bevel but is not kept as a dimension. Whole circles, ellipses and splines are not chamfered."),
        dev: Dev {
            code: "commands::corner::Corner::chamfer (settings / set_setting: sk_corner_trim, sk_chamfer_mode; ToolMemory::chamfer_trim, chamfer_mode)",
            files: &[CORNER, MODIFY, GEOM2],
            events: "run; set_field(sk_chamfer_mode); click_element / click_point; hover; point; set_live(lf_length, lf_length1, lf_length2, lf_angle)",
            data: "SketchEntity::Line, Point (construction); ConstraintKind::Coincident, Length, Distance, Angle",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::typed_lengths_bevel_a_rectangle_corner_and_it_stays_fully_constrained",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::a_length_and_an_angle_make_a_chamfer_and_the_mouse_makes_one_without_dimensions",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::chamfer_ignores_circles_and_starts_empty",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::a_hypotenuse_and_an_angle_make_the_default_chamfer",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::switching_the_chamfer_mode_keeps_the_picks",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::a_typed_chamfer_angle_is_positive_at_every_corner_and_in_either_pick_order",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "trim",
        summary: en("Shortens (or extends) two elements so they end where they meet."),
        when: en("To clean up two crossing or nearly meeting elements."),
        steps: &[
            en("Click Trim, then click the part of the first element to keep, then the part of the second element to keep."),
            en("Several at once: select the elements first, click Trim, click the element that cuts them, then click the side that stays (the preview shows it)."),
        ],
        inputs: &[en("Trim row: Trim all elements (the default) or Trim first element; the mode used last comes back.")],
        creates: en("Each element keeps the clicked part up to the other; an element that stops short runs on to meet the other: a line and an arc along themselves, a spline straight on from its end; the two new ends are joined by a coincidence. In Trim first element the second element stays whole and the first's new end lies on it. Constraints follow as for every Modify tool."),
        shortcuts: STICKY,
        tips: FOLLOW,
        dev: trim_dev(
            "commands::trim::TrimTool::remembered(Mode::Trim) (settings / set_setting sk_trim_mode; ToolMemory::trim_mode)",
            &[
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::trim_first_element_leaves_the_second_whole",
                "crates/kangal-commands/tests/sketch/session_smooth_joint_tests.rs::several_selected_elements_are_trimmed_by_one",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::trim_keeps_the_clicked_parts_and_joins_them",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::trim_extends_lines_that_stop_short_of_each_other",
                "crates/kangal-commands/tests/sketch/session_sketch_edits_tests.rs::trim_runs_a_spline_and_an_arc_on_to_a_line",
            ],
        ),
    },
    ToolHelp {
        id: "quick_trim",
        summary: en("Deletes the clicked piece of an element, up to the nearest crossings with other elements."),
        when: en("The fastest way to remove overhangs."),
        steps: &[en("Click Quick Trim, then click the piece to delete.")],
        inputs: &[en("Mode row: Break and rubber in (the default: the clicked piece goes), Break and rubber out (only the clicked piece stays), Break and keep (the element is split at every crossing and every piece stays); the mode used last comes back.")],
        creates: en("The element is replaced by the pieces that remain (a circle cut twice becomes an arc); an element that nothing crosses is deleted whole. Each new end is joined to what cut it: a Coincidence with the end or point of the cutting element when one lies there (a line end on a circle becomes an end-to-end joint, and its tangency stays), otherwise a Coincidence on the cutting element's curve. One undo step."),
        shortcuts: STICKY,
        tips: en("A click on empty space does nothing. Splines are cut too: each piece is a spline fitted to the curve. Constraints on kept ends stay, those on removed ends are dropped. Radius, centre and tangency constraints stay on every remaining arc; a fixed circle becomes arcs with a fixed centre and a Radius dimension. A joint the solver finds redundant or conflicting is left out (docs/design/auto-constraints.md)."),
        dev: trim_dev(
            "commands::trim::TrimTool::remembered(Mode::Quick) (settings / set_setting sk_quick_trim_mode; ToolMemory::quick_trim_mode)",
            &[
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::rubber_out_keeps_only_the_clicked_piece",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::break_and_keep_splits_at_the_crossing_and_keeps_every_piece",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::quick_trim_removes_the_clicked_piece_up_to_the_crossings",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::a_circle_cut_twice_becomes_an_arc",
                "crates/kangal-commands/tests/sketch/session_sketch_auto_tests.rs::tangent_lines_and_quick_trim_make_a_connecting_rod_that_keeps_its_joints",
                "crates/kangal-commands/tests/sketch/session_sketch_auto_tests.rs::quick_trim_keeps_a_fixed_circle_fixed_and_its_radius",
                "crates/kangal-app/src/app_modify_tests.rs::quick_trim_by_clicks_deletes_the_clicked_piece",
                "crates/kangal-commands/tests/sketch/session_sketch_curves_tests.rs::quick_trim_cuts_a_spline_where_lines_cross_it",
            ],
        ),
    },
    ToolHelp {
        id: "break",
        summary: en("Splits an element in two at a point or where another element crosses it."),
        when: en("To constrain or delete part of an element separately."),
        steps: &[en("Click Break, click the element to break, then click the breaking point on it, or another element that crosses it.")],
        inputs: &[],
        creates: en("Two pieces (a circle broken by a line becomes two arcs) and a construction point where they were broken, both ends coincident with it. One undo step."),
        shortcuts: STICKY,
        tips: en("A click beside the element is projected onto it."),
        dev: trim_dev(
            "commands::trim::TrimTool::new(Mode::Break)",
            &[
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::break_splits_an_element_at_a_point_or_where_another_element_crosses",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::a_circle_is_broken_into_two_arcs_by_a_line_through_it",
            ],
        ),
    },
    ToolHelp {
        id: "close_arc",
        summary: en("Makes an arc its whole circle, an elliptic arc its whole ellipse."),
        when: en("To get a full circle back after trimming, or to turn a construction arc into a hole."),
        steps: &[en("Select arcs and click Close, or click Close and then the arc.")],
        inputs: &[],
        creates: en("The same element, closed. Constraints on its curve and centre stay (radius, tangency, concentricity); those on its ends go, a circle has none. A selection or click without an arc does nothing. One undo step."),
        shortcuts: NONE,
        tips: en("Works on several selected arcs at once."),
        dev: trim_dev(
            "commands::relimit::Relimit::close, relimit::close",
            &[
                "crates/kangal-cmd-sketch/src/commands/relimit.rs::tests::close_makes_the_circle_and_drops_constraints_on_the_ends",
                "crates/kangal-commands/tests/sketch/session_ellipse_tests.rs::close_and_complement_act_on_the_selection_or_the_clicked_arc",
            ],
        ),
    },
    ToolHelp {
        id: "complement",
        summary: en("Replaces an arc by the rest of its circle (an elliptic arc by the rest of its ellipse)."),
        when: en("When the wrong side of a circle was kept, or for the other part of a slot's round end."),
        steps: &[en("Select arcs and click Complement, or click Complement and then the arc.")],
        inputs: &[],
        creates: en("The same element running the other way round: its ends stay where they are and trade names, so the constraints on them still hold; a Fix of the arc is taken again where it now is. A selection or click without an arc does nothing. One undo step."),
        shortcuts: NONE,
        tips: en("Complement twice gives the arc back."),
        dev: trim_dev(
            "commands::relimit::Relimit::complement, relimit::complement",
            &[
                "crates/kangal-cmd-sketch/src/commands/relimit.rs::tests::complement_keeps_the_ends_where_they_are_under_swapped_names",
                "crates/kangal-commands/tests/sketch/session_ellipse_tests.rs::close_and_complement_act_on_the_selection_or_the_clicked_arc",
            ],
        ),
    },
    ToolHelp {
        id: "mirror",
        summary: en("Copies elements to the other side of a line or axis, the copy tied to the original by symmetry."),
        when: en("For symmetric profiles: draw one half, mirror it."),
        steps: &[
            DIALOG_STEPS,
            en("Then pick the mirror line (a line, the H or V axis) for the Mirror line box, and press OK."),
        ],
        inputs: &[ELEMENTS_FIELD, en("Mirror line: a selection box.")],
        creates: en("New elements, each tied to its original by one Symmetry of the whole curve (a point by one of the points), so editing the original moves the copy. One undo step."),
        shortcuts: NONE,
        tips: DIALOG_TIPS,
        dev: transform_dev(
            "commands::transform::Transform::new(Kind::Mirror) (Command, dialog)",
            "new elements; ConstraintKind::Symmetric",
            &[
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::mirror_makes_a_copy_tied_to_the_original_by_symmetry",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::mirror_about_a_drawn_line_and_with_an_arc_has_no_redundant_constraints",
                "crates/kangal-app/src/app_modify_tests.rs::a_modify_dialog_shows_its_selection_boxes_and_takes_the_clicked_elements",
            ],
        ),
    },
    ToolHelp {
        id: "symmetry",
        summary: en("Moves elements to their mirror image about a line or axis (no copy)."),
        when: en("To flip geometry to the other side."),
        steps: &[
            DIALOG_STEPS,
            en("Then pick the mirror line and press OK."),
        ],
        inputs: &[ELEMENTS_FIELD, en("Mirror line: a selection box.")],
        creates: en("The elements move; constraints among them are kept, and so are their ties to the mirror line and to fixed elements that still hold (an end on the line stays on it); other ties to what stays behind, and directions that no longer hold, are dropped. One undo step."),
        shortcuts: NONE,
        tips: DIALOG_TIPS,
        dev: transform_dev(
            "commands::transform::Transform::new(Kind::Symmetry)",
            "moved SketchEntity geometry; kept / dropped ConstraintKind",
            &[
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::symmetry_moves_the_elements_and_drops_what_tied_them_to_what_stays",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::symmetry_keeps_an_end_on_its_axis",
            ],
        ),
    },
    ToolHelp {
        id: "translate",
        summary: en("Moves elements by a distance in a direction, or copies them."),
        when: en("To place geometry elsewhere, or to repeat it in a row."),
        steps: &[
            DIALOG_STEPS,
            en("Click the start and the end point of the move in the view, or type Length and Angle; press OK."),
        ],
        inputs: &[
            ELEMENTS_FIELD,
            en("Length (default 10 mm) and Angle of the move."),
            en("Keep internal constraints (on by default) and Keep external constraints (off)."),
            DUPLICATE_FIELDS,
        ],
        creates: en("Moved elements, or in Duplicate mode copies. Keep internal constraints: the constraints among the elements stay (on copies, those that held among the originals). Keep external constraints: a dimension tying them to the rest stays and is measured again (its value changes), a geometric tie stays only while it still holds; off, every tie to the rest is dropped. One undo step."),
        shortcuts: NONE,
        tips: DIALOG_TIPS,
        dev: transform_dev(
            "commands::transform::Transform::new(Kind::Translate)",
            "moved or new elements; copied ConstraintKind",
            &[
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::translate_and_rotate_start_in_duplicate_mode_and_scale_has_no_instances",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::translate_by_typed_values_and_by_two_clicks",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::translate_in_duplicate_mode_makes_instances_that_keep_their_constraints",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::translate_keeps_external_dimensions_when_asked_and_revalues_them",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::translate_without_internal_constraints_moves_bare_geometry",
            ],
        ),
    },
    ToolHelp {
        id: "rotate",
        summary: en("Turns elements about a centre, or copies them turned."),
        when: en("For angled geometry or circular patterns."),
        steps: &[
            DIALOG_STEPS,
            en("Pick a sketch point for the Centre box or click where the centre is (or type Centre H / V)."),
            en("Click a reference point, then the angle point: the Angle is the turn from the one to the other about the centre. Or type the Angle. Press OK."),
        ],
        inputs: &[
            ELEMENTS_FIELD,
            en("Centre: selection box; Centre H, Centre V; Angle."),
            en("Constraint conservation (off by default): keep the dimensions tying the elements to the rest, measured again."),
            DUPLICATE_FIELDS,
        ],
        creates: en("Turned elements; constraints that no longer hold (a line that is no longer horizontal) are dropped, and so are ties to the rest unless Constraint conservation is on (then a dimension stays with its new value, a geometric tie while it holds). In Duplicate mode, turned copies. One undo step."),
        shortcuts: NONE,
        tips: DIALOG_TIPS,
        dev: transform_dev(
            "commands::transform::Transform::new(Kind::Rotate)",
            "moved or new elements; copied ConstraintKind",
            &[
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::rotate_turns_the_elements_about_a_centre_and_drops_what_no_longer_holds",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::rotate_picks_its_centre_from_a_point_of_the_sketch_and_can_duplicate",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::rotate_takes_the_centre_a_reference_point_and_the_angle_point",
            ],
        ),
    },
    ToolHelp {
        id: "scale",
        summary: en("Resizes elements about a centre, or copies them resized."),
        when: en("To make geometry bigger or smaller."),
        steps: &[
            DIALOG_STEPS,
            en("Pick or click the centre (or type Centre H / V), set the Scale factor (default 2), press OK."),
            en("The factor by two points: click a reference point, then the place it is to be as far from the centre as."),
        ],
        inputs: &[
            ELEMENTS_FIELD,
            en("Centre: selection box; Centre H, Centre V; Scale factor (above 0)."),
            en("Constraint conservation (off by default), as for Rotate."),
            SCALE_DUPLICATE,
        ],
        creates: en("Resized elements; dimensions among them follow the new size; with Constraint conservation the dimensions to the rest stay, measured again. In Duplicate mode, one resized copy. One undo step."),
        shortcuts: NONE,
        tips: DIALOG_TIPS,
        dev: transform_dev(
            "commands::transform::Transform::new(Kind::Scale)",
            "moved or new elements; dimension values refreshed",
            &[
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::scale_resizes_about_a_centre_and_the_dimensions_follow",
                "crates/kangal-commands/tests/sketch/session_modify_tests.rs::scale_with_constraint_conservation_keeps_the_outside_dimension",
                "crates/kangal-commands/tests/sketch/session_sketch_edits_tests.rs::the_factor_of_a_scale_is_given_by_two_points",
            ],
        ),
    },
    ToolHelp {
        id: "offset",
        summary: en("Copies elements at a distance: a parallel line, a concentric circle or arc, or a whole connected chain; also edges of the solid, projected into the sketch."),
        when: en("For walls of constant thickness, outlines around holes."),
        steps: &[
            DIALOG_STEPS,
            en("Click on the side to offset to: the click gives the side (judged at the element nearest to it) and, unless a Distance was typed, the distance. Reverse Direction flips the side; press OK."),
            en("Propagation chooses how far the offset follows the elements connected to the picked one: No propagation (only the selected elements; those that share end points are offset as one chain), Tangent propagation (only tangent-continuous ones), Point propagation (any connection). Every element of a chain goes to the same side. Both sides offsets to the left and the right."),
            en("Edges of the solid can be offset too: click an edge in the view (another edge adds it, a picked one again removes it; a click beside the edges gives the side). With propagation the offset follows the edges of the solid that lie in the sketch plane, so one edge of the support face with Point propagation offsets the face's whole outline. OK projects the edges into the sketch as construction elements linked to them, as Project 3D Elements does, so the offset follows the solid when it changes; an edge already projected into the sketch is used as it is."),
        ],
        inputs: &[
            ELEMENTS_FIELD,
            en("Distance (default 10 mm); Reverse Direction; Propagation; Round the outer corners (arcs around the corners of the original instead of sides drawn out to a point); Both sides, and with it Close the ends (Open, Straight or Round), which makes one closed outline along an open chain; Instance(s): how many offsets, each one distance further."),
        ],
        creates: en("New elements and one Offset dimension per chain: it keeps every copy at the distance from its original (a line parallel, a circle or arc concentric with its radius larger or smaller by it), so editing the one value, or driving it by a parameter, changes the thickness and keeps the shape. With Instance(s) above 1, each further instance is the offset of the one before, with its own Offset dimension. Where the wall is narrow on screen its value stands beyond the copy on a short leader, so it can be double-clicked. In a chain the new elements meet where the originals did: corners are trimmed or extended to where the offsets cross, a coincidence ties every joint; free ends stay square to the originals' ends. A chain whose offset cannot be built (an arc would vanish, a side would turn round, two neighbours never meet) is refused with a message and nothing is made; so is a later edit of the distance or of an original that would do the same (an arc smaller than the distance): nothing moves and the sketch shows the conflict. Splines and ellipses (also spline edges of the solid) offset too, into a spline fitted within 0.001 mm of the exact offset; a distance that reaches the radius of curvature is refused with the reason. One undo step."),
        shortcuts: NONE,
        tips: DIALOG_TIPS,
        dev: transform_dev(
            "commands::transform::Transform::new(Kind::Offset); geom2::chain_from, geom2::offset_chain",
            "new elements; ConstraintKind::Offset (one per chain), Coincident at the joints",
            &["crates/kangal-commands/tests/sketch/session_modify_tests.rs::offset_makes_a_parallel_line_with_its_distance_and_a_concentric_circle", "crates/kangal-commands/tests/sketch/session_polygon_offset_tests.rs::a_slot_is_offset_along_its_tangent_chain", "crates/kangal-commands/tests/sketch/session_polygon_offset_tests.rs::the_offset_distance_drives_every_copy_and_the_pad_follows", "crates/kangal-commands/tests/sketch/session_offset_3d_tests.rs::the_housing_shell_follows_wall_and_length", "crates/kangal-app/src/app_projection_tests.rs::offset_takes_an_edge_of_the_solid_and_follows_the_face_loop", "crates/kangal-commands/tests/sketch/session_polygon_offset_tests.rs::offset_instances_make_parallel_copies_each_from_the_one_before", "crates/kangal-commands/tests/sketch/session_sketch_curves_tests.rs::a_pump_cover_outline_with_a_spline_is_offset_inward_for_the_gasket_groove", "crates/kangal-commands/tests/sketch/session_sketch_curves_tests.rs::a_spline_edge_of_a_solid_is_offset_and_a_fold_says_why"],
        ),
    },
    ToolHelp {
        id: "sketch_pattern",
        summary: en("Copies elements in rows and columns, around a point or along a curve, and keeps the copies tied to their originals."),
        when: en("For rows of holes or slots and bolt circles within one sketch."),
        steps: &[
            en("Select the elements, then click Pattern; or click it first and fill the Elements box. A point selected with the elements starts a pattern around it."),
            en("Rows and columns: give the instances and spacing of each direction; click a direction box to pick a line or axis instead of H or V."),
            en("Around a point: pick the centre (the origin to begin with) and give the instances; Full circle spreads them evenly, or type the angle between two."),
            en("Along a curve: pick the curve in its box; the copies spread over it from where the original stands, or keep the spacing you type along it."),
            en("The copies show before OK."),
        ],
        inputs: &[
            en("Type; First and Second direction, Instances, Spacing, Reverse, Every second row half a spacing further; Centre, Instances, Full circle, Angle between instances, Turn the copies; Curve, Instances, Spread over the curve, Spacing along the curve, Reverse; Keep relation."),
        ],
        creates: en("New elements. With Keep relation one pattern constraint moves every copy with its original, and each spacing is an ordinary dimension; a change of the original changes them all. Without it the copies are free, with the constraints that held among the originals. One undo step."),
        shortcuts: STICKY,
        tips: en("Double-click the pattern mark to change it: copies whose place stays keep their elements and what is tied to them. A copy can be deleted alone and its place then stays empty. Along a line, a circle or an arc the relation is kept as a row or a pattern around the centre, with the step it was made with; along an ellipse or a spline, and for upright copies beside a circle, the copies are spread along the curve again when it changes. Infinite lines cannot be patterned."),
        dev: Dev {
            code: "commands::sketch_pattern::SketchPattern (Command); constrain::pattern",
            files: &[
            "crates/kangal-cmd-sketch/src/commands/sketch_pattern.rs",
            "crates/kangal-sketch/src/sketch_pattern.rs",
            "crates/kangal-sketch/src/constrain/pattern.rs",
            "crates/kangal-cmd-sketch/src/commands/sketch_pattern/along_curve.rs",
            "crates/kangal-cmd-sketch/src/commands/sketch_pattern/half_rows.rs",
        ],
            events: "run; click_element / click_point; set_field(skp_*); edit_constraint; ok",
            data: "ConstraintKind::Pattern { source, copies, layout }; ConstraintKind::Distance per direction",
            kernel: "",
            tests: &[
            "crates/kangal-commands/tests/sketch/session_sketch_options_tests.rs::a_flange_of_slots_follows_its_original",
            "crates/kangal-commands/tests/sketch/session_sketch_options_tests.rs::a_row_of_holes_is_widened_and_lengthened",
            "crates/kangal-commands/tests/sketch/session_sketch_steps_tests.rs::staggered_rows_stand_half_a_spacing_further",
            "crates/kangal-commands/tests/sketch/session_sketch_steps_tests.rs::copies_follow_an_arc_and_turn_with_it",
        ],
            notes: &["docs/design/sketch-options.md"],
        },
    },
];
