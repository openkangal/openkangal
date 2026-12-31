// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving Field study in the window: its commands, words, help and icons.

use super::MovingEngine;
use crate::analysis::MOVING_FIELD;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &MOVING_FIELD,
    engine: Engine::Own(&MovingEngine),
    entries: None,
    create: |_| study(&MOVING_FIELD),
    // Magnets, stacks and bodies without currents are those of the other
    // magnetic studies.
    loads: &[
        |_| load(MOVING_FIELD.loads[0]),
        |_| load(MOVING_FIELD.loads[1]),
    ],
    group: "tb_ana_moving_field",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_moving_field", CASE),
        ("ana_timed_coil", COIL),
        ("ana_moving_body", BODY),
    ],
};

/// A core with its coil, and the armature it pulls.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.12, 0.44),
            (0.12, 0.9),
            (0.88, 0.9),
            (0.88, 0.44),
            (0.7, 0.44),
            (0.7, 0.72),
            (0.3, 0.72),
            (0.3, 0.44),
            (0.12, 0.44),
        ],
    ),
    Stroke::Closed(
        Plain,
        &[(0.12, 0.08), (0.88, 0.08), (0.88, 0.22), (0.12, 0.22)],
    ),
    Stroke::Arrow(Accent, (0.21, 0.24), (0.21, 0.42)),
    Stroke::Arrow(Accent, (0.79, 0.24), (0.79, 0.42)),
];

/// Turns, and a course that rises beside them.
const COIL: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.44), (0.22, 0.08), (0.3, 0.44)]),
    Stroke::Line(Plain, &[(0.3, 0.44), (0.42, 0.08), (0.5, 0.44)]),
    Stroke::Line(Plain, &[(0.5, 0.44), (0.62, 0.08), (0.7, 0.44)]),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.92),
            (0.3, 0.92),
            (0.4, 0.68),
            (0.6, 0.58),
            (0.92, 0.56),
        ],
    ),
];

