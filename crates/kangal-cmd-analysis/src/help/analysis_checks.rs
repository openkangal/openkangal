// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: other designs of what is analysed, and the checks of a
//! solution (docs/design/parameter-study.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[VARY, SOLUTION, RUNS, HAND, AGAINST_WARP];

const VARY: ToolHelp = ToolHelp {
    id: "ana_vary",
    summary: en("Computes the cases for several values of anything: dimensions, loads, settings, element sizes, materials; judges the designs by any result, and finds the value at which one reaches a limit."),
    when: en("To see how any result follows a thickness, a load or a material, to find the lightest design that keeps every limit, or the thinnest wall that still holds."),
    steps: &[
        en("Click Parameter Study. Type a part of the name into Find by name, and click what is to be varied."),
        en("Set where its values begin and end and how many there are, type a list, or let it follow from the others by a formula. Click more to vary several. Materials are clicked in the library below, or typed by name."),
        en("Judge the designs: click a result, say what it is at most or at least, and whether less or more of it is better."),
        en("Click Compute. The table fills design by design; the best one has a star, and a design that is refused says why and by how much. Cancel keeps the finished ones."),
        en("Click a row to read everything it gave. Compute it on a finer mesh shows how far its numbers still move; Give these values to the model changes the design, and undo takes it back."),
        en("Say what matters lays a course through the designs, foretells each one from the others alone, and says whether to believe it. Then it ranks the inputs by how much of the change of the chosen result each causes; Show changes to the result over each input, or to the designs foretold."),
        en("Show also puts the inputs anywhere: click one, move its slider, and read the result there with its band; another input can have a line for each value. Designs as points shows them all; click a point to choose its design. What goes together sets every input and result beside the chosen one."),
        en("Scatter: click an input and say how it scatters from part to part. How many fail? draws parts like the chosen design and counts those that break a limit. Find the best design that stays good weighs the mean against the spread; compute what it finds."),
        en("Measured on real parts: read a table whose heads name the inputs that were known and the results that were measured. Find the unknown inputs then looks for the ones the table does not name, such as a film, a friction or a stiffness."),
        en("Find looks between the ends of the chosen range for the value at which the chosen result reaches its limit."),
    ],
    inputs: &[
        en("Dimensions, counts and user parameters of the design that no formula sets; the numbers of loads, restraints, studies, meshes and connections; the material of a study or a body. A number that does nothing as the analysis is, such as a load that follows a table, is not offered. Bolts tightened alike are varied together."),
        en("Which designs: every value with every other, together row by row, or a plan of the ranges. A star moves each input alone; corners take every end with every other, or a part of them; corners and star, or the middles of the edges, are enough for a square law; an even spread has as many designs as you type. The number of designs stands below before anything is computed, with what the plan cannot tell."),
        en("Designs from a table: a file whose first line names what is varied, as a saved table has it, and a line for each design."),
        en("Formula: the names of the others with numbers and units, such as `Pad.1 Length` / 10 + 1 mm. Worked out makes a result the same way: Stiffness = 100 N / Displacement."),
        en("What matters: the smooth course follows any bend, the straight one and the square law need fewer designs. An input without its mark does not count. More designs left out at once make the test harder."),
        en("Must hold: a relation between inputs, such as Bore < Width - 2 mm. Designs that break it are not computed."),
        en("Scatter: evenly so far to each side, normally with one spread, skewed for what is never below 0, or by the weakest place with a shape. The inputs scatter independently of each other. The designs have to reach about three spreads beyond the design that is asked for."),
        en("The table of measurements: a line of heads, then a line for each measurement; a column named weight says how much a line counts. An empty cell was not measured."),
        en("The mesh follows the shape: all designs get the mesh of the design as it is, moved to their shape. They then differ by their shape and not by their meshes, and small changes of a result can be trusted. The worst element keeps at least the part of its quality you type; else the design is meshed anew, and its row says why."),
        en("Cases computed: shown when the analysis has several. The mark takes a case in or out."),
        en("Better is, and the weight: each result counts by where it lies between the best and the worst design that keeps the limits."),
    ],
    creates: en("A parameter study in the tree with its table and every number of every design; Save as a file writes them all. The design stays as it is until values are given to it."),
    shortcuts: NONE,
    tips: en("Where the mesh has no size of its own, all designs get that of the design as it is, so that they do not differ by their meshes; the dialog says it. The table stays right when one of its rows is given to the model. A sharp inner corner makes the largest stress follow the mesh and not the dimension: choose the stress away from false peaks there, or round the corner. Shares, the design that stays good and the values found back are read from the course and are as good as it is; nothing is said when it is not believed. Two unknown inputs that act only as a product cannot be told apart by any measurement, and the dialog names them. A band covers chance alone: when the computation leaves something out, the values found are wrong with a small band."),
    dev: Dev {
        code: "commands::vary::Vary, parameter_study::Bench",
        files: &[
            "crates/kangal-model/src/analysis/parameter_study.rs",
            "crates/kangal-model/src/analysis/analysis_numbers.rs",
            "crates/kangal-model/src/analysis/design_results.rs",
            "crates/kangal-core/src/workspace_design_trial.rs",
            "crates/kangal-cmd-analysis/src/parameter_study/mod.rs",
            "crates/kangal-cmd-analysis/src/parameter_study/search.rs",
            "crates/kangal-cmd-analysis/src/parameter_study/listing.rs",
            "crates/kangal-cmd-analysis/src/parameter_study/matters.rs",
            "crates/kangal-cmd-analysis/src/parameter_study/answers.rs",
            "crates/kangal-cmd-analysis/src/parameter_study/scattering.rs",
            "crates/kangal-cmd-analysis/src/parameter_study/measured.rs",
            "crates/kangal-model/src/analysis/design_plan.rs",
            "crates/kangal-model/src/analysis/design_scatter.rs",
            "crates/kangal-optimize/src/scatter/mod.rs",
            "crates/kangal-optimize/src/found_back.rs",
            "crates/kangal-optimize/src/plans/mod.rs",
            "crates/kangal-optimize/src/trust/mod.rs",
            "crates/kangal-cmd-analysis/src/commands/vary/mod.rs",
            "crates/kangal-cmd-analysis/src/commands/vary/choosing.rs",
            "crates/kangal-cmd-analysis/src/commands/vary/judging.rs",
            "crates/kangal-cmd-analysis/src/commands/vary/planning.rs",
            "crates/kangal-cmd-analysis/src/commands/vary/trusting.rs",
            "crates/kangal-cmd-analysis/src/commands/vary/answering.rs",
            "crates/kangal-cmd-analysis/src/commands/vary/relating.rs",
            "crates/kangal-cmd-analysis/src/commands/vary/scattering.rs",
        ],
        events: "run, select_row, set_field, set_text, press, ok",
        data: "Analysis::parameter_studies (analysis::ParameterStudy)",
        kernel: "kangal_analysis::compute",
        tests: &[
            "crates/kangal-commands/tests/analysis/session_parameter_study_tests.rs::a_thickness_is_varied_and_the_design_stays",
            "crates/kangal-commands/tests/analysis/session_what_matters_tests.rs::a_plan_tells_whether_height_or_force_matters",
            "crates/kangal-commands/tests/analysis/session_robust_design_tests.rs::parts_that_scatter_fail_as_the_formula_says",
            "crates/kangal-commands/tests/analysis/session_any_number_tests.rs::a_bar_follows_its_formula_over_load_and_length",
        ],
        notes: &["docs/design/parameter-study.md", "docs/design/scatter.md", "docs/format/kanalysis.md"],
    },
};

