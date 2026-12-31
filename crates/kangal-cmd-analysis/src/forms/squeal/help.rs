// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Squeal study (docs/design/response-by-modes.md, "Squeal").

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/squeal.rs",
    "crates/kangal-cmd-analysis/src/forms/squeal/mod.rs",
    "crates/kangal-analysis/src/structure/squeal.rs",
    "crates/kangal-fe/src/loaded/squeal.rs",
];

pub(super) const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_squeal",
        summary: en("Adds a study that finds from which friction on bodies pressed on a turning one begin to swing by themselves, and in which motion."),
        when: en("For brakes, clutches, seals, wipers and dry bearings that squeal or chatter. Friction pushes harder where the faces are pressed harder, and so one motion can feed another."),
        steps: &[
            en("Put the disc and what is pressed on it into the analysis as bodies of their own, and connect the faces that rub with a contact that may part and has friction."),
            en("Click Squeal, choose the frictions and the highest frequency, and click OK."),
            en("Click Turning Body, click a face of the disc and type its speed."),
            en("Hold the disc at its bore and the pads as their guides do, and add the force that presses them on. Click Compute."),
        ],
        inputs: &[
            en("Frictions looked at: evenly from the first to the last one. They take the place of the friction of the connections between what turns and what stands still; other connections keep theirs."),
            en("Limit halved again: so often the way between the last quiet friction and the first that squeals is halved. Each time costs as much as one friction."),
            en("Friction falls for each m/s: 0.02 when the friction is 0.40 at 1 m/s and 0.38 at 2 m/s. Such friction feeds every motion along the faces."),
            en("Damping of the materials: evenly for all. Dampers between bodies count as they are."),
            en("Motions up to: squeal is heard from about 1 to 16 kHz; elements must be small enough for the waves of the highest one, six to a wave."),
        ],
        creates: en("Squeal.n with its restraints, loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The first picture shows the steady sliding with the pressure of the faces, where the friction draws the pads along and tilts them; the others show the motions that grow. A motion that grows says that steady sliding does not last, not how loud it is. More damping does not always help: in one of two motions alone it can lower the limit. Try another stiffness of the pad, a chamfer or a slot. It is for slow turning: what the turning itself does to the motions is left out, as are heat and wear, and so is the stiffening by the stress."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, SQUEAL); forms::squeal -> kangal_analysis::structure::compute_squeal_on -> kangal_fe::loaded::Squeal", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_squeal_turning",
        summary: en("Says which body turns under the others, about what and how fast."),
        when: en("In every Squeal study, once."),
        steps: &[en("Click Turning Body, click a round face of the disc, type the speed and click OK.")],
        inputs: &[
            en("Case: which Squeal study it goes into; asked for only when there are several."),
            en("Faces: any face stands for its whole body; pick one of each body that turns."),
            en("Turns about: the axis of the round faces, or X, Y or Z through a point."),
            en("Speed: its sign says which way it turns. It counts for the way the faces slide and, by its size, where friction damps across the sliding."),
        ],
        creates: en("Turning Body.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("Hold the turning body as its hub does, against turning too: its mesh stands still while its material passes by."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
