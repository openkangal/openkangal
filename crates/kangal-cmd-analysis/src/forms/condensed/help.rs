// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of Condensed Part study and its places.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/condensed.rs",
    "crates/kangal-cmd-analysis/src/forms/condensed/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/condensed/given.rs",
    "crates/kangal-cmd-analysis/src/forms/condensed/housing.rs",
    "crates/kangal-analysis/src/structure/condensed.rs",
    "crates/kangal-condensed/src/condense.rs",
];

pub(super) const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_condensed",
        summary: en("Adds a case that brings a part down to the places it is joined at and a few of its motions."),
        when: en("When a part bends while a mechanism moves, when a rotor stands on a housing that gives way, or when another program is to compute with the part: a few numbers then stand for its whole mesh."),
        steps: &[
            en("Click Condensed Part and type up to which frequency it is to be right."),
            en("Click Kept Place and pick the faces of one joint or bearing; do so for each."),
            en("For a housing hold its feet with a restraint. For a part of a mechanism hold nothing: its joints do."),
            en("Click Compute. Then choose the study in a Mechanism study under Part that bends, in a Rotor Dynamics or Unbalance Response study under Bearings stand on, or save its file in Results."),
        ],
        inputs: &[
            en("Motions kept: by frequency, those up to twice the one it is to be right for; or so many, the lowest first."),
            en("They are those: with the kept places held is right for parts joined stiffly; of the free part for one that hangs softly."),
            en("Damping: the same part of the critical damping for every motion. Only the taker feels it."),
            en("For parts that bend in a mechanism: also works out what it needs while it turns and moves far. At most 40 shapes: six for each kept place and one for each motion, less six."),
            en("Pulls and turning stiffen it: leave it on for everything that turns quickly; without it a long part bends too far."),
            en("Shapes above follow at rest: they give way as far as before, but no longer swing, so that the steps in time stay long. Take twice what matters in the mechanism, or more."),
            en("State matrices in the file: A, B, C and D for the forces and ways of all kept places, for control programs."),
            en("Motions shown: of the condensed part with its places free. The table says how much too high each frequency is."),
        ],
        creates: en("Condensed Part.n with its places, loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Every other load of the case, such as a pressure or the weight, adds a shape: the part keeps its exact answer to it at rest. In an analysis of several bodies only the one with the kept places counts. The file has the stiffness, mass and damping as text matrices in N, mm, t and s."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CONDENSED); forms::condensed -> kangal_analysis::structure::condense_on -> kangal_condensed::{condense, bending}", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_kept_place",
        summary: en("Names faces of a condensed part that something else is joined to: a joint, a bearing or another part."),
        when: en("In every Condensed Part study: once for each pin, seat or flange."),
        steps: &[en("Click the faces of one joint, say whether they keep their shape, and click OK.")],
        inputs: &[
            en("Case: which condensed part it goes into; asked for only when there are several."),
            en("Its faces: they keep their shape when a stiff pin, ring or flange sits in them; they stay soft when what is joined is softer than the part. Truth lies between the two."),
        ],
        creates: en("Kept Place.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The place is in the middle of its faces: a whole bore gives a point on its axis. Two places must not share faces or edges."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
