// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Response study in the window: its commands, words, help and icons.

use super::ResponseEngine;
use crate::analysis::WHEEL_RESPONSE;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &WHEEL_RESPONSE,
    engine: Engine::Mesh(&ResponseEngine),
    entries: None,
    create: |_| study(&WHEEL_RESPONSE),
    // Sector Cuts are those of the Wheel Vibration study.
    loads: &[
        |_| load(WHEEL_RESPONSE.loads[0]),
        |_| load(WHEEL_RESPONSE.loads[1]),
        |_| load(WHEEL_RESPONSE.loads[3]),
        |_| load(WHEEL_RESPONSE.loads[4]),
    ],
    group: "tb_ana_wheel_response",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_wheel_response", CASE),
        ("ana_loads_around", AROUND),
        ("ana_unequal_sector", UNEQUAL),
        ("ana_blade_stream", STREAM),
        ("ana_wave_damping", DAMPED),
    ],
};

/// A wheel and the peak of its swing.
const CASE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.28, 0.66), 0.2),
    Stroke::Dot(Plain, (0.28, 0.66), 0.04),
    Stroke::Line(
        Accent,
        &[
            (0.4, 0.9),
            (0.58, 0.82),
            (0.68, 0.56),
            (0.74, 0.1),
            (0.8, 0.56),
            (0.88, 0.82),
            (0.98, 0.88),
        ],
    ),
];

/// A wheel between loads that push on it from all around.
const AROUND: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.2),
    Stroke::Arrow(Accent, (0.5, 0.04), (0.5, 0.26)),
    Stroke::Arrow(Accent, (0.96, 0.5), (0.74, 0.5)),
    Stroke::Arrow(Accent, (0.5, 0.96), (0.5, 0.74)),
    Stroke::Arrow(Accent, (0.04, 0.5), (0.26, 0.5)),
];

/// Spokes of which one is longer than the others.
const UNEQUAL: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.62), 0.12),
    Stroke::Line(Accent, &[(0.5, 0.5), (0.5, 0.04)]),
    Stroke::Line(Plain, &[(0.61, 0.57), (0.84, 0.46)]),
    Stroke::Line(Plain, &[(0.57, 0.72), (0.72, 0.92)]),
    Stroke::Line(Plain, &[(0.43, 0.72), (0.28, 0.92)]),
    Stroke::Line(Plain, &[(0.39, 0.57), (0.16, 0.46)]),
];

/// Leaning blades with the stream between them.
const STREAM: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.3, 0.1), (0.7, 0.34)]),
    Stroke::Line(Plain, &[(0.3, 0.66), (0.7, 0.9)]),
    Stroke::Arrow(Accent, (0.04, 0.24), (0.4, 0.44)),
    Stroke::Arrow(Accent, (0.52, 0.5), (0.96, 0.76)),
];