const RUNS: ToolHelp = ToolHelp {
    id: "ana_runs",
    summary: en("Shows how the values of a case went over its computations: as a table, as a curve, and by how much the last one differs from an earlier one."),
    when: en("To see what a change of the design, the loads or the mesh did, without writing the numbers down before every Compute."),
    steps: &[
        en("Compute a case, change something, and compute it again."),
        en("Click Values over Computations and choose the value. The curve and the change against the computation before show it."),
        en("Click a row to hold the last computation against that one; a second click lets it go."),
    ],
    inputs: &[
        en("Computations: a row for each, with the number of elements, every single number the case gives, the mass and the safety factor. A longer list, such as one value for each step, is not in it; of the modes the first twelve are."),
        en("Value: what the curve and the change are about."),
        en("Save as a file: the table for a spreadsheet."),
        en("Forget this one: takes the chosen row out. Forget those before: all before the chosen row, or all but the last one. Undo brings them back."),
    ],
    creates: en("Nothing. The numbers are kept with the case by every Compute, 100 computations at most; the report has the table when there are two or more."),
    shortcuts: NONE,
    tips: en("The same case computed twice without a change counts once. The numbers of an earlier computation say nothing of the part as it is now, and its pictures are not kept. Computations made before this version have no row. To try several values of a dimension in one go take Parameter Study."),
    dev: Dev {
        code: "commands::earlier_runs::EarlierRuns, run_tables",
        files: &[
            "crates/kangal-model/src/analysis/runs.rs",
            "crates/kangal-cmd-analysis/src/run_tables.rs",
            "crates/kangal-cmd-analysis/src/commands/earlier_runs.rs",
            "crates/kangal-cmd-analysis/src/analysis_run.rs",
        ],
        events: "run, select_row, press, ok",
        data: "Study::runs (analysis::StudyRun)",
        kernel: "",
        tests: &[
            "crates/kangal-commands/tests/analysis/session_runs_tests.rs::the_values_of_a_case_are_followed_over_its_computations",
        ],
        notes: &["docs/design/analysis-results-kept.md", "docs/format/kanalysis.md"],
    },
};

