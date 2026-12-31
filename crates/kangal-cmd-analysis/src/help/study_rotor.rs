// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Rotor Dynamics study, its bearings and wheels
//! (docs/design/study-kinds.md, "Rotors").

use super::analysis::dev;
use super::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/kinds/rotor.rs",
    "crates/kangal-cmd-analysis/src/engines/rotor/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/rotor/twist.rs",
    "crates/kangal-analysis/src/structure/rotor.rs",
    "crates/kangal-rotor/src/lib.rs",
    "crates/kangal-model/src/analysis/forms/shaft_line.rs",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_rotor",
        summary: en("Adds a case that finds the speeds at which a turning shaft shakes on its bearings."),
        when: en("For anything that turns fast: a turbine, a fan, a spindle. The running speed should be well away from the critical ones."),
        steps: &[
            en("Click Rotor Dynamics, type the highest speed to look at and, when known, the running speed, and click OK."),
            en("Put a Shaft Bearing on each seat and mark heavy wheels with Wheel."),
            en("Click Compute, then look at the critical speeds, their shapes and the curve of the motions in Results."),
        ],
        inputs: &[
            en("The shaft: it bends across its axis, or twists about it. One that twists takes Coupled Machine and Swinging Torque; its bearings only say where the axis is."),
            en("Up to speed: the motions are followed from rest to it."),
            en("Bearings stand on: a Condensed Part study of the housing or frame, held at its feet and with a kept place at each bearing. The housing then swings with the rotor; it is another body of the same analysis and does not turn."),
            en("Running speed: how far each critical speed is from it is listed; 0 when it is not known."),
            en("Runs up to: when the speed is changed in service, the end of the range; each distance is then from the range."),
            en("Critical speeds this far off: a part of the running speed, as your rules ask; 20 % is a usual start. The table then tells for each one whether it is far enough."),
            en("Peaks that may be near: a critical speed may stand anywhere when it is damped so well that it swings no more than so many times as at rest; 2.5 is a usual limit. 0: none may."),
            en("Motions followed: the lowest ones, 6 by default."),
            en("Try bearings of other stiffness: gives every bearing the same stiffness, from one end of the range to the other, and draws the critical speeds over it. With a wished distance it names the stiffnesses that keep clear."),
            en("Also driven: adds the speeds at which something that comes so many times a turn meets a motion: 2 for a coupling out of line, the number of blades that pass. 0: only once a turn."),
        ],
        creates: en("Rotor Dynamics.n with its bearings, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The shaft becomes a row of round beams cut from the solid; a mesh of any size will do. The axis is that of the first bearing seat. Each circle with the turning is lifted by the turning wheels, each against it is lowered: unbalance feeds the first kind only. A line that breaks by twisting looks safe while it bends: motors with pulsing torque, engines, gears and long couplings need a study of each."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Rotor); engines::rotor -> kangal_analysis::structure::rotor_of, kangal_rotor", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_shaft_bearing",
        summary: en("Carries the shaft of a rotor case at a round seat."),
        when: en("At each place where the shaft runs in a bearing; two at least for a usual shaft."),
        steps: &[
            en("Click the round face of the seat, type the stiffness, and click OK."),
        ],
        inputs: &[
            en("Case: which rotor case it goes into; asked for only when there are several."),
            en("Faces: the seat; the bearing acts at its middle."),
            en("Stiffness across: N/mm, the same in all directions square to the axis; from the maker of the bearing."),
            en("Damping across: N\u{b7}s/mm; 0 for ball bearings, large for oil films."),
            en("Other values down than across: for oil films and split housings. The first two values are then across; choose which axis goes down and type those down, and what a way in one direction gives as force in the other. Across is a quarter turn on from down, the way the shaft turns: counterclockwise seen against its axis. Coupled values of unlike sign can make the shaft whirl by itself, which Unstable from tells."),
            en("Other values at a higher speed: up to that speed the values change evenly from those at rest; beyond it they stay. For oil films and for ball bearings the balls of which are pulled outwards."),
        ],
        creates: en("Shaft Bearing.n in the restraints of the case; one undo step."),
        shortcuts: NONE,
        tips: en("All seats must be on one axis. A soft bearing lowers the first critical speeds, a stiff one hardly changes them once it is stiffer than the shaft."),
        dev: dev("commands::analysis_supports::OnFaces (What::Restraint(Restraint::ShaftBearing))", FILES, "Study::restraints (Restraint::ShaftBearing)"),
    },
    ToolHelp {
        id: "ana_wheel",
        summary: en("Marks bodies of a rotor case as rigid wheels."),
        when: en("For discs and impellers in bodies of their own: they turn along with their mass and inertia but do not bend."),
        steps: &[en("Click a face of each wheel and click OK.")],
        inputs: &[en("Faces: any face of the bodies meant.")],
        creates: en("Wheel.n in the restraints of the case; one undo step."),
        shortcuts: NONE,
        tips: en("A body that is not marked counts as a piece of the shaft. Its centre of mass must be on the axis; a small distance is reported as unbalance."),
        dev: dev("commands::analysis_supports::OnFaces (What::Restraint(Restraint::Wheel))", FILES, "Study::restraints (Restraint::Wheel)"),
    },
    ToolHelp {
        id: "ana_coupled_machine",
        summary: en("Couples a motor, a gear or a load to a shaft that twists."),
        when: en("For everything the drawn shaft turns or is turned by: its inertia counts as much as that of the shaft, and the coupling is mostly the softest spring of the line."),
        steps: &[
            en("Set a Rotor Dynamics study to Twists about its axis."),
            en("Click Coupled Machine and a face of the shaft where the coupling or gear sits."),
            en("Type its discs, from the shaft on, and click OK."),
        ],
        inputs: &[
            en("Case: which study it goes into; asked for only when there are several."),
            en("Faces: it is coupled at their middle along the shaft."),
            en("Torque that swings to each side of the mean: of this machine, on its last disc; 0: it runs evenly."),
            en("Times a turn of the shaft: how often that torque comes. A four-stroke engine fires half as often as it has cylinders."),
            en("Behind the others by: only differences between torques that come equally often count."),
            en("Discs: a row of four numbers for each. The inertia in kg\u{b7}m\u{b2}; stiffness and damping of the coupling or shaft that leads to it, as felt at its own speed, in N\u{b7}m/rad and N\u{b7}m\u{b7}s/rad; how often it turns while the shaft turns once. Stiffness 0: it is fixed to the disc before, or meshes with it when its speed is another. A gear is such a row."),
        ],
        creates: en("Coupled Machine.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("A motor of 0.02 behind a coupling of 5000: 0.02 5000 2 1. A gear of 0.001 with a pinion of 0.0002 that turns three times as fast and drives a load of 0.05 over a shaft of 800: 0.001 0 0 1; 0.0002 0 0 3; 0.05 800 0 3. Stiffness and damping stand in the sheet of the coupling; keyed seats give a little too, which is not counted, so real frequencies are rather lower. Teeth count as stiff and without play."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, COUPLED_MACHINE)); engines::rotor::twist -> kangal_rotor::ShaftLine::couple", FILES, "Study::loads (Load::Form), Item::rows"),
    },
    ToolHelp {
        id: "ana_swinging_torque",
        summary: en("Puts a torque that swings on a shaft that twists."),
        when: en("Where the shaft itself is driven or braked unevenly: a pump wheel, a propeller, a motor drawn on it."),
        steps: &[
            en("Set a Rotor Dynamics study to Twists about its axis."),
            en("Click Swinging Torque and a face of the wheel or shaft it acts on, type the torque and how often it comes, and click OK."),
        ],
        inputs: &[
            en("Case: which study it goes into; asked for only when there are several."),
            en("Faces: it acts at their middle along the shaft."),
            en("Torque that swings to each side of the mean: half of the way from the lowest to the highest."),
            en("Times a turn of the shaft: how often it comes."),
            en("Behind the others by: only differences between torques that come equally often count."),
        ],
        creates: en("Swinging Torque.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The mean torque does not count here: add its stress to the swinging one. Torques that come at different times are added up, which no moment exceeds. Without any torque the study still gives frequencies, shapes and critical speeds."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, SWINGING_TORQUE)); engines::rotor::twist -> kangal_rotor::ShaftLine::twisted", FILES, "Study::loads (Load::Form)"),
    },
];
