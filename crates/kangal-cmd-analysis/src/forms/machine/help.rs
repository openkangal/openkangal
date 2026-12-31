// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of the Electric Machine study.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/machine.rs",
    "crates/kangal-cmd-analysis/src/forms/machine/mod.rs",
    "crates/kangal-analysis/src/machine/mod.rs",
    "crates/kangal-machine/src/lib.rs",
];

pub(super) const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_machine",
        summary: en("Adds a case that turns the rotor of a motor or generator with magnets and computes voltage, torque, cogging, losses and efficiency from the field in its section."),
        when: en("For machines with magnets and a winding of three phases, whose gap goes round the axis: magnets on the rotor or in it, rotor inside or outside."),
        steps: &[
            en("Draw rotor, magnets, stator and the conductors in the slots as bodies of their own. Give the iron a material with a B-H curve, the magnets one with a remanence, the conductors a metal such as copper."),
            en("Click Electric Machine, type the pairs of poles, the conductors in a slot, the current and the speed, and click OK."),
            en("Click Compute. Results shows the numbers and curves, and the flux in the section while the rotor turns."),
            en("Switch on the whole range for the torque a supply allows at each speed and for the efficiency."),
        ],
        inputs: &[
            en("Pairs of poles: north and south together count as one."),
            en("Axis of the rotor: that of the largest round face, or X, Y or Z through the origin."),
            en("Section: across the axis through the middle of the magnets, or as far from there as typed."),
            en("The drawing is one of so many alike parts: 1 when all of it is drawn. A part has to end in flat sides through the axis, in the middle of teeth, and hold whole poles."),
            en("Magnets are magnetised: which way in each pole, north and south in turn. For magnets in a V or flat ones within the iron: across each magnet. For magnets between the poles: along the circle. A single magnet gets its own way with Magnet."),
            en("Conductors in a slot: all wires of all coil sides in it, one after the other in series."),
            en("Coil sides in a slot, and slots from side to side of a coil: the phases follow from these by the star of the slots; the table of the result shows them."),
            en("Branches side by side in a phase: they share its current."),
            en("Part of the drawn conductors that is metal: about 0.4 to 0.5 for round wire. For resistance and heat."),
            en("Wire from slot to slot at each end: 0 takes half a circle over the way of a coil."),
            en("Current of a phase: effective. Ahead of the q axis: 0 makes the most torque with magnets on the surface; machines with magnets in the iron have more at 30 to 60 degrees."),
            en("Length of the iron: 0 takes the shorter one of rotor and stator."),
            en("Loss at 1.5 T and 50 Hz and thickness of a sheet: 0 takes them from the name of a steel such as M270-35A."),
            en("More loss at cut edges: how much more a sheet loses at the edge it was cut at, as a part of its usual loss by turning the magnetisation round; 0, the default, adds nothing. It depends on the steel, the tool and its wear, so take it from tests of narrow strips. The depth says how fast it fades: 3.75 mm was measured on strips cut by laser."),
            en("Rotor angles over one pole: more show the ripple better and take longer."),
            en("Slant: how far the slots or the magnets are turned from one end of the iron to the other. With 12 slots and 10 poles 6 degrees end the cogging: a turn over the least common multiple of slots and poles. Slices: with current each is computed for itself."),
            en("Rotor off the middle: how far the axis of the rotor lies beside that of the bore, for the pull that bends the shaft."),
            en("Supply that is switched: the current the switches add, by the steady voltage and the frequency of the triangle."),
            en("The whole range: steady voltage of the supply, largest current and highest speed. It takes some thirty times as long."),
        ],
        creates: en("Electric Machine.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The torque is found on two ways, from the field in the gap and from the voltages of the windings; the result says how well they agree. The field is that of a long machine: short ones have less flux. The table of the teeth has what pulls each of them, for a study of vibration: size and phase at each frequency, tooth 1 to the left of the slot nearest to where angles begin. Not counted: friction, currents in magnets and thick wires. A Steady Heat study can take the heat of the case. For a rotor with a cage of bars there is Cage Motor. Not for a gap along the axis or for other numbers of phases."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, MACHINE); forms::machine -> kangal_analysis::machine::compute_machine", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_machine_phase",
        summary: en("Says which phase conductors belong to and which way their current goes."),
        when: en("In an Electric Machine study, when the winding does not follow the usual rule, or when the conductors do not lie between teeth of iron."),
        steps: &[
            en("Click a face of each body of conductors with the same phase and way."),
            en("Choose the phase and the way, type the conductors, and click OK."),
            en("Do so for all conductors: either all have a Phase or none."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each body is enough."),
            en("Phase: with a rotor that turns to the left, seen against the axis, A leads B and B leads C."),
            en("Its current goes: along the axis or against it, when the current of the phase is positive."),
            en("Conductors in each picked body: in series."),
        ],
        creates: en("Phase.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Without any Phase the study finds the phases by itself, and its result shows them slot by slot."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
