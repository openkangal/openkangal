// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of the Mould Filling study.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/moulding.rs",
    "crates/kangal-cmd-analysis/src/forms/moulding/mod.rs",
    "crates/kangal-mould/src/fill.rs",
    "crates/kangal-mould/src/thickness.rs",
];

pub(super) const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_moulding",
        summary: en("Adds a case that presses a molten plastic into the mould of the part: when it is where, which pressure and clamping force it takes, where fronts meet, where air is caught, what stays empty, and how the part shrinks, sinks and warps when it is cold."),
        when: en("Before a mould for a thin plastic part is made: to choose the gates, the walls and the machine."),
        steps: &[
            en("Give the body a plastic whose melt is known: PS, ABS, PP and PC of the library, or your own with the values under Moulding in the material window."),
            en("Click Mould Filling, say how warm the melt and the mould are and how fast it is filled, and click OK."),
            en("Click Injection Gate and pick a face for each gate."),
            en("Click Compute. Results shows when each place is reached; its steps play the filling."),
        ],
        inputs: &[
            en("Melt, Mould: their temperatures; the data sheet of the plastic names both."),
            en("Filled in: the time for the whole part at a steady flow. About a second for a small part."),
            en("Highest pressure at the gates: when the flow would need more, it gets slower."),
            en("Pressure held from this filled part on: the machine then stops driving the flow and holds the pressure it had."),
            en("Contact with the mould: the heat that passes from the plastic to the metal. 5000 W/(m\u{b2}\u{b7}K) is an order of magnitude; 0 lets the skin be as cold as the mould."),
            en("Mould opens along: the clamping force acts on the area seen this way."),
            en("Pack and cool it: more melt is pressed in at the pressure held while the part shrinks, until the gates freeze. It needs the volume of the plastic over pressure and temperature."),
            en("Firm enough to push out below: the cycle ends when the middle of the thickest wall is this cold."),
            en("Warping of the cold part: every place shrinks by what it lacks; needs the elastic values of the plastic."),
            en("Pictures on the way: how many states are kept before the end."),
        ],
        creates: en("Mould Filling.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The thickness comes from the two sides of the body, so ribs and changing walls need no middle surface; look at it with the picture Thickness of the wall. One layer of elements across a wall is enough, but there should be several along each rib and around the gate. Right for thin walls: lumps as thick as they are long are named in the result. Both sides are cooled alike. Bodies that touch are filled one after the other: draw the runners as bodies of the same plastic and name them with Runner. The weight and inertia of the melt, and the direction of fibres are left out. Another grade of the same plastic can need half or twice the pressure."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, MOULDING); forms::moulding -> kangal_mould::fill", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_mould_gate",
        summary: en("Says where the melt comes into the mould."),
        when: en("Once for each gate of a Mould Filling study. All gates have the same pressure."),
        steps: &[en("Click a face, choose where on it the gate is, and click OK.")],
        inputs: &[
            en("Case: which filling it goes into; asked for only when there are several."),
            en("Faces: those the gate stands on."),
            en("Gate: in the middle of the faces, at the place nearest to a point, or the whole faces, as for a film gate."),
            en("Diameter: of a round gate. The elements there should be smaller than it."),
        ],
        creates: en("Injection Gate.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("From the middle the way to all ends is short. A gate at a thick place keeps it open longer while the part is packed. Two gates halve the way and make a line where their fronts meet."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_mould_runner",
        summary: en("Says which bodies are runners: they lead the melt to the parts and fall off afterwards."),
        when: en("When the channels from the nozzle to the parts are drawn as bodies of their own that touch them. The pressure is then that at the start of the runner."),
        steps: &[
            en("Click one face of each runner, and click OK."),
            en("Put the Injection Gate on the face where the nozzle stands."),
        ],
        inputs: &[
            en("Case: which filling it goes into; asked for only when there are several."),
            en("Faces: one of each body that is a runner."),
            en("Shape: a round channel lets less through than a flat one of the same thickness."),
        ],
        creates: en("Runner.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The runner is cooled by the mould like the part: a runner that is kept hot is not in it. A tapered or half round channel counts as round by the largest ball that fits in. Its pressure is right to about 10 %."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
