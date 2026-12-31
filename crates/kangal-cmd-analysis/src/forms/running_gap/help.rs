// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Running Gap study (docs/design/running-gap.md).

use crate::help::analysis::dev;
use crate::help::{en, Text, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/running_gap.rs",
    "crates/kangal-cmd-analysis/src/forms/running_gap/mod.rs",
    "crates/kangal-analysis/src/gap/mod.rs",
    "docs/design/running-gap.md",
];

const CASE: Text =
    en("Case: which running gap case it goes into; asked for only when there are several.");

pub(super) const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_running_gap",
        summary: en("Adds a case that follows the gap between a turning part and its housing over a run from cold to hot, and says whether they rub."),
        when: en("For pumps, fans, compressors, turbines, bearings, seals and spindles: a thin housing and a heavy rotor do not warm up equally fast, so the gap is often smallest on the way and not at the end."),
        steps: &[
            en("Put the turning part and the housing into the analysis as two bodies, drawn with their gap."),
            en("Make a Heat over Time case for the run and compute it. Turning Surface gives the films of what turns."),
            en("Click Running Gap, choose that case, type how much gap has to stay, and click OK."),
            en("Click Turning Side and the faces of the rotor at the gap, type its speed or its schedule. Click Standing Side and the faces of the housing."),
            en("Hold both bodies, each on its own, without keeping them from growing. Click Compute."),
        ],
        inputs: &[
            en("Warmed as in: a study of heat of the same bodies. Of Heat over Time the whole run counts, a Steady Heat study stays the same all along. The meshes may differ."),
            en("Moments looked at: evenly over the run; each row of the schedule is looked at besides, on both sides of a jump."),
            en("Drawn as it is at: the temperature at which the sizes are those of the drawing."),
            en("The turning side runs out of the middle by: play in the bearings, bending and error of roundness together; it comes off round gaps all the way round."),
            en("Gap that has to stay: less is a warning, none is rubbing."),
        ],
        creates: en("Running Gap.n with its restraints, loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Results shows the gap over time, which side closes it, and for each moment the gap by place; nodes away from the gap show its widest value. Pressures and other forces of a static case can act too. A gap that is known to close needs a wider drawing, a slower start or a housing that warms up with the rotor. Vibrations, creep and the rubbing itself are not in it."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, RUNNING_GAP); forms::running_gap -> kangal_analysis::gap::GapWatch", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_gap_turning",
        summary: en("Marks the faces of the turning part at the gap and says how it runs."),
        when: en("In every Running Gap study, once."),
        steps: &[
            en("Click Turning Side, click all faces of the part that can come near the housing, type the speed and click OK."),
        ],
        inputs: &[
            CASE,
            en("Faces: round, flat or conical ones, or the tips of blades. Their bodies turn."),
            en("Turns about: the axis of the round faces, or X, Y or Z through a point."),
            en("Speed; or Follows a schedule: a table of time, speed and how many times the other loads act. Straight between two rows, two rows at one time are a jump, the first and the last stay."),
            en("Speed from: a shaft of a computed Flow Network, over its whole run."),
        ],
        creates: en("Turning Side.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The schedule goes with the time of the study of heat: type the same run in both, or let both follow the same Flow Network."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form), Item::rows"),
    },
    ToolHelp {
        id: "ana_gap_standing",
        summary: en("Marks the faces of the housing at the gap."),
        when: en("In every Running Gap study, beside the Turning Side."),
        steps: &[en("Click Standing Side, click the faces of the housing that look at the turning part, and click OK.")],
        inputs: &[
            CASE,
            en("Faces: those across the gap. They may belong to several bodies, none of which turns."),
        ],
        creates: en("Standing Side.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The part passes every angle: a housing that is dented at one place rubs with the largest radius of the part, wherever that is drawn."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_gap_along",
        summary: en("Lets further bodies turn with the turning side."),
        when: en("When the rotor is made of several bodies and some have no face at the gap: the shaft under a wheel, a second wheel."),
        steps: &[en("Click Turns Along, click a face of each such body and click OK.")],
        inputs: &[CASE, en("Faces: any face of a body stands for the whole body.")],
        creates: en("Turns Along.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Join the bodies of the rotor with connections, or each of them needs a restraint of its own."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