const SOLUTION: ToolHelp = ToolHelp {
    id: "ana_solution_quality",
    summary: en("Says whether the results of a case can be relied on, why, and what to do next."),
    when: en("After Compute, before a result is used. Mesh Quality looks at the shapes of the elements; this looks at what was computed on them."),
    steps: &[
        en("Click Solution Quality. The verdict is good, look at it, or do not use; the list says what was found."),
        en("Choose Colours to see the error of each element or the jumps of the stress on the part."),
        en("Click a row of Where to look: the view turns to the place."),
        en("Click a row of Highest places: which of the highest stresses belong to the model and not to the part. Is this peak real? computes the case again on two meshes made finer only there."),
        en("Press Refine here for a finer mesh around the marked place, then run Compute again."),
    ],
    inputs: &[
        en("Error: the estimated error of the field, in percent of its energy. The error of a stress at one place can be larger."),
        en("Balance and energy: what is left between loads and reactions, and between the work of the loads and the energy in the part."),
        en("Jump: how far the stress differs from one element to the next. Between good elements it is small."),
        en("Highest places: at most ten, with what lies there (a sharp inner corner or the border of a support) and what finer meshes said: real, with a value and how far it may be off; still changing; or no limit. Kinds of study without an estimate of their error have this list too."),
        en("Heat and flow: what is not balanced, the error of the heat flux and of the steps in time, and whether the flow settled."),
        en("Modes: by how much each frequency may be too high, what is left between strain and movement, and the mass the modes move."),
    ],
    creates: en("Nothing, unless Refine here is pressed: that adds a size region to the mesh. What finer meshes said is kept with the solution; the mesh and the results stay as they are."),
    shortcuts: NONE,
    tips: en("At a sharp inner corner or the border of a clamp the stress grows with every finer mesh. No mesh gives its value: round the corner, or use the largest stress away from false peaks, which Results, Sensor, Report and the design graph give beside the largest one. Borders of connections between bodies are not looked at."),
    dev: Dev {
        code: "commands::solution::SolutionQuality, solution_quality::Quality",
        files: &[
            "crates/kangal-analysis/src/judge.rs",
            "crates/kangal-cmd-analysis/src/solution_quality/mod.rs",
            "crates/kangal-cmd-analysis/src/solution_quality/findings.rs",
            "crates/kangal-cmd-analysis/src/solution_quality/peaks.rs",
            "crates/kangal-cmd-analysis/src/solution_quality/places.rs",
            "crates/kangal-cmd-analysis/src/solution_quality/trend.rs",
            "crates/kangal-cmd-analysis/src/solution_quality/trial.rs",
            "crates/kangal-cmd-analysis/src/commands/solution/mod.rs",
            "crates/kangal-cmd-analysis/src/commands/solution/high.rs",
            "crates/kangal-analysis/src/false_peaks.rs",
        ],
        events: "run, select_row, set_field, press, ok",
        data: "Analysis::studies (Study::solution), LocalSize::region",
        kernel: "kangal_analysis::Meshed::judge, kangal_fe::error",
        tests: &[
            "crates/kangal-commands/tests/analysis/session_solution_quality_tests.rs::a_clamped_bar_is_judged_and_refined_at_a_place",
        ],
        notes: &["docs/design/solution-quality.md", "docs/design/error-estimate.md"],
    },
};

