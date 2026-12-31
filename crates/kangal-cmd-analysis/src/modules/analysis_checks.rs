// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `analysis` that looks at a study from outside: other
//! designs (docs/design/parameter-study.md) and whether its numbers can be
//! relied on, with their texts.

use crate::commands::against_warp::AgainstWarp;
use crate::commands::earlier_runs::EarlierRuns;
use crate::commands::hand::Hand;
use crate::commands::solution::SolutionQuality;
use crate::commands::vary::Vary;
use crate::registry::icon::{Ink, Stroke};
use crate::registry::{Cmd, Group, Place, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

const GROUP: &str = "tb_ana_checks";
const LARGE: &[&str] = &["ana_vary", "ana_solution_quality"];
const SMALL: &[&str] = &["ana_runs", "ana_hand", "ana_against_warp"];

pub(super) fn register(r: &mut Registrar, tab: &'static str) {
    r.command(
        Cmd::new("ana_vary")
            .on(ANA)
            .create(|_| Box::new(Vary::default())),
    );
    r.command(
        Cmd::new("ana_solution_quality")
            .on(ANA)
            .create(|_| Box::new(SolutionQuality::default())),
    );
    r.command(
        Cmd::new("ana_hand")
            .on(ANA)
            .create(|_| Box::new(Hand::default())),
    );
    r.command(
        Cmd::new("ana_against_warp")
            .on(ANA)
            .create(|_| Box::new(AgainstWarp::default())),
    );
    r.command(
        Cmd::new("ana_runs")
            .on(ANA)
            .create(|_| Box::new(EarlierRuns::default())),
    );
    r.icons(&[("ana_against_warp", AGAINST_WARP), ("ana_runs", RUNS)]);
    r.group(Group {
        name: GROUP,
        place: Place::Ribbon(ANA, tab),
        order: 70,
        large: LARGE,
        small: SMALL,
    });
    for (i, id) in LARGE.iter().chain(SMALL).enumerate() {
        r.item(GROUP, 10 * (i as u32 + 1), id);
    }
    r.help(crate::help::analysis_checks::ENTRIES);
    r.strings(TEXT);
    r.strings(super::analysis_trust_text::TEXT);
    r.strings(super::mesher_text::TEXT);
    r.strings(super::analysis_matters_text::TEXT);
}

/// A part that bends up, and the one bent down against it.
const AGAINST_WARP: &[Stroke] = &[
    Stroke::Line(
        Ink::Plain,
        &[(0.06, 0.5), (0.3, 0.42), (0.6, 0.28), (0.94, 0.06)],
    ),
    Stroke::Line(
        Ink::Accent,
        &[(0.06, 0.5), (0.3, 0.58), (0.6, 0.72), (0.94, 0.94)],
    ),
    Stroke::Arrow(Ink::Accent, (0.8, 0.24), (0.8, 0.76)),
];

/// A value that falls from one computation to the next.
const RUNS: &[Stroke] = &[
    Stroke::Line(Ink::Plain, &[(0.12, 0.1), (0.12, 0.88), (0.92, 0.88)]),
    Stroke::Line(
        Ink::Accent,
        &[(0.24, 0.22), (0.44, 0.5), (0.64, 0.6), (0.86, 0.66)],
    ),
    Stroke::Line(Ink::Plain, &[(0.24, 0.8), (0.24, 0.88)]),
    Stroke::Line(Ink::Plain, &[(0.44, 0.8), (0.44, 0.88)]),
    Stroke::Line(Ink::Plain, &[(0.64, 0.8), (0.64, 0.88)]),
    Stroke::Line(Ink::Plain, &[(0.86, 0.8), (0.86, 0.88)]),
];

/// `(key, English, Turkish)`; English only for now.
const TEXT: &[(&str, &str, &str)] = &[
    ("tb_ana_checks", "DESIGN AND CHECKS", ""),
    ("ana_against_warp", "Bend Against Warping", ""),
    ("ana_runs", "Values over Computations", ""),
    (
        "prompt_ana_runs",
        "Choose a value; click a computation to hold the last one against it",
        "",
    ),
    ("f_ana_runs", "Computations", ""),
    ("ana_col_run", "Computation", ""),
    ("f_ana_runs_value", "Value", ""),
    ("f_ana_runs_change", "Change", ""),
    ("ana_run_change", "from {}: {} to {}", ""),
    ("f_ana_runs_curve", "Over the computations", ""),
    (
        "ana_note_runs_old",
        "The case was changed since the last computation: these are the numbers of then",
        "",
    ),
    ("ana_note_one_run", "A curve needs two computations with this value", ""),
    ("f_ana_runs_save", "Save as a file", ""),
    ("f_ana_runs_forget", "Forget this one", ""),
    (
        "f_ana_runs_forget_before",
        "Forget those before (none chosen: before the last)",
        "",
    ),
    (
        "err_ana_no_runs",
        "No case has the numbers of a computation: click Compute first",
        "",
    ),
    (
        "prompt_ana_against_warp",
        "Say how many times the warping, then OK",
        "",
    ),
    ("f_ana_against_times", "Bent back by the warping times", ""),
    ("f_ana_against_rounds", "Shape", ""),
    ("ana_against_found", "As the rounds of the study found it", ""),
    ("f_ana_against_as", "Given as", ""),
    ("ana_against_mesh", "The skin as a mesh", ""),
    ("ana_against_faces", "The faces of the part, bent", ""),
    ("f_ana_against_rest", "The faces are off that shape by at most", ""),
    (
        "err_ana_against_one_body",
        "Faces can be bent of a study with one body only: take the mesh",
        "",
    ),
    ("f_ana_against_most", "Moves a point by at most", ""),
    (
        "err_ana_against_no_result",
        "This study has no result that is up to date: compute it first",
        "",
    ),
    (
        "err_ana_against_no_case",
        "No study has a shape to put into the part: add a Printing study, a Mould Filling one with its warping, a Forming one that corrects its tools, or a Nonlinear Static one of a part drawn as it is under its loads",
        "",
    ),
    (
        "err_ana_against_one_mould",
        "The room of a mould is bent for one body: fill it in a study without drawn runners",
        "",
    ),
    (
        "err_ana_against_part",
        "The analysis is not about a part that is open",
        "",
    ),
    ("ana_vary", "Parameter Study", ""),
    (
        "prompt_ana_vary",
        "Click what gets other values: a dimension, a load, a setting, a material",
        "",
    ),
    (
        "prompt_ana_vary_compute",
        "Set the values, then Compute; the design does not change",
        "",
    ),
    ("f_ana_vary_find", "Find by name", ""),
    ("f_ana_vary_offered", "Can be varied", ""),
    ("f_ana_varied", "Varied", ""),
    ("ana_col_parameter", "Parameter", ""),
    ("ana_col_now", "Now", ""),
    ("ana_col_values", "Values", ""),
    ("f_ana_vary_how", "Values", ""),
    ("ana_vary_range", "From, to", ""),
    ("ana_vary_values", "A list", ""),
    ("ana_vary_follows", "Follow from the others", ""),
    ("f_ana_vary_formula", "Formula", ""),
    ("f_ana_vary_formula_why", "Not read", ""),
    ("f_ana_vary_from", "From", ""),
    ("f_ana_vary_to", "To", ""),
    ("f_ana_vary_count", "Number of values", ""),
    ("f_ana_vary_list", "Values, with ; between", ""),
    ("f_ana_vary_remove", "Vary it no longer", ""),
    ("f_ana_vary_designs", "Which designs", ""),
    ("ana_vary_every", "Every value with every other", ""),
    ("ana_vary_together", "Together, row by row", ""),
    ("f_ana_vary_cases", "Cases computed", ""),
    ("f_ana_vary_total", "Designs", ""),
    ("ana_vary_total", "{}, of which {} are computed", ""),
    ("f_ana_vary_compute", "Compute", ""),
    ("f_ana_vary_table", "Results", ""),
    ("f_ana_vary_why", "Why not", ""),
    ("f_ana_vary_apply", "Give these values to the model", ""),
    ("f_ana_vary_clear", "Clear the results", ""),
    ("f_ana_vary_sheet", "Designs from a table...", ""),
    ("f_ana_vary_sheet_why", "Not read", ""),
    ("ana_vary_sheet_empty", "It needs a line of names and a line for each design", ""),
    ("ana_vary_sheet_lacks", "No column is named {}", ""),
    ("ana_vary_sheet_wrong", "Line {}: {} cannot be '{}'", ""),
    ("f_ana_vary_sizes", "Element size of all designs", ""),
    (
        "f_ana_vary_follow",
        "The mesh follows the shape",
        "All designs get the mesh of the design as it is, moved to their shape: they differ by their shape and not by their meshes",
    ),
    (
        "f_ana_vary_follow_kept",
        "Quality it has to keep, %",
        "A design whose worst element would keep less is meshed anew, and its row says so",
    ),
    ("ana_col_design_mesh", "Mesh", ""),
    ("ana_design_mesh_kept", "Followed, keeps {} %", ""),
    ("ana_design_mesh_new", "New: {}", ""),
    (
        "ana_vary_own_cells",
        "The cells of the flow follow each design: type a size of the cells in the case",
        "",
    ),
    ("f_ana_vary_judged_head", "Judge the designs", ""),
    ("f_ana_vary_results", "Results", ""),
    ("ana_col_better", "Better is", ""),
    ("ana_col_refused", "Refused because", ""),
    ("ana_col_design_place", "Place", ""),
    ("ana_col_finer_change", "Change", ""),
    ("ana_col_finer", "Finer mesh", ""),
    ("f_ana_vary_side", "It is", ""),
    ("ana_vary_no_limit", "without a limit", ""),
    ("ana_vary_at_most", "at most", ""),
    ("ana_vary_at_least", "at least", ""),
    ("f_ana_vary_better", "Better is", ""),
    ("ana_vary_counts_not", "not judged by it", ""),
    ("ana_vary_least_best", "less", ""),
    ("ana_vary_most_best", "more", ""),
    ("f_ana_vary_weight", "Weight", ""),
    ("f_ana_vary_worked_out", "Worked out: name = formula", ""),
    ("f_ana_vary_worked_out_why", "Not read", ""),
    (
        "ana_vary_formula_form",
        "Type a name, = and a formula; names with spaces stand between ` signs",
        "",
    ),
    ("f_ana_vary_drop_formula", "Take this formula out", ""),
    ("ana_vary_no_such_result", "this design does not give it", ""),
    ("ana_of_list_largest", "largest", ""),
    ("ana_of_list_least", "smallest", ""),
    ("ana_of_list_last", "last", ""),
    ("f_ana_vary_one", "The chosen design", ""),
    ("f_ana_vary_finer", "Compute it on a finer mesh", ""),
    ("f_ana_vary_chart", "Chart", ""),
    ("ana_vary_no_chart", "No design gives this result", ""),
    (
        "ana_vary_out_of_date",
        "The design or the case changed since: Compute makes the table again",
        "",
    ),
    ("ana_solution_quality", "Solution Quality", ""),
    (
        "prompt_ana_solution_quality",
        "Read what was found; click a place to see it, then Refine here",
        "",
    ),
    ("f_ana_solution_verdict", "Verdict", ""),
    ("ana_grade_good", "Good: nothing speaks against these results", ""),
    ("ana_grade_look", "Look at it: see what is marked below", ""),
    (
        "ana_grade_bad",
        "Do not use: these results are not right yet",
        "",
    ),
    ("f_ana_findings", "What was found", ""),
    ("f_ana_next_steps", "What to do next", ""),
    ("f_ana_judged_bodies", "Bodies", ""),
    ("f_ana_judged_modes", "Modes", ""),
    ("ana_col_field_error", "Error (%)", ""),
    ("ana_col_jump", "Largest jump", ""),
    ("ana_col_too_high", "Too high by up to (%)", ""),
    ("ana_col_remainder_percent", "Remainder (%)", ""),
    ("ana_col_what", "What", ""),
    ("ana_col_element_size", "Element", ""),
    ("f_ana_solution_colour", "Colours", ""),
    ("ana_colour_error", "Share of the error (%)", ""),
    ("ana_colour_jump", "Jump of the stress", ""),
    ("ana_colour_stress", "Von Mises of each element", ""),
    ("f_ana_spots", "Where to look", ""),
    ("ana_spot_error", "much of the error", ""),
    ("ana_spot_jump", "stress jumps", ""),
    ("ana_spot_shape", "bad shape, high stress", ""),
    ("f_ana_refine_here", "Refine here", ""),
    (
        "ana_note_refined_here",
        "The mesh gets finer there: run Compute to see what it changes",
        "",
    ),
    ("err_ana_no_spot", "Choose a place in the list first", ""),
    ("f_ana_judge", "Judge this study", ""),
    (
        "err_ana_quality_no_mesh",
        "The mesh of the solution is not in memory: run Compute, then try again",
        "",
    ),
    (
        "ana_find_error",
        "The estimated error of the whole field is {}",
        "",
    ),
    (
        "ana_find_balance",
        "Loads and reactions differ by {}, which is {}",
        "",
    ),
    (
        "ana_find_energy",
        "The energy of the loads and that in the part differ by {}",
        "",
    ),
    (
        "ana_find_jump",
        "At the highest stress it jumps by {} from element to element, {} of it",
        "",
    ),
    (
        "ana_find_shape",
        "Elements of a bad shape lie where the stress is high",
        "",
    ),
    ("ana_find_sliding", "{} slides", ""),
    ("ana_find_partly_open", "{} opens in part", ""),
    ("ana_find_open", "{} has opened: nothing touches", ""),
    ("ana_find_pressure", ", up to {} between the faces", ""),
    ("ana_find_gap", ", up to {} apart", ""),
    (
        "ana_find_frequency",
        "The frequencies are too high by up to {} (mode {})",
        "",
    ),
    (
        "ana_find_remainder",
        "The energies of strain and movement differ by up to {} (mode {})",
        "",
    ),
    (
        "ana_find_mass",
        "The modes move {} of the mass along X, {} along Y and {} along Z",
        "",
    ),
    (
        "ana_next_refine",
        "Make the mesh finer, or let Compute refine it until the error is small",
        "",
    ),
    (
        "ana_next_refine_there",
        "Choose the place below and press Refine here, then Compute again",
        "",
    ),
    (
        "ana_next_balance",
        "Compute again with parabolic elements; if it stays, look for supports that hardly hold the part and for very stiff beside very soft bodies",
        "",
    ),
    (
        "ana_next_sharp",
        "Round the corner as it will be made, or read the stress a little away from it",
        "",
    ),
    (
        "ana_next_sliding",
        "Is it meant to slide? If not, add friction, a bolt or a pin",
        "",
    ),
    (
        "ana_next_open",
        "Is it meant to open? If not, look at the direction of the load and the tightening of the bolts",
        "",
    ),
    (
        "ana_next_modes",
        "Ask for more modes before these are used for a response to shaking",
        "",
    ),
    ("f_ana_trend", "Has it settled?", ""),
    ("f_ana_trend_chart", "Stress over the number of elements", ""),
    ("f_ana_effective_mass", "Periods and moving masses", ""),
    ("f_ana_mode_pairs", "Modes beside each other", ""),
    ("ana_col_other_mode", "There", ""),
    ("ana_col_alike", "Alike (%)", ""),
    ("f_ana_directions", "Directions", ""),
    ("ana_dir_straight", "Along X, Y, Z", ""),
    ("ana_dir_round_x", "Radial, tangential, axial about X", ""),
    ("ana_dir_round_y", "Radial, tangential, axial about Y", ""),
    ("ana_dir_round_z", "Radial, tangential, axial about Z", ""),
    ("f_ana_axis_system", "Axis system", ""),
    ("ana_course_sketch", "Along the lines of a sketch", ""),
    ("f_ana_path_sketch", "Sketch", ""),
    ("prompt_ana_path_sketch", "Choose the sketch the path runs along", ""),
    ("ana_trend_limit", "Where it goes", ""),
    (
        "ana_trend_unknown",
        "{}: the meshes are too alike to tell whether it has settled",
        "",
    ),
    ("ana_trend_settled", "{}: it has settled", ""),
    (
        "ana_trend_changing",
        "{}: it still changes with the mesh",
        "",
    ),
    (
        "ana_trend_unbounded",
        "{}: it grows with every finer mesh and has no true value",
        "",
    ),
    ("ana_trend_because", "It lies at {}", ""),
    ("ana_trend_goes_to", "It goes to about {}, give or take {}", ""),
    (
        "ana_cause_corner",
        "a sharp inner corner ({} degrees of material)",
        "",
    ),
    ("ana_cause_support", "the border of a support", ""),
    ("ana_cause_material", "the border between two materials", ""),
    ("ana_hand", "Compare with Hand Calculation", ""),
    (
        "prompt_ana_hand",
        "Choose the formula and check its values; click the part to compare at that place",
        "",
    ),
    ("f_ana_hand_kind", "Formula", ""),
    ("f_ana_hand_inputs", "Values", ""),
    ("ana_col_input", "Value of", ""),
    ("ana_col_value", "Value", ""),
    ("ana_col_from", "From", ""),
    ("ana_from_typed", "typed", ""),
    ("ana_from_design", "the design", ""),
    ("ana_from_example", "an example: type yours", ""),
    ("f_ana_hand_propose", "Take the proposed values again", ""),
    ("f_ana_hand_place", "Compared at", ""),
    (
        "ana_hand_at_largest",
        "the largest value of the case; click the part for another place",
        "",
    ),
    ("f_ana_hand_largest", "Compare the largest value", ""),
    ("f_ana_hand_results", "Results", ""),
    ("ana_col_result", "Result", ""),
    ("ana_col_by_hand", "By hand", ""),
    ("ana_col_computed", "Computed", ""),
    ("ana_col_difference", "Difference (%)", ""),
    ("f_ana_hand_verdict", "What it means", ""),
    ("f_ana_hand_doubts", "Does not hold here", ""),
    ("f_ana_hand_formula", "Written out", ""),
    ("f_ana_hand_source", "Source", ""),
    ("f_ana_hand_assumes", "It assumes", ""),
    (
        "ana_hand_unknown",
        "This formula is not known to this version: choose another one",
        "",
    ),
    ("ana_hand_bad_value", "{}: this value cannot be used", ""),
    (
        "ana_hand_no_case",
        "These values do not go together, such as a bore wider than the outside",
        "",
    ),
    (
        "ana_hand_nothing_to_compare",
        "Only by hand: there is no result that is up to date with a value for it",
        "",
    ),
    (
        "ana_hand_agrees",
        "They agree: {} % apart at most, and up to {} % is usual",
        "",
    ),
    (
        "ana_hand_expected",
        "{} % apart; up to {} % is usual. This is to be expected: the formula takes something for granted that does not hold here",
        "",
    ),
    (
        "ana_hand_examples",
        "{} % apart; up to {} % is usual. Some values are only examples: type those of your part",
        "",
    ),
    (
        "ana_hand_differs",
        "{} % apart; up to {} % is usual. Look at the place compared, the supports, the loads and their units, then at the mesh",
        "",
    ),
    (
        "err_ana_hand_value",
        "Type a number, with a unit if it is not the one shown",
        "",
    ),
    ("ana_design_not_computed", "not computed", ""),
    ("ana_design_limit", "Limit", ""),
    ("ana_first_frequency", "First frequency", ""),
    ("f_ana_vary_limit", "Limit", ""),
    ("f_ana_vary_search", "Find", ""),
    ("f_ana_vary_found", "Found", ""),
    (
        "ana_vary_found_at",
        "{} = {} keeps the limit with {}; {} does not, with {}",
        "",
    ),
    (
        "ana_found_all",
        "Every value of the range keeps the limit; nearest to it is {}, with {}",
        "",
    ),
    (
        "ana_found_none",
        "No value of the range keeps the limit; nearest to it is {}, with {}",
        "",
    ),
    ("ana_found_failed", "Not found: the design with {} fails: {}", ""),
    ("ana_found_no_result", "The cases do not give this result", ""),
    ("err_ana_vary_none", "Choose a parameter to vary first", ""),
    (
        "err_ana_vary_many",
        "These are too many designs: take fewer values",
        "",
    ),
    (
        "err_ana_vary_values",
        "Type numbers with ; between them, such as 2; 3; 4.5",
        "",
    ),
    (
        "err_ana_vary_one_value",
        "The range needs two different ends to look between",
        "",
    ),
    (
        "err_ana_vary_connection",
        "A number of the analysis cannot be that, or is gone",
        "",
    ),
    (
        "err_ana_vary_gone",
        "A parameter is no longer in the design: take it out of the list",
        "",
    ),
    (
        "err_ana_vary_formula",
        "The formula cannot be read or has no value: the dialog says why",
        "",
    ),
    (
        "err_ana_vary_sheet",
        "The table cannot be read: the dialog says why",
        "",
    ),
    (
        "err_ana_vary_material",
        "Type names of materials of the library with ; between them",
        "",
    ),
    (
        "err_ana_vary_material_now",
        "Add the material the design has now to its list first",
        "",
    ),
    (
        "err_ana_vary_no_limit",
        "Give the chosen result a limit first",
        "",
    ),
    (
        "err_ana_vary_no_range",
        "Choose something with a range of numbers to look for its value",
        "",
    ),
    ("err_ana_vary_no_case", "Mark a case to compute", ""),
    ("err_ana_vary_no_row", "Choose a design in the table first", ""),
    (
        "err_ana_design_failed",
        "The model cannot be made with these values",
        "",
    ),
    (
        "err_ana_design_unfinished",
        "The model was not updated to its end: a limit of time, or a stop",
        "",
    ),
    (
        "err_ana_design_closed",
        "Open the part first: its values can only change while it is open",
        "",
    ),
    (
        "err_ana_design_read_only",
        "The part is read-only: its values cannot change",
        "",
    ),
    (
        "err_ana_design_value",
        "A value does not fit its parameter, or the parameter is gone",
        "",
    ),
];
