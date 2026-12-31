// SPDX-License-Identifier: AGPL-3.0-or-later
//! Room Resonances study in the window: its commands, words, help and icons.

use super::RoomModesEngine;
use crate::analysis::ROOM_MODES;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &ROOM_MODES,
    engine: Engine::Own(&RoomModesEngine),
    entries: None,
    create: |_| study(&ROOM_MODES),
    loads: &[|_| load(ROOM_MODES.loads[0])],
    group: "tb_ana_sound",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_room_modes", CASE), ("ana_room_opening", OPENING)],
};

/// A room with one wave standing in it.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.2), (0.9, 0.2), (0.9, 0.8), (0.1, 0.8)]),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.32),
            (0.23, 0.35),
            (0.37, 0.43),
            (0.5, 0.5),
            (0.63, 0.57),
            (0.77, 0.65),
            (0.9, 0.68),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.68),
            (0.23, 0.65),
            (0.37, 0.57),
            (0.5, 0.5),
            (0.63, 0.43),
            (0.77, 0.35),
            (0.9, 0.32),
        ],
    ),
];

/// A room with a gap in its wall and the way out.
const OPENING: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.62, 0.36),
            (0.62, 0.15),
            (0.1, 0.15),
            (0.1, 0.85),
            (0.62, 0.85),
            (0.62, 0.64),
        ],
    ),
    Stroke::Arrow(Accent, (0.36, 0.5), (0.92, 0.5)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_room_modes", "Room Resonances", ""),
    (
        "prompt_ana_case_room_modes",
        "Say where the space is and what fills it, then OK",
        "",
    ),
    (
        "map_ask_room_modes",
        "At which frequencies does the air or liquid inside ring?",
        "",
    ),
    ("f_ana_room_modes_count", "Resonances, the lowest", ""),
    ("ana_sound_lowest", "Lowest resonance", ""),
    ("ana_sound_frequencies", "Resonances", ""),
    ("ana_sound_shape", "Sound pressure, shape", ""),
    ("ana_sound_resonance", "Resonance", ""),
    ("f_ana_room_modes_table", "Resonances", ""),
    ("ana_col_resonance", "Number", ""),
    ("ana_col_wave_length", "Wave length", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/sound/modes.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/modes/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/room.rs",
    "crates/kangal-kernel/src/inner_space.rs",
    "crates/kangal-sound/src/resonances.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_room_modes",
        summary: en("Adds a case that finds the frequencies at which the air or liquid in a space rings, and where it is loud then."),
        when: en("For cabins, housings, pipes, tanks and loudspeaker boxes: a fan, a pump or an engine that hits one of these frequencies becomes loud."),
        steps: &[
            en("Click Room Resonances, say whether the space is inside the part or is the body itself, what fills it, and click OK."),
            en("When the space has holes, click Room Opening and pick the face around each hole."),
            en("Click Compute, then Results: a click on a row of the table shows that resonance."),
        ],
        inputs: &[
            en("The sound is in: the space inside the part, found by the program; or the body, when the air itself was drawn."),
            en("The sound runs through: air or water at a temperature, or another gas or liquid by its density and speed of sound."),
            en("Resonances, the lowest: how many are looked for."),
            en("Element size: 0 leaves it to the program, which takes smaller elements when the highest resonance needs them."),
        ],
        creates: en("Room Resonances.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The walls are taken as rigid. The picture shows the space: red and blue places swing against each other, between them it is quiet. The result says up to which frequency the mesh is good. No material is needed."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, ROOM_MODES); forms::sound::modes -> kangal_sound::resonances", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_room_opening",
        summary: en("Says where the space of a sound study ends in a hole of the part, and whether that hole is open."),
        when: en("When the space inside a part has holes to the outside, such as the mouth of a pipe or the rim of a pot. Every hole has to be named."),
        steps: &[en("Click the faces around the holes, say whether they are open or closed by a lid, and click OK.")],
        inputs: &[
            en("Case: which sound case it goes into; asked for only when there are several."),
            en("Faces: the outer face the hole is in, for example the ring at the end of a pipe. When the body itself is the space: the end face of the body."),
            en("The hole is: open to the outside, where the pressure stays that of the outside; or closed by a hard lid that is not drawn."),
        ],
        creates: en("Room Opening.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("All holes of a picked face are taken. A hole that is not named is found out: the case then says that the space goes on to the outside."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