const HAND: ToolHelp = ToolHelp {
    id: "ana_hand",
    summary: en("Holds a computed case against a formula from a textbook."),
    when: en("Before a result is relied on: a beam, a plate, a cylinder or a hole that comes close to the part shows whether loads, units and supports are as meant."),
    steps: &[
        en("Click Compare with Hand Calculation and choose the formula."),
        en("Check the values: they are proposed from the part, its material and the loads. Type over those that are not right; an empty cell takes the proposed one again."),
        en("Click the part where the results are to be compared, or leave it at the largest value."),
        en("Read the difference and what it means. OK keeps it below the case; it follows the design and is part of the report."),
    ],
    inputs: &[
        en("Formula: bar, beam and its first frequency, shaft, round and rectangular plate, hole in a plate, thick cylinder, press fit, spinning disc, bolt, column, ball on a face, one mass on a spring, a piece that flies against a sheet; of heat a wall, tube or ball it goes through, a fin or pin, a body that cools, a thick body with a new surface temperature."),
        en("From: typed; the design; or an example, which has to be typed over."),
        en("Does not hold here: what the formula takes for granted and these values break."),
    ],
    creates: en("A hand calculation in the tree, below its case. The numbers are worked out anew whenever they are shown."),
    shortcuts: NONE,
    tips: en("The largest stress of a part often lies at a support or a corner the formula does not know. Click a place away from it to compare what the formula is about."),
    dev: Dev {
        code: "commands::hand::Hand, hand_check::work",
        files: &[
            "crates/kangal-handcalc/src/lib.rs",
            "crates/kangal-model/src/analysis/hand_check.rs",
            "crates/kangal-cmd-analysis/src/hand_check/mod.rs",
            "crates/kangal-cmd-analysis/src/hand_check/proposed.rs",
            "crates/kangal-cmd-analysis/src/commands/hand/mod.rs",
        ],
        events: "run, set_field, set_field_text, click_sub, press, ok",
        data: "Analysis::hand_checks (analysis::HandCheck)",
        kernel: "kangal_handcalc::Formula::solve",
        tests: &[
            "crates/kangal-commands/tests/analysis/session_hand_check_tests.rs::a_cantilever_agrees_with_its_formula",
        ],
        notes: &["docs/design/hand-calculation.md", "docs/format/kanalysis.md"],
    },
};

const AGAINST_WARP: ToolHelp = ToolHelp {
    id: "ana_against_warp",
    summary: en("Puts the printed part into its document bent the other way, so that it warps into the wanted shape; or in the shape it must have before its loads. For a tool: the room of a mould against the warping of its part, or the sheet as corrected press tools close on it."),
    when: en("When supports and the way up alone do not keep the warping small enough; or when a part is drawn as it is under its loads and is to be made; or before the faces of a mould or of press tools are cut."),
    steps: &[
        en("Compute a Printing study first, a Mould Filling one with Warping of the cold part, a Forming one with Correct the tools for springback, or a Nonlinear Static one with Drawn as it is under its loads."),
        en("Click Bend Against Warping, leave the factor at 1, and click OK."),
        en("The part has a new Mesh.n: check it, then export and print that one. Of a mould it is the shape of its room; of a press it is in the part of the blank, and its two sides are the faces of punch and die."),
    ],
    inputs: &[
        en("Bent back by the warping times: 1 moves every point of the skin against its whole way. Large warping does not answer in proportion: switch on Bend it against its warping in the printing study, which corrects in rounds; its shape is then taken, and 1 takes it as it is. The shape before the loads is taken as it is too, and so are the corrected press tools, which the study found in rounds; 0 gives the sheet between the drawn ones."),
        en("Given as: the skin of the study's mesh, or the faces of the part, each bent as a whole. Faces stay as many as they were and can be exported to a machine; how far they are off the shape is told; a pressed sheet comes as a mesh only. They come as a closed surface in a cage whose points can still be moved."),
    ],
    creates: en("Mesh.n in the open part, with the skin of the case's mesh, or Deform.n with its faces; one undo step there, undone together with one of the analysis."),
    shortcuts: NONE,
    tips: en("A bent hole is no longer quite round nor square to its face: cut it anew where it has to fit. The skin is as fine as the mesh of the study. The strain of a layer must be fitted to a test piece of the same machine: a wrong strain bends the part by the wrong amount. Of a mould it is one step, without rounds: the even shrinkage is not in it (the study says how much larger the mould has to be), and one body is taken, without runners. The study compares the whole part laid on the wanted one as well as it goes, not as it hangs or lies under its weight, and a measured part cannot be given to it yet. A sheet that was cut has an open rim."),
    dev: Dev {
        code: "commands::against_warp::AgainstWarp, GivenFeature",
        files: &[
            "crates/kangal-cmd-analysis/src/commands/against_warp.rs",
            "crates/kangal-cmd-analysis/src/commands/against_tool.rs",
            "crates/kangal-core/src/workspace_given_feature.rs",
        ],
        events: "run, set_field f_ana_against_times (Number), f_ana_against_as (Choice), f_ana_cases (List: a row), ok",
        data: "FeatureKind::Mesh or FeatureKind::Deform (a cage) in the analysed part",
        kernel: "kangal_kernel::deform::deformed_by, when the part is built",
        tests: &[
            "crates/kangal-commands/tests/analysis/session_printing_tests.rs::a_printed_bar_is_bent_against_its_warping",
            "crates/kangal-commands/tests/analysis/session_moulding_tests.rs::a_mould_is_bent_against_the_warping_of_its_part",
            "crates/kangal-commands/tests/analysis/session_forming_tests.rs::the_sheet_between_corrected_tools_goes_into_its_part",
        ],
        notes: &["docs/design/additive.md", "docs/design/sheet-forming.md"],
    },
};