/// A swing that dies out.
const DAMPED: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.04, 0.5), (0.96, 0.5)]),
    Stroke::Line(
        Accent,
        &[
            (0.04, 0.5),
            (0.16, 0.08),
            (0.34, 0.82),
            (0.52, 0.28),
            (0.68, 0.64),
            (0.82, 0.42),
            (0.96, 0.52),
        ],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_wheel_response", "Wheel Response", ""),
    (
        "prompt_ana_case_wheel_response",
        "Say how many equal sectors the part has and between which speeds it turns, then OK",
        "",
    ),
    (
        "map_ask_wheel_response",
        "How far does a part of equal sectors swing when it turns past loads that stand around \
         it, and does it last?",
        "",
    ),
    ("tb_ana_wheel_response", "WHEEL RESPONSE", ""),
    ("ana_loads_around", "Loads Around", ""),
    ("ana_unequal_sector", "Unequal Sector", ""),
    (
        "ana_missing_around",
        "loads that stand around the part (Loads Around, or Blade Stream with vanes)",
        "",
    ),
    (
        "err_ana_no_wheel_response",
        "Add a Wheel Response study first",
        "",
    ),
    ("f_ana_wrs_sectors", "Sectors of the whole part", ""),
    ("f_ana_wrs_axis", "Axis of turning through the origin", ""),
    ("f_ana_wrs_slowest", "Slowest speed", ""),
    ("f_ana_wrs_fastest", "Fastest speed", ""),
    ("f_ana_wrs_speeds", "Speeds computed", ""),
    ("f_ana_wrs_modes", "Motions with each number of waves", ""),
    ("f_ana_wrs_damping", "Damping, % of the critical one", ""),
    (
        "f_ana_wrs_spread",
        "Spread between sectors, % of the frequency",
        "",
    ),
    ("f_ana_wrs_wheels", "Parts computed with this spread", ""),
    (
        "f_ana_wrs_endures",
        "Reversed stress endured (0: from the material)",
        "",
    ),
    (
        "f_ana_wrs_tensile",
        "Tensile strength (0: from the material)",
        "",
    ),
    ("f_ana_wrs_shown", "Resonances worked out, at most", ""),
    ("f_ana_wrs_count", "How many stand around", ""),
    ("f_ana_wrs_acts", "They push", ""),
    ("ana_wrs_into", "Into the faces", ""),
    ("ana_wrs_along", "Along the axis", ""),
    ("ana_wrs_around", "Around the axis", ""),
    ("f_ana_wrs_pressure", "Swinging part of the pressure", ""),
    ("f_ana_wrs_harmonics", "Multiples of their number", ""),
    ("f_ana_wrs_kept", "Each next one has this part", ""),
    ("f_ana_wrs_sector", "Number of the sector", ""),
    ("f_ana_wrs_off", "Swings faster alone by, %", ""),
    ("ana_blade_stream", "Blade Stream", ""),
    ("ana_wave_damping", "Wave Damping", ""),
    (
        "f_ana_bst_along",
        "Speed along the axis at the fastest turning",
        "",
    ),
    ("f_ana_bst_turned", "It comes turned with the wheel by", ""),
    ("f_ana_bst_density", "Density", ""),
    ("f_ana_bst_sound", "Speed of sound", ""),
    ("f_ana_bst_strips", "Strips of the blade", ""),
    ("f_ana_bst_vanes", "Vanes ahead of the wheel (0: none)", ""),
    ("f_ana_bst_deep", "Speed lost in their wakes, %", ""),
    ("f_ana_bst_wide", "Width of a wake", ""),
    ("f_ana_bst_harmonics", "Multiples of their number", ""),
    (
        "f_ana_wdp_rows",
        "Waves, way (1 with the turning, -1 against, 0 both), damping %",
        "",
    ),
    (
        "ana_axis_wdp_waves",
        "Waves, against the turning below 0",
        "",
    ),
    ("ana_wrs_least_damping", "Least damping of a wave, %", ""),
    ("f_ana_wrs_damped", "Least damped waves", ""),
    ("ana_col_wrs_damping", "Damping, %", ""),
    ("ana_col_wrs_mean_damping", "Mean over all waves, %", ""),
    (
        "f_ana_wrs_damping_chart",
        "Damping over the step from blade to blade",
        "",
    ),
    (
        "ana_axis_wrs_step",
        "Step, degrees (above 0: with the turning)",
        "",
    ),
    ("ana_wrs_used_field", "Endurance used", ""),
    ("ana_wrs_stress", "Largest swinging stress", ""),
    ("ana_wrs_swing", "Largest swing", ""),
    ("ana_wrs_speed", "At this speed", ""),
    ("ana_wrs_standing", "Largest standing stress", ""),
    ("ana_wrs_safety", "Safety against endless swinging", ""),
    ("ana_wrs_more", "Worst sector over an equal one", ""),
    ("ana_wrs_known_most", "Known limit of that", ""),
    ("f_ana_wrs_met", "Resonances", ""),
    ("ana_col_wrs_order", "Times a turn", ""),
    ("ana_col_wrs_waves", "Waves", ""),
    ("ana_col_wrs_runs", "Runs", ""),
    ("ana_col_wrs_number", "Number", ""),
    ("ana_col_wrs_speed", "At the speed", ""),
    ("ana_col_wrs_frequency", "Frequency", ""),
    ("ana_col_wrs_swing", "Swing", ""),
    ("ana_col_wrs_stress", "Swinging stress", ""),
    ("ana_col_wrs_more", "Worst over equal", ""),
    ("ana_col_wrs_safety", "Safety", ""),
    ("f_ana_wrs_met_chart", "Where loads meet motions", ""),
    ("ana_axis_wrs_speed", "Speed", ""),
    (
        "f_ana_wrs_goodman",
        "Swinging over standing stress (Goodman)",
        "",
    ),
    ("ana_axis_wrs_mean", "Standing stress", ""),
    (
        "f_ana_wrs_scatter",
        "Share of the parts that swing no more than so",
        "",
    ),
    ("ana_axis_wrs_share", "Share of the parts", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/wheel_response.rs",
    "crates/kangal-cmd-analysis/src/forms/wheel_response/mod.rs",
    "crates/kangal-analysis/src/structure/wheel_response/mod.rs",
    "crates/kangal-response/src/round/mod.rs",
];

const STREAM_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/blade_stream.rs",
    "crates/kangal-cmd-analysis/src/forms/wheel_response/stream.rs",
    "crates/kangal-analysis/src/structure/wheel_response/stream.rs",
    "crates/kangal-response/src/stream/mod.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_wheel_response",
        summary: en("Adds a case that computes how far a part of equal sectors swings, and how high its stress gets, when it turns past loads that stand around it."),
        when: en("For fans, pumps, turbines, gears, brake discs and every other part that repeats around an axis: when a Wheel Vibration study shows that something meets one of its motions, this says whether it lasts there."),
        steps: &[
            en("Draw one sector of the part and click Wheel Response; type the number of sectors and the speeds, and click OK."),
            en("Click Sector Cuts and pick the faces the sector was cut out along, on both sides."),
            en("Click Loads Around, pick the faces that are pushed, and say how many such loads stand around the part."),
            en("Hold the bore with a restraint, for example Directions around its face, and click Compute."),
        ],
        inputs: &[
            en("Sectors of the whole part: as many as it has equal pieces."),
            en("Slowest and fastest speed: the resonances between them are looked for."),
            en("Speeds computed: the frequencies are worked out at each and follow a curve between them; more when they bend much."),
            en("Motions with each number of waves: the lowest ones."),
            en("Damping: of every motion. The swing at a resonance goes with one over it: measure it when you can. Parts of one piece have a few hundredths to tenths of a percent; blades in slots more. What a stream does comes on top with Blade Stream; Wave Damping gives single waves their own."),
            en("Spread between sectors: how much their own frequencies differ, as a standard deviation. So many parts are then computed with sectors spread at random, always the same ones."),
            en("Reversed stress endured and tensile strength: from the material when they are 0. Tests with a mean stress are turned into reversed ones by Goodman's line."),
            en("Resonances worked out: those that swing fastest, with their stresses."),
        ],
        creates: en("Wheel Response.n with its restraints, loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Pressures that stand still on the part and temperatures count for the standing stress and the frequencies. The first picture is that state; the others are the resonances, the worst first, in one sector: the worst one when they differ. The swing is that of a speed kept long enough; passing through quickly it stays smaller."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, WHEEL_RESPONSE); forms::wheel_response -> kangal_analysis::structure::wheel_response::compute_wheel_response_on", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_loads_around",
        summary: en("Says what stands around a turning part and pushes on it as it passes."),
        when: en("In every Wheel Response study: once for the vanes before a fan, once for the struts behind it, for brake pads, or for the teeth of the other gear."),
        steps: &[en("Click the faces that are pushed, type how many stand around and by how much they push, and click OK.")],
        inputs: &[
            en("Case: which wheel response case it goes into; asked for only when there are several."),
            en("How many stand around: evenly, all alike. A single one or a push that comes once a turn: 1."),
            en("They push: square to the faces, along the axis, or around it."),
            en("Swinging part of the pressure: half the difference between its highest and lowest value during a passage, without the mean."),
            en("Multiples of their number: the push is no even wave; twice, three times the number come too."),
            en("Each next one has this part: how much weaker each multiple is than the one before. A flow computation or a measurement says it; 0.5 is only a start."),
        ],
        creates: en("Loads Around.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Several loads with the same multiple are added as if they came at the same moment. The push runs over the sector as it turns, so wide faces feel less of fine waves."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_unequal_sector",
        summary: en("Says that one sector swings faster or slower alone than the others."),
        when: en("When the frequencies of the blades or sectors were measured one by one, or to see what one repaired blade does."),
        steps: &[en("Type the number of the sector and its deviation, and click OK. Add one for each that differs.")],
        inputs: &[
            en("Case: which wheel response case it goes into; asked for only when there are several."),
            en("Number of the sector: counted from the drawn one, 1, the way the part turns."),
            en("Swings faster alone by: percent of the frequency; below zero: slower. The whole sector gets the stiffness that makes it so."),
        ],
        creates: en("Unequal Sector.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Small differences can make one sector swing two or three times as far as in an equal part. A spread of the case is added to the ones given here."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_blade_stream",
        summary: en("Estimates how a stream of air, gas or liquid damps the swinging blades of a wheel or feeds them, and how the wakes of the vanes before it shake them."),
        when: en("For the blades of fans, compressors, turbines and pumps: the stream often damps them more than their material does, and some waves it can feed until the blades break."),
        steps: &[
            en("Click both sides of the one blade of the sector, from the hub to the tip, without its fillets."),
            en("Type the speed of the stream along the axis, its density and its speed of sound; with vanes ahead of the wheel also their number and their wakes. Click OK."),
        ],
        inputs: &[
            en("Case: which wheel response case it goes into; asked for only when there are several."),
            en("Speed along the axis: through the wheel at the fastest speed of the case; at slower ones it goes down with the speed. Below zero it runs against the axis."),
            en("It comes turned with the wheel by: the angle between the stream ahead of the blades and the axis, above zero when vanes turn it the way the wheel turns."),
            en("Density and speed of sound: of the fluid at the blades. Above 0.3 of the speed of sound the numbers are only a guide; faster than sound nothing is computed."),
            en("Strips: into so many pieces the span is cut; each is a thin plate in a row of its like."),
            en("Vanes ahead of the wheel: their wakes hit each blade so many times a turn. 0 for none."),
            en("Speed lost in their wakes: in the middle of a wake where it meets the blades, percent of the speed of the stream. A flow computation of the vanes says it; 10 is only a start."),
            en("Width of a wake: from its middle to where 61 % of that is left."),
            en("Multiples of their number: a narrow wake also pushes twice, three times as often."),
        ],
        creates: en("Blade Stream.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The stream must run along the blades: more than 20 degrees off is refused. All numbers of waves are then computed both ways round, which takes longer. The results show the least damped wave at each speed and the damping over the step from blade to blade. It is an estimate for thin blades with little load; it never proves that there is no flutter."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", STREAM_FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_wave_damping",
        summary: en("Gives single waves around a wheel a damping of their own, measured or from another computation."),
        when: en("When a test or a flow computation says the damping for each number of waves and way round; one number for all would make some peaks too high and hide a wave that is fed."),
        steps: &[en("Type or paste the table, a row for each wave, and click OK.")],
        inputs: &[
            en("Case: which wheel response case it goes into; asked for only when there are several."),
            en("Table: the number of waves around the wheel; 1 with the turning, -1 against it, 0 for both; the damping in percent of the critical one. Below zero something feeds the wave."),
        ],
        creates: en("Wave Damping.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("It stands in place of the damping of the case, for all motions with this number of waves. Waves that are not in the table keep the damping of the case. The damping by a Blade Stream is added, so leave that out when the table has it already."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", STREAM_FILES, "Study::loads (Load::Form)"),
    },
];
