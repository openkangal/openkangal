// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unbalance Response study in the window: its commands, words, help and icons.

use super::UnbalanceEngine;
use crate::analysis::UNBALANCE;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &UNBALANCE,
    engine: Engine::Mesh(&UnbalanceEngine),
    entries: None,
    create: |_| study(&UNBALANCE),
    loads: &[|_| load(UNBALANCE.loads[0]), |_| load(UNBALANCE.loads[1])],
    group: "tb_ana_unbalance",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_unbalance", CASE),
        ("ana_unbalance", MASS),
        ("ana_rotor_blow", BLOW),
    ],
};

/// A shaft that swings with its wheel, between two bearings.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Accent,
        &[
            (0.08, 0.62),
            (0.3, 0.46),
            (0.5, 0.4),
            (0.7, 0.46),
            (0.92, 0.62),
        ],
    ),
    Stroke::Closed(
        Plain,
        &[(0.42, 0.14), (0.58, 0.14), (0.58, 0.66), (0.42, 0.66)],
    ),
    Stroke::Closed(Plain, &[(0.08, 0.66), (0.0, 0.84), (0.16, 0.84)]),
    Stroke::Closed(Plain, &[(0.92, 0.66), (0.84, 0.84), (1.0, 0.84)]),
    Stroke::Dot(Accent, (0.5, 0.2), 0.05),
];

/// A wheel seen along its axis with a mass at its rim.
const MASS: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.54), 0.36),
    Stroke::Circle(Plain, (0.5, 0.54), 0.06),
    Stroke::Dot(Accent, (0.72, 0.32), 0.09),
    Stroke::Arrow(Accent, (0.54, 0.5), (0.94, 0.1)),
];

