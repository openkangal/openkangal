// SPDX-License-Identifier: AGPL-3.0-or-later
//! Adjoint in the window: its command, words, help and icon.

use super::compute;
use crate::analysis::ADJOINT;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &ADJOINT,
    engine: Engine::Solutions(compute),
    entries: None,
    create: |_| study(&ADJOINT),
    loads: &[],
    group: "tb_ana_shape",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_adjoint", CASE)],
};

/// A wall, pushed out in one place and in at another.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.08, 0.55),
            (0.24, 0.5),
            (0.38, 0.42),
            (0.54, 0.5),
            (0.7, 0.58),
            (0.92, 0.5),
        ],
    ),
    Stroke::Line(Plain, &[(0.08, 0.88), (0.92, 0.88)]),
    Stroke::Arrow(Accent, (0.36, 0.38), (0.36, 0.1)),
    Stroke::Arrow(Accent, (0.7, 0.2), (0.7, 0.52)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_adjoint", "Adjoint", ""),
    (
        "prompt_ana_case_adjoint",
        "Choose the computed study and the result to change, then OK",
        "",
    ),
    (
        "map_ask_adjoint",
        "Where should the surface move to improve a result?",
        "",
    ),
    ("ana_feed_solved", "Computed study", ""),
    ("f_ana_feed_solved", "Of the study", ""),
    (
        "ana_missing_solved",
        "the study whose result is to change",
        "",
    ),
    ("f_ana_adjoint_result", "Result", ""),
    ("ana_adjoint_stress", "largest stress", ""),
    ("ana_adjoint_displacement", "displacement", ""),
    ("ana_adjoint_compliance", "compliance", ""),
    ("ana_stage_slopes", "how it changes with the dimensions", ""),
    ("ana_adjoint_highest_temperature", "highest temperature", ""),
    ("ana_adjoint_temperature", "temperature of a place", ""),
    ("ana_adjoint_frequency", "natural frequency", ""),
    ("ana_adjoint_pressure_loss", "pressure loss of a flow", ""),
    ("ana_adjoint_wall_force", "force of a flow on the walls", ""),
    ("ana_adjoint_mass", "mass", ""),
    ("ana_adjoint_stress_near", "largest stress of a region", ""),
    ("ana_adjoint_reaction", "force of a support", ""),
    ("ana_adjoint_load_factor", "load factor of buckling", ""),
    (
        "ana_adjoint_mean_temperature",
        "mean temperature of the part",
        "",
    ),
    ("ana_adjoint_unevenness", "unevenness of the outflow", ""),
    ("ana_adjoint_swirl", "swirl of the outflow", ""),
    (
        "ana_adjoint_wall_moment",
        "moment of a flow on the walls",
        "",
    ),
    (
        "ana_adjoint_outflow_temperature",
        "mean temperature of the outflow",
        "",
    ),
    (
        "ana_adjoint_uneven_temperature",
        "unevenness of the outflow's temperature",
        "",
    ),
    (
        "ana_adjoint_hottest_wall",
        "hottest place of the walls of a flow",
        "",
    ),
    ("ana_adjoint_wall_heat", "heat the walls give a flow", ""),
    ("f_ana_adjoint_near", "Radius of the region", ""),
    ("f_ana_adjoint_tolerance", "General tolerance", ""),
    ("ana_adjoint_fine", "ISO 2768 fine", ""),
    ("ana_adjoint_medium", "ISO 2768 medium", ""),
    ("ana_adjoint_coarse", "ISO 2768 coarse", ""),
    (
        "f_ana_adjoint_checked",
        "Check by computing again, the first",
        "",
    ),
    ("f_ana_adjoint_others", "Loads and material too", ""),
    ("f_ana_adjoint_checked_table", "Checked By Real Steps", ""),
    ("f_ana_adjoint_others_table", "Loads And Material", ""),
    ("ana_col_adjoint_tolerance", "Tolerance", ""),
    ("ana_col_adjoint_within", "Change within it", ""),
    ("ana_col_adjoint_step", "Step", ""),
    ("ana_col_adjoint_told", "Told, with 1 more", ""),
    ("ana_col_adjoint_seen", "Computed, with 1 more", ""),
    ("ana_col_adjoint_holds", "Holds up to", ""),
    ("ana_col_adjoint_verdict", "Verdict", ""),
    ("ana_col_adjoint_value", "Value", ""),
    (
        "ana_field_how_alike",
        "How clear it is (%, low: do not trust)",
        "",
    ),
    ("f_ana_adjoint_place", "At", ""),
    (
        "ana_adjoint_place_largest",
        "the place with the most now",
        "",
    ),
    ("ana_adjoint_place_given", "a place given", ""),
    ("f_ana_adjoint_place_x", "Place X", ""),
    ("f_ana_adjoint_place_y", "Place Y", ""),
    ("f_ana_adjoint_place_z", "Place Z", ""),
    ("f_ana_adjoint_mode", "Mode", ""),
    ("f_ana_adjoint_way_x", "Along X", ""),
    ("f_ana_adjoint_way_y", "Along Y", ""),
    ("f_ana_adjoint_way_z", "Along Z", ""),
    ("f_ana_adjoint_beside", "A second result", ""),
    ("ana_adjoint_beside_nothing", "none", ""),
    ("ana_adjoint_beside_held", "stays as it is", ""),
    ("ana_adjoint_beside_added", "is added with a weight", ""),
    ("f_ana_adjoint_second", "Second result", ""),
    ("f_ana_adjoint_second_x", "Second along X", ""),
    ("f_ana_adjoint_second_y", "Second along Y", ""),
    ("f_ana_adjoint_second_z", "Second along Z", ""),
    ("f_ana_adjoint_weight", "Weight of the second", ""),
    ("f_ana_adjoint_aim", "It should become", ""),
    ("ana_adjoint_smaller", "smaller", ""),
    ("ana_adjoint_larger", "larger", ""),
    (
        "f_ana_adjoint_radius",
        "Radius of the hump (0: from the surface)",
        "",
    ),
    ("f_ana_adjoint_parameters", "Parameters to try, at most", ""),
    ("f_ana_adjoint_table", "Parameters", ""),
    ("ana_col_parameter_now", "Now", ""),
    ("ana_col_change_of_one", "Change with 1 more", ""),
    ("ana_col_change_unit", "Unit", ""),
    ("ana_col_change_of_percent", "Change with 1 % more", ""),
    ("ana_col_change_of_way", "Change per mm of movement", ""),
    ("ana_col_make_it", "Make it", ""),
    ("ana_col_adjoint_doubt", "Note", ""),
    ("ana_adjoint_now", "Result now", ""),
    ("ana_adjoint_strongest", "Largest change per mm outward", ""),
    ("ana_adjoint_radius", "Radius of the hump", ""),
    (
        "ana_field_change_per_mm",
        "Change per mm outward (unit of the result)",
        "",
    ),
    ("ana_field_percent_per_mm", "Change per mm outward (%)", ""),
    (
        "ana_field_way_to_go",
        "Way to go (% of the strongest place)",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/adjoint.rs",
    "crates/kangal-cmd-analysis/src/forms/adjoint/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/adjoint.rs",
    "crates/kangal-analysis/src/adjoint/mod.rs",
    "crates/kangal-fe/src/adjoint/mod.rs",
    "crates/kangal-field/src/sensitivity.rs",
    "crates/kangal-field/src/two_results.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_adjoint",
    summary: en("Shows for every place of the surface, and for every parameter of the design, how a result of a computed study changes when it moves."),
    when: en("When a study is computed and the result is not good enough: it says where to add or take away material and which dimension to change, without trying one design after the other."),
    steps: &[
        en("Compute the study whose result is to change."),
        en("Click Adjoint and choose that study, or drag Adjoint onto the study map and draw the wire from it."),
        en("Choose the result and whether it should become smaller or larger, and click OK."),
        en("Click Compute. Results shows the change per mm outward in colours, the way to go as arrows, and the table of the parameters with the one that does most on top."),
        en("Change the part a little that way and compute both studies again."),
    ],
    inputs: &[
        en("Of the study: any study that is computed from the shape. Which results can be followed depends on its kind; one that cannot is refused by name when it is computed."),
        en("Result: of a static case the largest stress, that of a region, a displacement or the compliance (the work of the forces: small for a stiff part), for one part and for joined bodies; for one part also the force of a support and the load factor of buckling, and all of it when a steady study of heat makes it warm; of a buckling case the load factor; of a steady study of heat of one part the highest temperature, that of a place or the mean; of a frequency case of one part a natural frequency; of a flow through a part the pressure loss from the inlets to the open ends, how unevenly it leaves there or how strongly it turns there, of a flow around a part the force on its walls along X, Y, Z or their moment about the line along X, Y, Z through a place; of a flow with heat also how warm and how evenly warm it leaves, the hottest place of its walls and the heat they give; of every study the mass."),
        en("At: a displacement, a temperature or the region of a stress is taken where it is largest now, or at the point of the mesh nearest to X, Y, Z; a support is the first one, or the one nearest to it."),
        en("Mode: the number of the frequency or of the way it buckles, 1 for the lowest. Modes with nearly the same frequency are followed by their mean."),
        en("A second result: with stays as it is, the map and the table say how the first gets better while the second does not change, to first order: the drag at the same lift, the largest stress at the same mass. Is added with a weight follows the first and so many times the second as one number, in the unit of the first; a negative weight makes the second go the other way. Both are results of the same study; they share the place, the region and the mode, a force has a way of its own."),
        en("It should become smaller or larger: turns the arrows and the advice, not the numbers."),
        en("Radius of the hump: the numbers are for a smooth hump, 1 mm high, that ends this far from its middle. A larger one shows broad trends, a smaller one more detail."),
        en("Parameters to try, at most: 0 leaves the table out. For each one two copies of the design are made; nothing is solved for them."),
            en("General tolerance: how far a dimension may be off by ISO 2768-1; the table says what that does to the result."),
            en("Check by computing again: so many parameters from the top of the table are really made a little larger and smaller and computed. The table Checked By Real Steps sets both numbers side by side, with a verdict and how far the straight line holds. It takes three computations for each."),
            en("Loads and material too: every number of the loads and supports, and stiffness, density and expansion of the material, 1 % more and less, computed again."),
    ],
    creates: en("Adjoint.n with its solution; one undo step. The part does not change."),
    shortcuts: NONE,
    tips: en("The numbers hold for small steps. Outward is out of the material: in a passage it makes the passage narrower. Whole numbers, such as a count of holes, have no small step and are left out. How clear it is shows where parts of the surface answer against each other, as beside a sharp corner: no way to go is drawn there. What the engine held as it is stands under the result. A flow has to be steady, of a liquid or a slow gas, and it has to settle. In a turbulent one the eddies follow the walls too, with the usual or the tunable equations; the change is then that of this model, which itself can be off by a tenth to a third where a flow leaves its wall. Flat cells along the walls are not taken for it. When a laminar flow refines until its numbers stand, its cells are made smaller here where this one result cares for them, and the remarks tell how far off it may still be; a turbulent flow and a result of its heat are refused then. A wheel may turn in the flow: its blades are told like any wall, while the space that turns with them stays. Heat must be carried only: a fluid that rises where it is warm, or heat that runs through the bodies, is refused. A static case may have forces, pressures, liquids, weight, spin and an even warming; one with a bearing load, a moment, an elastic or moving support or a refined mesh is refused in words. Between joined bodies the faces they touch at stay; faces that part under the load are refused. At a sharp inner corner and where the part is held the stress has no limit, and so neither has its change: round the corner first."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, ADJOINT); forms::adjoint -> engines::adjoint::of -> kangal_field::Sensitivity", FILES, "Analysis::studies (analysis::Study)"),
}];
