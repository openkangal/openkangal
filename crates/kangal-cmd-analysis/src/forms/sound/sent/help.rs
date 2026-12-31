// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of the Sent Sound study.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/sound/sent.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/sent/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/response/sweep.rs",
    "crates/kangal-analysis/src/sound/sending.rs",
    "crates/kangal-sound/src/radiation/mod.rs",
];

pub(super) const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_sent_sound",
        summary: en("Adds a case that finds the sound a swinging part sends out: its power, the level at places around it and the directions."),
        when: en("When a housing, a panel or a machine part is shaken and you want to know how loud it is outside."),
        steps: &[
            en("Make a Harmonic Response study: it says how the part is held, what shakes it and over which frequencies."),
            en("Click Sent Sound, choose that Harmonic Response study, say what is around the part, and click OK."),
            en("Put a Microphone where you want to know the level."),
            en("Click Compute, then Results: the ball around the part shows where the sound goes."),
        ],
        inputs: &[
            en("Swinging as in: the Harmonic Response study; frequencies and damping are taken from it."),
            en("The sound runs through: the air or liquid around the part."),
            en("Around the part: free space; a hard floor that throws the sound back; the surface of a liquid above it; or a large wall in which its sounding face lies."),
            en("The sound pushes back on the part: its natural frequencies and its swing are those with the fluid around it."),
            en("Radius of the ball: the pictures and the curves over the angle show the level at this distance from the middle of the part."),
            en("Levels as the ear hears them, dB(A); pictures at the loudest frequencies; element size of the skin (0: by the shortest wave)."),
        ],
        creates: en("Sent Sound.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The space outside needs no mesh and has no end. Sound power counts from 1 picowatt. Efficiency is the power over that of plane waves from a skin that swings as much; small parts at low frequencies stay far below 1. The push of the sound back on the part makes it heavier and damps it: a little in air, much in a liquid; the pictures of the Harmonic Response study do not have it."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, SENT_SOUND); forms::sound::sent -> kangal_sound::radiation::{Skin, Transfer, Radiator}", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_sounding_faces",
        summary: en("Lets only some faces of a swinging part send out sound; the others are taken as still."),
        when: en("To see how much one panel adds, or for a face that lies in a wall."),
        steps: &[en("Pick the faces and click OK.")],
        inputs: &[en("Faces: on the outside of the part.")],
        creates: en("Sounding Faces.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Without it the whole skin sends out sound."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