/// A shaft between two bearings that is hit.
const BLOW: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.04, 0.66), (0.96, 0.66)]),
    Stroke::Closed(Plain, &[(0.14, 0.7), (0.06, 0.88), (0.22, 0.88)]),
    Stroke::Closed(Plain, &[(0.86, 0.7), (0.78, 0.88), (0.94, 0.88)]),
    Stroke::Arrow(Accent, (0.5, 0.08), (0.5, 0.6)),
    Stroke::Line(Accent, &[(0.3, 0.4), (0.4, 0.54)]),
    Stroke::Line(Accent, &[(0.7, 0.4), (0.6, 0.54)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_unbalance", "Unbalance Response", ""),
    (
        "prompt_ana_case_unbalance",
        "Say how fast the shaft runs, then OK",
        "",
    ),
    (
        "map_ask_unbalance",
        "How far does a shaft swing when it is not balanced, and what do its bearings carry?",
        "",
    ),
    ("tb_ana_unbalance", "UNBALANCE", ""),
    ("ana_unbalance", "Unbalance", ""),
    (
        "ana_missing_unbalance",
        "a mass off the axis (Unbalance)",
        "",
    ),
    (
        "err_ana_no_unbalance_case",
        "Add an Unbalance Response study first",
        "",
    ),
    ("f_ana_unbalance_running", "Running speed", ""),
    ("f_ana_feed_left", "Unbalance left behind by", ""),
    ("f_ana_unbalance_most", "Computed up to", ""),
    ("f_ana_unbalance_steps", "Speeds computed", ""),
    (
        "f_ana_unbalance_room",
        "Free way around the shaft (0: not said)",
        "",
    ),
    ("f_ana_unbalance_passes", "The speed", ""),
    ("ana_unbalance_standing", "Is held", ""),
    ("ana_unbalance_even", "Changes evenly", ""),
    ("ana_unbalance_table", "Goes by a table", ""),
    ("f_ana_unbalance_from", "From", ""),
    ("f_ana_unbalance_to", "To", ""),
    ("f_ana_unbalance_seconds", "In", ""),
    (
        "f_ana_course_run",
        "Speed over the time: s and 1/min in each row",
        "",
    ),
    ("f_ana_course_run_chart", "Speed over the time", ""),
    ("f_ana_course_run_from", "Speed over the time from", ""),
    ("f_ana_unbalance_base", "What it stands on is shaken", ""),
    ("f_ana_unbalance_base_pull", "Highest acceleration", ""),
    (
        "f_ana_unbalance_base_angle",
        "Its direction around the shaft",
        "",
    ),
    ("f_ana_unbalance_base_start", "It begins at", ""),
    ("f_ana_unbalance_base_length", "One half wave takes", ""),
    ("f_ana_unbalance_base_waves", "Half waves", ""),
    ("ana_rotor_blow", "Blow on Shaft", ""),
    ("f_ana_rotor_blow_force", "Highest force", ""),
    (
        "f_ana_rotor_blow_angle",
        "Its direction around the shaft",
        "",
    ),
    ("f_ana_rotor_blow_start", "It begins at", ""),
    ("f_ana_rotor_blow_length", "It takes", ""),
    ("ana_run_swing", "Largest swing on the way", ""),
    ("ana_run_at", "At the speed", ""),
    ("ana_run_time", "At the time", ""),
    ("ana_run_force", "Largest bearing force on the way", ""),
    ("f_ana_unbalance_run_table", "Bearings on the way", ""),
    ("ana_col_run_force", "Largest force", ""),
    ("ana_axis_run_time", "Time", ""),
    ("f_ana_unbalance_run_swing", "Swing over the time", ""),
    (
        "f_ana_unbalance_run_force",
        "Bearing forces over the time",
        "",
    ),
    ("f_ana_unbalance_run_speed", "Speed over the time", ""),
    ("f_ana_unbalance_given", "Given by", ""),
    ("ana_unbalance_amount", "Mass times distance", ""),
    ("ana_unbalance_grade", "Balance quality grade", ""),
    (
        "f_ana_unbalance_amount",
        "Mass times distance, g\u{b7}mm",
        "",
    ),
    ("f_ana_unbalance_grade", "Grade G, mm/s", ""),
    ("f_ana_unbalance_angle", "Angle around the shaft", ""),
    ("ana_running_swing", "Swing at the running speed", ""),
    (
        "ana_running_force",
        "Largest bearing force at the running speed",
        "",
    ),
    ("ana_worst_swing", "Largest swing", ""),
    ("ana_worst_speed", "At this speed", ""),
    ("ana_rotor_mass", "Mass of the rotor", ""),
    ("f_ana_unbalance_bearings", "Bearings", ""),
    ("f_ana_unbalance_shown", "Speeds of the pictures", ""),
    ("ana_col_running_swing", "Swing when running", ""),
    ("ana_col_running_force", "Force when running", ""),
    ("ana_col_most_force", "Largest force", ""),
    ("ana_col_most_at", "At the speed", ""),
    ("ana_col_shown_speed", "Speed", ""),
    ("ana_col_shaft_swing", "Swing of the shaft", ""),
    ("ana_col_bearing_force", "Force of the bearing", ""),
    ("ana_axis_unbalance_speed", "Speed", ""),
    ("f_ana_unbalance_swing_chart", "Swing over the speed", ""),
    (
        "f_ana_unbalance_force_chart",
        "Bearing forces over the speed",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/unbalance.rs",
    "crates/kangal-cmd-analysis/src/forms/unbalance/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/rotor/mod.rs",
    "crates/kangal-rotor/src/unbalance.rs",
    "crates/kangal-cmd-analysis/src/forms/unbalance/passage.rs",
    "crates/kangal-rotor/src/run_up/mod.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_unbalance",
        summary: en("Adds a case that computes how far a shaft swings and what its bearings carry when masses are off its axis, over the speed."),
        when: en("After a Rotor Dynamics study has shown the critical speeds: it says how large the motion is there and when running, and which balance quality is good enough."),
        steps: &[
            en("Click Unbalance Response, type the running speed, and click OK."),
            en("Mark the seats with Shaft Bearing and, when they are bodies of their own, the wheels with Wheel."),
            en("Click Unbalance and pick a face of the wheel that is not balanced."),
            en("Click Compute, then look at the curves and the bearings in Results."),
        ],
        inputs: &[
            en("Unbalance left behind by: an Impact study in which a piece was let go. Its mass times distance acts where the piece was, on the other side; no Unbalance is needed then. The axis of that case must be that of the bearings."),
            en("Bearings stand on: a Condensed Part study of the housing or frame, held at its feet and with a kept place at each bearing. The housing then swings with the rotor; it is another body of the same analysis and does not turn."),
            en("Running speed: the pictures, forces and the verdict are those there."),
            en("Computed up to: the end of the curves; at least the running speed."),
            en("Speeds computed: evenly from rest on. The highest point next to the largest of them is looked for on its own."),
            en("Free way around the shaft: the gap between shaft or blades and housing; the largest swing up to the running speed is held against it."),
            en("The speed: held for the curves over the speed; or followed over the time, evenly from one speed to another or by a table of seconds and 1/min. On a quick way through a critical speed the shaft has no time to swing as far as it would there. A speed from a Flow Network can take the place of the table."),
            en("What it stands on is shaken: its acceleration is a sine of so many half waves across the shaft; one half wave is a jolt. The swing is then the way against the base. Only with a speed over the time; the same speed at both ends keeps it running evenly."),
        ],
        creates: en("Unbalance Response.n with its restraints, loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Without damping in the bearings the swing at a critical speed has no end. The shaft becomes a row of round beams, as in a Rotor Dynamics study. The picture is amplified; the numbers are the distance from the axis, half of what a gauge shows between its two ends."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, UNBALANCE); forms::unbalance -> kangal_rotor::Rotor::unbalance", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_unbalance",
        summary: en("Puts a mass off the axis of a turning shaft."),
        when: en("In every Unbalance Response study: for each wheel that is not balanced."),
        steps: &[en("Click a face of the wheel, type the unbalance, and click OK.")],
        inputs: &[
            en("Case: which unbalance study it goes into; asked for only when there are several."),
            en("Faces: the unbalance acts at their middle along the shaft."),
            en("Given by: mass times distance in g\u{b7}mm, or a balance quality grade: the grade over the running speed (rad/s) times the mass of the whole rotor; several given so share it evenly."),
            en("Angle around the shaft: only differences between several unbalances count."),
        ],
        creates: en("Unbalance.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Two equal ones on opposite sides at the two ends make a shaft wobble instead of swinging as a whole."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_rotor_blow",
        summary: en("Hits a turning shaft across its axis."),
        when: en("In an Unbalance Response study that is followed over the time: a rub, a cut that starts, a part that drops onto a roller."),
        steps: &[
            en("Set how the speed goes over the time in the study."),
            en("Click Blow on Shaft and a face, type the force and how long it lasts, and click OK."),
        ],
        inputs: &[
            en("Case: which study it goes into; asked for only when there are several."),
            en("Faces: it acts at their middle along the shaft."),
            en("Highest force: it comes and goes as half a sine."),
            en("Its direction around the shaft: counted from the same mark as the angle of an unbalance."),
            en("It begins at, It takes: on the time of the speed."),
        ],
        creates: en("Blow.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("One blow in a study. The mark stands still while the shaft turns, so when the blow meets the unbalance matters: try two moments a quarter turn apart."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); forms::unbalance::passage -> kangal_rotor::Rotor::run_up", FILES, "Study::loads (Load::Form)"),
    },
];