/// A block with its way between two ends.
const BODY: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.32, 0.3), (0.68, 0.3), (0.68, 0.7), (0.32, 0.7)]),
    Stroke::Line(Plain, &[(0.08, 0.16), (0.08, 0.84)]),
    Stroke::Line(Plain, &[(0.92, 0.16), (0.92, 0.84)]),
    Stroke::Arrow(Accent, (0.5, 0.5), (0.9, 0.5)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_moving_field", "Moving Field", ""),
    (
        "prompt_ana_case_moving_field",
        "Say how the values run over time and where the room ends, then OK",
        "",
    ),
    (
        "map_ask_moving_field",
        "How fast does a relay or valve close, what does a brake hold, what happens when a coil \
         is switched?",
        "",
    ),
    ("tb_ana_moving_field", "Moving field", ""),
    ("ana_timed_coil", "Coil over Time", ""),
    ("ana_moving_body", "Moving Body", ""),
    ("ana_missing_timed_coil", "a Coil over Time or a Magnet", ""),
    (
        "err_ana_no_moving_field",
        "Add a Moving Field study first",
        "",
    ),
    ("f_ana_timed_fed", "The coil is on", ""),
    ("ana_timed_voltage", "a voltage", ""),
    ("ana_timed_current", "a current", ""),
    ("f_ana_timed_volts", "Voltage", ""),
    ("f_ana_timed_outside", "Resistance outside of the coil", ""),
    ("f_ana_timed_amperes", "Current in one turn", ""),
    ("f_ana_mover_along", "It moves along", ""),
    ("f_ana_mover_how", "How", ""),
    ("ana_moving_free", "free between two ends", ""),
    ("ana_moving_speed", "at a given speed", ""),
    ("f_ana_mover_speed", "Speed", ""),
    ("f_ana_moving_mass", "Mass (0: from the materials)", ""),
    ("f_ana_moving_weight", "Its weight pulls along -Z", ""),
    ("f_ana_moving_load", "Force that stays, along the way", ""),
    (
        "f_ana_moving_stiffness",
        "Spring back to where it is drawn, N/mm",
        "",
    ),
    ("f_ana_moving_damping", "Damper, N s/mm", ""),
    ("f_ana_moving_low", "Its way ends at", ""),
    ("f_ana_moving_high", "and at", ""),
    (
        "f_ana_moving_back",
        "Part of its speed it comes back from an end with",
        "",
    ),
    ("f_ana_mover_way", "Computed", ""),
    ("ana_moving_by_field", "as a field over time", ""),
    ("ana_moving_by_tables", "by tables of steady fields", ""),
    ("f_ana_moving_course", "All coils", ""),
    ("ana_moving_constant", "have their value from 0 s on", ""),
    ("ana_moving_sine", "follow a sine", ""),
    ("ana_moving_table", "follow a table", ""),
    ("f_ana_mover_frequency", "Frequency", ""),
    (
        "f_ana_moving_parts",
        "s and part of the value, in pairs",
        "",
    ),
    ("ana_axis_moving_part", "Part of the value", ""),
    ("f_ana_moving_end", "Until", ""),
    ("f_ana_moving_within", "A step may be off by this part", ""),
    ("f_ana_moving_ways", "Places on the way", ""),
    ("f_ana_moving_currents", "Currents at each", ""),
    ("ana_col_moving_most", "Largest current", ""),
    ("ana_col_moving_last", "Current at the end", ""),
    ("f_ana_moving_hits", "Blows at the ends", ""),
    ("ana_col_moving_speed", "Speed", ""),
    ("f_ana_moving_rows", "The course", ""),
    ("ana_col_moving_way", "Way", ""),
    ("ana_col_moving_pull", "Force along the way", ""),
    ("f_ana_moving_forces", "Forces at the end", ""),
    ("ana_chart_moving_way", "Way over time", ""),
    ("ana_chart_moving_speed", "Speed over time", ""),
    ("ana_chart_moving_current", "Currents over time", ""),
    ("ana_chart_moving_pull", "Force of the field over time", ""),
    ("ana_chart_moving_heat", "Heat of the currents in metal", ""),
    ("ana_moving_lands", "It lands after", ""),
    ("ana_moving_lands_with", "with", ""),
    ("ana_moving_way", "Way at the end", ""),
    ("ana_moving_fastest", "Highest speed", ""),
    ("ana_moving_pull", "Largest force of the field", ""),
    ("ana_moving_current", "Largest current in a turn", ""),
    ("ana_mover_heat", "Heat in the metal", ""),
    ("ana_moving_mass", "Mass that moves", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/moving_field.rs",
    "crates/kangal-cmd-analysis/src/forms/moving_field/mod.rs",
    "crates/kangal-analysis/src/electro/timed.rs",
    "crates/kangal-electro/src/magnetic/time/run.rs",
    "crates/kangal-electro/src/magnetic/time/step.rs",
    "crates/kangal-electro/src/magnetic/time/tables.rs",
];
const ON_FACES: &str = "commands::analysis_supports::OnFaces (What::Load(Load::Form))";

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_moving_field",
        summary: en("Adds a study of a magnetic field over time: coils that are switched, the currents they drive in metal, and a body that moves."),
        when: en("For relays, valves and lifting magnets that close, for brakes by currents in metal, magnets that fall through pipes, plates that are pushed up. For currents that only alternate Alternating Field is faster; machines that turn belong into Electric Machine."),
        steps: &[
            en("Draw the coil, the iron and the body that moves with a gap on every side. Draw the moving body near the middle of its way when the way is long against the gap."),
            en("Click Moving Field, say how the values of the coils run and until when, and click OK."),
            en("Add a Coil over Time, a Magnet or both, and a Moving Body; without one all stand still."),
            en("Click Compute and read when it lands, the curves over time and the pictures of the end in Results."),
        ],
        inputs: &[
            en("Computed: as a field over time counts the currents in the metal. By tables steady fields at some places and currents are computed first, then the course in no time: for one coil on a voltage, without magnets and without those currents."),
            en("All coils: from 0 s on at their value, as a sine, or as a table of times and parts of the value. Two rows at one time are a jump."),
            en("A step may be off by: smaller is slower and closer; 0.001 is a good start."),
            en("Places and currents of the tables: more where iron gets full."),
            en("Room: as in Magnetic Field. The body may slide along a flat side, not move against one."),
        ],
        creates: en("Moving Field.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The mesh of the room is stretched behind the body and not made anew: the result says how far that goes, and the course ends there. Leave a gap of a coat at the closed end, 0.05 mm or more. In a half or quarter model give mass, force and spring of the part that is drawn. No Eddy Currents and Stack of Sheets keep currents out of a body."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, MOVING_FIELD); forms::moving_field -> kangal_analysis::electro::compute_timed, compute_pull", FILES, "Study::curve, Analysis::studies"),
    },
    ToolHelp {
        id: "ana_timed_coil",
        summary: en("Makes a coil of wire of a body, on a voltage or a current that runs over time."),
        when: en("In a Moving Field study, for every coil. On a voltage its current rises slowly and falls when the body moves; that is what a relay does."),
        steps: &[
            en("Click a flat end or a round face of the coil. The current runs right-handed about that axis."),
            en("Say what it is on, type value and turns and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Voltage or current: the value the course of the study counts from. The current is that in one turn."),
            en("Resistance outside of the coil: of the source and the leads. That of the coil follows from its material, turns and part of metal."),
            en("Turns, and the part of the section that is metal."),
        ],
        creates: en("Coil over Time.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The wire is taken as thin: no currents go around in it. A ring of metal without a coil on it is a short circuit by itself."),
        dev: dev(ON_FACES, FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_moving_body",
        summary: en("Lets bodies move together along a line, by the force of the field or at a given speed."),
        when: en("In a Moving Field study, for the armature of a relay, the plunger of a valve, a magnet that falls, a plate that is pushed."),
        steps: &[
            en("Click a face of every body that moves with it, a coil or magnet on it too."),
            en("Choose the direction, free or a speed, type the ends of the way and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Mass: 0 takes it from the materials and shapes of the bodies."),
            en("Force that stays: along the way, below 0 against it; a spring that is tight at the start goes here. The spring adds its stiffness times the way."),
            en("Ends of the way: from where it is drawn. At an end it comes back with a part of its speed, 0.1 to 0.3 for steel on steel, or rests while it is pressed there."),
        ],
        creates: en("Moving Body.n in the loads of the case; one undo step. There is one in a study."),
        shortcuts: NONE,
        tips: en("It may not touch bodies that stand still. It does not turn. A gap that closes to a tenth of what is drawn is about as far as the mesh can follow."),
        dev: dev(ON_FACES, FILES, "Study::loads (Load::Form)"),
    },
];
