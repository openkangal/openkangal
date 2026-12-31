// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blade Passage study in the window: its commands, words, help and icons.

use super::PassageEngine;
use crate::analysis::PASSAGE;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &PASSAGE,
    engine: Engine::Own(&PassageEngine),
    entries: None,
    create: |_| study(&PASSAGE),
    loads: &[|_| load(PASSAGE.loads[0]), |_| load(PASSAGE.loads[1])],
    group: "tb_ana_passage",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_passage", CASE),
        ("ana_still_body", STILL),
        ("ana_blade_row", ROW),
    ],
};

/// Two blades with the way of the fluid between them.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.3, 0.12), (0.34, 0.36), (0.52, 0.62)]),
    Stroke::Line(Plain, &[(0.6, 0.12), (0.64, 0.36), (0.82, 0.62)]),
    Stroke::Arrow(Accent, (0.46, 0.08), (0.5, 0.34)),
    Stroke::Arrow(Accent, (0.56, 0.46), (0.76, 0.76)),
    Stroke::Arrow(Plain, (0.84, 0.9), (0.16, 0.9)),
];

/// A housing on the ground around a wheel.
const STILL: &[Stroke] = &[
    Stroke::Circle(Accent, (0.5, 0.42), 0.32),
    Stroke::Circle(Plain, (0.5, 0.42), 0.12),
    Stroke::Line(Accent, &[(0.28, 0.66), (0.2, 0.86)]),
    Stroke::Line(Accent, &[(0.72, 0.66), (0.8, 0.86)]),
    Stroke::Line(Plain, &[(0.08, 0.88), (0.92, 0.88)]),
];

