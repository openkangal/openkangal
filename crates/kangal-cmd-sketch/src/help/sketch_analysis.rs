// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Sketch Analysis (INSPECT).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ANALYSIS, FROM_PART];

/// The same tool started in Part Design.
const FROM_PART: ToolHelp = ToolHelp {
    id: "analyse_sketch",
    summary: en("Opens a sketch of the part and lists its profiles and problems, as Sketch Analysis in the Sketcher."),
    when: en("When a feature refuses its sketch, or to check a sketch without opening it first."),
    steps: &[
        en("Select a sketch and click Sketch Analysis in the INSPECT menu; or click the tool, then the sketch in the view or the tree."),
        en("The sketch opens with the analysis; go on as in the Sketcher. Finish Sketch brings you back."),
    ],
    inputs: &[en("Sketch: a selection box; what follows is described at Sketch Analysis of the Sketcher.")],
    creates: en("Nothing until a repair."),
    shortcuts: NONE,
    tips: NONE,
    dev: Dev {
        code: "commands::sketch_analysis::SketchAnalysis::of_part() (Command)",
        files: &["crates/kangal-cmd-sketch/src/commands/sketch_analysis.rs"],
        events: "run; click (a sketch); then as sketch_analysis",
        data: "Cx::enter_sketch",
        kernel: "",
        tests: &["crates/kangal-commands/tests/sketch/session_analysis_tests.rs::a_sketch_is_analysed_from_part_design"],
        notes: &["docs/design/sketch-options.md"],
    },
};

const ANALYSIS: ToolHelp = ToolHelp {
    id: "sketch_analysis",
    summary: en(
        "Lists the profiles of the sketch and everything that keeps them from being usable, shows each problem in the view and repairs it.",
    ),
    when: en(
        "When Pad refuses a sketch, when a profile does not close, or before padding a sketch you drew quickly.",
    ),
    steps: &[
        en("Click Sketch Analysis in INSPECT (Pad's dialog has an Analyse sketch button that opens the Sketcher on that sketch with this tool running)."),
        en("Read the Profiles list (closed, closed inside another = a hole, open) and the Problems list."),
        en("Click a row: its elements and open ends are highlighted and the view moves to them. Next problem and Previous problem step through the list."),
        en("With a problem chosen, press Set to Construction, Delete or Close. Each is one undo step and the lists are recomputed; Esc or OK ends the tool."),
    ],
    inputs: &[
        en("Problems found: open profile (its two open ends), isolated element (a lone line, arc or standard point), branching point (more than two ends meet), end on another element (T-junction), profile crossing itself, profiles crossing each other, overlapping or duplicate elements, gap between ends (not joined but closer than 0.01 mm), zero-size element."),
        en("Set to Construction / Delete act on the elements of an open profile, an isolated or zero-size element, the newer element of an overlap and the loose element of a T-junction; for the other kinds use Trim loose ends or modify the geometry."),
        en("Close: for an open profile with two open ends, a line between them joined by coincidences; for a gap, a coincidence between the two ends (refused when the constraints hold them apart)."),
        en("Trim loose ends: at a crossing, a branching point or an end on another element, cuts the elements there and deletes the arms that lead to a free end, when just two arms stay; those are joined. Two profiles that cross need your decision."),
        en("Show / Hide Constraints: hides the symbols and dimensions of the sketch, which can cover the ends looked for, and shows them again."),
        en("Repair what is obvious: joins every gap, and deletes zero-size elements and exact duplicates, in one undo step; what needs a decision stays in the list."),
    ],
    creates: en("Only what a repair does: a line and coincidences, a role change or a deletion, as one undo step each."),
    shortcuts: NONE,
    tips: en("Joined means what Pad means: ends within 0.000001 mm. Construction elements and the axis are ignored. Nested closed profiles are valid and are listed as holes. Closed profiles that cross or share a side are valid too: they count as one, so two blocks laid over each other become one block and two holes one hole; the crossing is listed in case it was not meant. A sketch with at least one closed profile can still be padded; the other problems are reported anyway. Leaving the Sketcher with problems shows a note in the status bar; a sketch that is one open chain and nothing else (a stiffener line, a rib or slot center curve) has no note, its open ends are what it is for. A sketch whose points place a feature (a Hole's positioning sketch, a User Pattern's positions sketch) is usable with its points alone: a lone point there is not an isolated element, and the MCP form (get_state's sketch analysis) says usable with positioning_points."),
    dev: Dev {
        code: "commands::sketch_analysis::SketchAnalysis (Command); sketch_analysis::analyse(&Sketch) -> Analysis, analyse_in(&Document, sketch) (in context: positioning sketches), close()",
        files: &[
            "crates/kangal-model/src/sketch_analysis.rs",
            "crates/kangal-cmd-sketch/src/commands/sketch_analysis.rs",
            "crates/kangal-cmd-part/src/commands/pad.rs",
            "crates/kangal-core/src/command/mod.rs",
        ],
        events: "run; set_field(f_profiles | f_problems, FieldValue::List { selected }) (rows read with list_rows); set_field(f_close ...) with FieldValue::Button = press; ok / cancel",
        data: "none until a repair: Sketch elements, roles and Coincident constraints; selection (SelItem::Element / Point); ViewRequest::ReframeSketch",
        kernel: "kangal_kernel::profile::find_loops (the same call as Pad), kangal_core::geom2 intersections",
        tests: &[
            "crates/kangal-model/src/sketch_analysis.rs::an_open_chain_lists_its_two_open_ends",
            "crates/kangal-cmd-sketch/src/commands/loose_ends.rs::sides_drawn_past_their_corners_become_one_rectangle",
            "crates/kangal-commands/tests/sketch/session_analysis_tests.rs::close_repairs_an_open_profile_in_one_undo_step",
            "crates/kangal-commands/tests/sketch/session_analysis_tests.rs::the_analysis_says_usable_exactly_when_pad_succeeds",
            "crates/kangal-commands/tests/sketch/session_analysis_tests.rs::pad_on_a_sketch_without_a_closed_profile_says_what_is_wrong",
            "crates/kangal-commands/tests/part/session_hole_tests.rs::the_positioning_point_is_not_an_isolated_element",
        ],
        notes: &[],
    },
};
