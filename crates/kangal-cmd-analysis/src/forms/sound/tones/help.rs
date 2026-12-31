// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of the Room Sound study and what stands in its room.

use crate::help::analysis::dev;
use crate::help::{en, Dev, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/sound/tones.rs",
    "crates/kangal-model/src/analysis/forms/sound/loads.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/tones/mod.rs",
    "crates/kangal-sound/src/room.rs",
    "crates/kangal-sound/src/silencer.rs",
];

const LOAD: Dev = dev(
    "commands::analysis_supports::OnFaces (What::Load(Load::Form))",
    FILES,
    "Study::loads (Load::Form)",
);

pub(super) const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_room_sound",
        summary: en("Adds a case that finds how loud it is in a space at given frequencies, and what a silencer keeps back."),
        when: en("For cabins, housings, ducts and silencers: with soft walls, open holes and what makes the sound."),
        steps: &[
            en("Click Room Sound, say where the space is and which frequencies you ask for, and click OK."),
            en("Name what makes the sound with Sound Source or Point Source, soft walls with Sound Absorber, and every hole with Room Opening or Endless Pipe."),
            en("Put a Microphone where you want to know the level."),
            en("Click Compute, then Results for pictures, tables and the curves over the frequency."),
        ],
        inputs: &[
            en("Where the sound is, what it runs through, element size: as in a Room Resonances study; the size follows the highest frequency."),
            en("The space is: open, or divided everywhere into narrow tubes or slits, or filled with wool. The air then rubs on the walls and gives its warmth to them, so that the sound runs slower and dies out. In air only."),
            en("Loss: the part of the energy lost in a turn over 2 pi. With 0, and nothing else that takes sound away, a resonance has no end."),
            en("Lowest and highest frequency, and whether they are evenly spread or the middles of thirds of an octave."),
            en("Levels as the ear hears them: low and very high tones count less, dB(A)."),
            en("Pictures: so many are kept, at the peaks of the mean level first."),
        ],
        creates: en("Room Sound.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("One wave that comes in at one end and one Endless Pipe at the other make it a silencer: the transmission loss is then worked out too. Levels in dB count from 20 micropascal in air and 1 micropascal in liquids. All amplitudes are peaks. The result says up to which frequency the mesh is good."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, ROOM_SOUND); forms::sound::tones -> kangal_sound::{Room, silencer::Ends}", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_room_source",
        summary: en("Makes sound with a wall that swings, or lets a wave in through a hole."),
        when: en("For a panel, a loudspeaker or a piston in the wall, and for the inlet of a duct or silencer."),
        steps: &[en("Pick the faces, say how the sound comes and how strong it is, and click OK.")],
        inputs: &[
            en("Faces: the wall that swings, or the outer face around the hole the wave comes through. When the body is the space: its faces."),
            en("Velocity: into the space, peak. Pressure of the wave: of the wave alone, without what comes back; what comes back leaves through the hole."),
            en("Ahead by: the angle this source is ahead of the others."),
        ],
        creates: en("Sound Source.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The hole of a wave needs no Room Opening."),
        dev: LOAD,
    },
    ToolHelp {
        id: "ana_room_absorber",
        summary: en("Gives walls that swallow a part of the sound."),
        when: en("For linings, carpets, seats, foam and fibre layers. All other walls are hard."),
        steps: &[en("Pick the walls, choose how the absorber is given, type its values and click OK.")],
        inputs: &[
            en("The part it swallows: of a wave that meets the wall at a right angle, the same at all frequencies."),
            en("A layer: its thickness and flow resistivity, from the data sheet of the material; about 5000 to 50 000 Pa\u{b7}s/m\u{b2}. The space is drawn without the layer's thickness."),
            en("Its impedance: resistance and reactance over density times speed of sound of the medium."),
            en("A sheet with small holes: their diameter, its thickness, the open part, the air behind it before a hard wall. It swallows one range of tones; holes well below a millimetre need no wool. Rubbing at the rims: 4 for sharp ones, 1 for rounded ones. In air only, and for sound that is not very loud."),
            en("Wool or open foam by five numbers: flow resistivity, the part that is air, the winding of its ways, and the lengths that count for the rubbing and for the warmth, from the data sheet. In air only."),
        ],
        creates: en("Sound Absorber.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Results lists how much of the sound each absorber takes."),
        dev: LOAD,
    },
    ToolHelp {
        id: "ana_room_endless",
        summary: en("Lets the space go on for ever at a hole: nothing comes back."),
        when: en("At the outlet of a silencer, or where a long duct goes on."),
        steps: &[en("Pick the outer face around the hole, or the end face when the body is the space, and click OK.")],
        inputs: &[en("Faces: where the pipe goes on.")],
        creates: en("Endless Pipe.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("It is exact for plane waves. Above the frequency at which half a wave fits across the pipe other waves run too; the result then warns."),
        dev: LOAD,
    },
    ToolHelp {
        id: "ana_room_point_source",
        summary: en("Puts a small source of sound somewhere in the space."),
        when: en("For something small beside the length of the wave: a small loudspeaker, the outlet of a valve."),
        steps: &[en("Type its place and how much volume it moves, and click OK.")],
        inputs: &[
            en("X, Y, Z: the place in the axes of the part."),
            en("Volume moved: the area of the loudspeaker times its velocity, peak."),
            en("Ahead by: the angle this source is ahead of the others."),
        ],
        creates: en("Point Source.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The pressure right at the source depends on the mesh; look at it from a few elements away."),
        dev: LOAD,
    },
    ToolHelp {
        id: "ana_sound_microphone",
        summary: en("Listens at a place: its level gets a line of its own in the curves and a row in the table."),
        when: en("At the ear of the driver, at a sensor, or wherever the level counts."),
        steps: &[en("Type the place and click OK.")],
        inputs: &[en("X, Y, Z: the place in the axes of the part.")],
        creates: en("Microphone.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("A place in the wall, up to the size of an element, is taken to the space beside it."),
        dev: LOAD,
    },
];