/// Blades that lean one way, and behind them those of another row.
const ROW: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.12, 0.14), (0.38, 0.3)]),
    Stroke::Line(Plain, &[(0.12, 0.42), (0.38, 0.58)]),
    Stroke::Line(Plain, &[(0.12, 0.7), (0.38, 0.86)]),
    Stroke::Line(Accent, &[(0.6, 0.3), (0.86, 0.14)]),
    Stroke::Line(Accent, &[(0.6, 0.58), (0.86, 0.42)]),
    Stroke::Line(Accent, &[(0.6, 0.86), (0.86, 0.7)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_passage", "Blade Passage", ""),
    (
        "prompt_ana_case_passage",
        "Say how many blades the wheel has, how fast it turns and how much passes, then OK",
        "",
    ),
    (
        "map_ask_passage",
        "What pressure do a wheel or several rows of blades give at which flow, and what power do \
         they take?",
        "",
    ),
    ("tb_ana_passage", "BLADE PASSAGE", ""),
    ("ana_still_body", "Still Body", ""),
    ("ana_blade_row", "Blade Row", ""),
    (
        "f_ana_row_part",
        "Its speed over that of the case (0: it stands)",
        "",
    ),
    (
        "err_ana_no_passage_case",
        "Add a Blade Passage study first",
        "",
    ),
    ("f_ana_passage_blades", "Blades of the whole wheel", ""),
    ("f_ana_passage_speed", "Speed, by the right hand", ""),
    ("f_ana_passage_comes", "Fluid comes", ""),
    (
        "ana_passage_from_above",
        "From the plus side of the axis",
        "",
    ),
    (
        "ana_passage_from_below",
        "From the minus side of the axis",
        "",
    ),
    ("f_ana_passage_leaves", "Fluid leaves", ""),
    ("ana_passage_along", "Along the axis", ""),
    ("ana_passage_outwards", "Outwards", ""),
    ("f_ana_passage_fluid", "Fluid", ""),
    (
        "f_ana_passage_flow",
        "Flow of the whole wheel, m\u{b3}/h",
        "",
    ),
    ("f_ana_passage_points", "Flows computed", ""),
    ("f_ana_passage_lowest", "From, % of the flow", ""),
    ("f_ana_passage_highest", "To, % of the flow", ""),
    (
        "f_ana_passage_swirl",
        "It comes turning with the wheel by",
        "",
    ),
    (
        "f_ana_passage_gap",
        "Gap from the blades to the pipe, without a housing",
        "",
    ),
    (
        "f_ana_passage_before",
        "Room before the wheel, in its radius",
        "",
    ),
    (
        "f_ana_passage_behind",
        "Room behind the wheel, in its radius",
        "",
    ),
    ("f_ana_passage_hub", "The hub goes on before and behind", ""),
    ("f_ana_passage_table", "Flows", ""),
    (
        "f_ana_passage_rises",
        "Rise of the pressure over the flow",
        "",
    ),
    ("f_ana_passage_efficiencies", "Efficiency over the flow", ""),
    ("ana_passage_fast_air", "Air that is pressed together", ""),
    ("ana_passage_burnt_gas", "Burnt gas, pressed together", ""),
    ("f_ana_passage_lines", "Speeds computed, for a map", ""),
    ("f_ana_passage_slowest", "Slowest, % of the speed", ""),
    ("f_ana_passage_warm_walls", "The walls take heat", ""),
    ("f_ana_passage_wall_warmth", "Temperature of the walls", ""),
    ("ana_passage_heat", "Heat from the walls to the gas", ""),
    ("f_ana_passage_rows", "Rows of blades", ""),
    ("ana_col_row", "Row", ""),
    ("ana_col_row_blades", "Blades", ""),
    ("f_ana_passage_map", "Map of the machine", ""),
    ("ana_col_map_speed", "Speed", ""),
    ("ana_col_map_ratio", "Pressure ratio, above 1", ""),
    ("ana_col_map_efficiency", "Efficiency, 0 to 1", ""),
    (
        "f_ana_passage_total",
        "Total pressure in front, absolute",
        "",
    ),
    ("f_ana_passage_warmth", "Total temperature in front", ""),
    (
        "f_ana_passage_back",
        "Pressure behind over total in front",
        "",
    ),
    ("f_ana_passage_back_least", "Begin with", ""),
    ("ana_passage_mass", "Mass flow, kg/s", ""),
    ("ana_passage_ratio", "Ratio of the total pressures", ""),
    ("ana_passage_warmer", "Total temperature rises by", ""),
    ("ana_col_passage_flow", "Flow, m\u{b3}/h", ""),
    ("ana_passage_rise", "Rise of the total pressure", ""),
    (
        "ana_passage_rise_static",
        "Rise from total to static pressure",
        "",
    ),
    ("ana_passage_head", "Head, m", ""),
    ("ana_passage_power", "Power to the fluid", ""),
    ("ana_passage_torque", "Torque of the fluid on the wheel", ""),
    ("ana_passage_efficiency", "Efficiency, %", ""),
    (
        "ana_passage_leaves_at",
        "Leaves turning with the wheel by",
        "",
    ),
    ("ana_passage_thrust", "Push of the fluid along the axis", ""),
    ("ana_passage_tip_speed", "Speed of the blade tips", ""),
    ("ana_passage_power_number", "Power number", ""),
    ("ana_passage_flow_number", "Flow number", ""),
    (
        "f_ana_passage_gap_cells",
        "Cells across the gap over the blades",
        "",
    ),
    ("f_ana_passage_shares", "By shares of the flow", ""),
    ("ana_col_share", "Of the flow, % from inside", ""),
    ("ana_col_radius_before", "Radius before", ""),
    ("ana_col_radius_behind", "Radius behind", ""),
    ("ana_col_total_before", "Total pressure before", ""),
    ("ana_col_total_behind", "Total pressure behind", ""),
    ("ana_col_warm_before", "Total temperature before", ""),
    ("ana_col_warm_behind", "Total temperature behind", ""),
    ("ana_col_angle_before", "Angle before", ""),
    ("ana_col_angle_behind", "Angle behind", ""),
    (
        "ana_col_turned_before",
        "Radius times speed around before, m\u{b2}/s",
        "",
    ),
    (
        "ana_col_turned_behind",
        "Radius times speed around behind, m\u{b2}/s",
        "",
    ),
    ("ana_col_slows", "Speed behind over before, in the row", ""),
    ("ana_col_row_loss", "Loss of the row", ""),
    ("f_ana_passage_holes", "Rows of holes", ""),
    ("ana_col_holes", "Holes", ""),
    ("ana_col_blowing", "Blowing ratio", ""),
    ("ana_col_push", "Largest momentum ratio", ""),
    ("ana_col_slot", "Width of a slot of the same area", ""),
    ("ana_col_hole_cells", "Cell over diameter", ""),
    ("f_ana_passage_round_blade", "Pressure round the blade", ""),
    (
        "f_ana_passage_round_blade_mach",
        "Speed over that of sound round the blade",
        "",
    ),
    ("ana_col_along_blade", "Along the axis, % of the blade", ""),
    ("ana_col_blade_pressure", "Pressure coefficient", ""),
    ("ana_col_blade_mach", "Mach number without losses", ""),
    (
        "ana_passage_found_again",
        "Of the power found again behind, %",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/passage.rs",
    "crates/kangal-cmd-analysis/src/forms/passage/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/passage/groups.rs",
    "crates/kangal-analysis/src/flow/ring/mod.rs",
    "crates/kangal-analysis/src/flow/ring/rows.rs",
    "crates/kangal-flow/src/region.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_passage",
        summary: en("Adds a case that computes the flow through a wheel of equal blades in one of its passages: rise of the pressure, power and efficiency over the flow."),
        when: en("For fans, pumps, propellers in a pipe, stirrers in a round vessel and rows of vanes. Also for several standing and turning rows one behind the other. One passage takes a small part of the time of the whole wheel."),
        steps: &[
            en("Draw the whole wheel with all of its blades, its axis along X, Y or Z through the origin; Bladed Wheel makes one."),
            en("Click Blade Passage, type the number of blades, the speed and the flow, say where the fluid comes from and leaves, and click OK."),
            en("With a housing drawn as a body of its own click Still Body and a face of it."),
            en("With more than one row draw each as a body of its own and click Blade Row and a face of it; what no one names is the row of the case itself."),
            en("Click Compute. For the curves of the wheel type more than one flow."),
        ],
        inputs: &[
            en("Blades of the whole wheel: a turn by one blade must bring the wheel onto itself. With short blades between long ones count the pairs."),
            en("Speed, by the right hand about the plus side of the axis; negative: the other way. 0: vanes that stand."),
            en("Fluid comes from the plus or minus side; it leaves along the axis, or outwards as from a pump wheel. Outwards needs a housing that reaches beyond the rim; behind the wheel a wall stands level with its back."),
            en("Fluid: water or air at 20 \u{b0}C, or own density and viscosity, for tips below some 100 m/s in a gas. Beyond that take air that is pressed together: it comes from a total pressure and temperature, and the pressure behind the wheel decides how much passes. Burnt gas is that of a fuel with more air than it needs; it is no longer burning, and takes more heat the warmer it is."),
            en("Speeds computed: more than one gives the lines of a map. Flows go down with the speed, a pressure rise with its square. Results lists the map in the order and the units in which a machine of the Flow Network study takes it."),
            en("The walls take heat: the gas is computed beside walls of one temperature, and a Steady Heat study can take what it does to them, by place."),
            en("Flow of the whole wheel, and how many flows are computed from which to which part of it."),
            en("It comes turning with the wheel by: the angle an earlier wheel or row of vanes leaves it with. Results tells the angle behind the last row."),
            en("Gap from the blades to a round pipe around them; it counts when no housing is drawn. 0 for a wheel with a ring."),
            en("Room before and behind the wheel, in its radius, and whether the hub goes on there as a shaft."),
            en("Cells across the gap over the blades: 4 are the least that show what passes over them, 8 to 16 tell how much; each doubling costs many more cells."),
            CELLS,
        ],
        creates: en("Blade Passage.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The housing must be round about the axis: a scroll is not seen, nor are vanes around a wheel the fluid leaves outwards. A Blowing Wall on faces of the blades lays a film of cooler gas on them, evenly or out of rows of holes; it needs a gas that is pressed together. Results also tells what a builder of blades reads: angles, totals and losses by shares of the flow, and the pressure round the blade at 10, 50 and 90 % of its height. The power leaves out the friction on the outer sides of the discs and in seals. Thin Layers of the mesh are not for its cells: halve the cells at walls more often instead. Far below the flow a wheel is made for, its flow stalls and swings: such points are marked as doubtful."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, PASSAGE); forms::passage -> kangal_analysis::flow::{compute_ring, compute_rows}", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_still_body",
        summary: en("Marks the body around a wheel that does not turn."),
        when: en("When the housing of a fan or pump is drawn: its gap and its shape then count."),
        steps: &[en("Click any face of the housing and click OK.")],
        inputs: &[
            en("Case: which Blade Passage study it goes into; asked for only when there are several."),
            en("Faces: one of each body that stands still."),
        ],
        creates: en("Still Body.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Every body without this mark turns with the wheel. Vanes that stand are no Still Body but a Blade Row with the speed 0."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_blade_row",
        summary: en("Makes a body a row of blades of its own, in front of the wheel of the case or behind it."),
        when: en("For standing vanes before or behind a wheel, and for stages of standing and turning rows one behind the other."),
        steps: &[
            en("Click a face of the row, type how many blades it has and how fast it turns, and click OK."),
            en("Add one for each further row. Their order follows from where they are."),
        ],
        inputs: &[
            en("Case: which Blade Passage study it goes into; asked for only when there are several."),
            en("Faces: one of each body of the row."),
            en("Blades of the whole row: a turn by one blade must bring the row onto itself."),
            en("Its speed over that of the case: 0 for vanes that stand, 1 with the wheel, -1 against it, 0.5 half as fast."),
        ],
        creates: en("Blade Row.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Between two rows a gap all around is needed; halfway in it the means over the turn go on to the next row, single wakes do not. Two rows on one hub have to be two bodies. A Still Body goes round all rows."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_analysis::flow::compute_rows", FILES, "Study::loads (Load::Form)"),
    },
];

const CELLS: crate::help::Text =
    en("Cells: coarse, usual or fine, or a size; and how often those at walls are halved.");
