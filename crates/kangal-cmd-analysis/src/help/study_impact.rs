// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Drop Test, Impact study and Containment study
//! (docs/design/impact-cases.md).

use super::analysis::dev;
use super::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/kinds/impact.rs",
    "crates/kangal-cmd-analysis/src/commands/blow.rs",
    "crates/kangal-cmd-analysis/src/commands/thrown.rs",
    "crates/kangal-cmd-analysis/src/commands/pieces.rs",
    "crates/kangal-cmd-analysis/src/engines/impact/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/impact/apart.rs",
    "crates/kangal-cmd-analysis/src/engines/impact/before.rs",
    "crates/kangal-cmd-analysis/src/engines/impact/shield.rs",
    "crates/kangal-analysis/src/structure/impact/mod.rs",
    "crates/kangal-impact/src/run.rs",
    "crates/kangal-commands/tests/analysis/session_containment_tests.rs",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_drop",
        summary: en("Adds a case that lets the part or assembly fall onto a hard floor and follows the blow: force, stresses, lasting strain and rebound."),
        when: en("For housings, handles and packings that must survive a fall, and to compare the sides they can land on."),
        steps: &[
            en("Click Drop Test, type the height and choose the way it falls, then click OK."),
            en("Click Compute."),
            en("Pick a moment in Results; it opens on the one with the largest stress. Play shows the whole blow."),
        ],
        inputs: &[
            en("Height of the fall: 1000 mm to start with. The computation begins just above the floor with the speed of the fall."),
            en("Toward: the axis it falls along, which says the side it lands on. A Way of Its Own takes three numbers: 1, 1, -1 lets it land on a corner."),
            en("Turns with: it also turns about its centre of mass while it lands; 0: it does not."),
            en("Breaks at a plastic strain of: elements that reach it are taken out; 0: nothing breaks. It counts for the bodies whose material has no breaking strain of its own (Materials, Plasticity and rubber). How a material breaks by the state of stress (Materials, Special law) goes before both."),
            en("Breaks where it is pulled with: for brittle parts, the largest pull they bear; 0: not by this."),
            en("Take out elements that shrink the step: an element that is folded flat asks for ever shorter steps. Type a part of the first step, such as 5 %, below which it goes; the result says how many went."),
            en("The floor is slanted: three numbers say the way out of it, for a fall on a ramp or a step; else it lies straight against the fall."),
            en("Follow for: 0 follows it until it has left the floor."),
            en("Does not bend: bodies that are counted as rigid, with their true mass and inertia: engines, blocks, tools much stiffer than what they hit. They cost no steps and have no stress."),
            en("Force also filtered: through the filter of a channel class, as measured curves are read. The raw curve is always drawn beside it; low classes cut short peaks."),
            en("Mass added to small elements: a few of them make every step short. Up to the share you type, at most 5 % of each body, they are made heavier; the notes say how much it was."),
            en("Starts from the state of: a Static study on the same mesh, such as one in which the bolts are tightened."),
        ],
        creates: en("Drop Test.n with its moments and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The time goes in steps as long as a wave needs through the smallest element: half the element size costs sixteen times the time. Faces that touch may part. Welds, bolts, springs, joints, struts and glue hold on, a bolt with its tightening only when the case starts from the state of a Static study. Results shows what each carried when that was most, and judges the welds; glue lets go where it is led past its strength, and it is said when. Supports are not needed and not taken. The picture is as large as life, since the way it flies is in it: type an amplification to see the deformation better. Bodies touch themselves only when that is switched on, which takes longer: for walls that fold and springs that close. Where a body goes through itself, or deep into another, the result says so with the place and the time. Friction can fall with the speed of sliding, from the one at rest to the one of fast sliding. A stress-strain curve that is not to be used beyond its end ends the run there, unless the material breaks at a strain. Metal carries more the faster it is strained: give the constants of one of two laws in the material (Plasticity and rubber, Strength at speed); without them the lasting strain comes out too large, which is said. Published for mild steel: power law with 40.4 1/s and exponent 5. A strut with damping is refused."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Drop); engines::impact -> kangal_analysis::structure::impact::compute_drop_on", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_case_impact",
        summary: en("Adds a case in which one body flies against the others, or everything against a hard wall, and follows the blow."),
        when: en("For stops, guards and buffers, for tools that strike, and for parts that are thrown against something. Parts of thin walls that fold belong into a Thin Part Blow study: Compute names the thin bodies before it starts, and makes that study of this one where it can."),
        steps: &[
            en("Click Impact, choose what flies, type its speed and choose its way, then click OK."),
            en("Hold the body that is hit, if it is held."),
            en("Click Compute, then pick a moment in Results."),
        ],
        inputs: &[
            en("Flies: one body, or everything against a wall that stands just in front of it, or against the shields."),
            en("Should hold it: a guard, a casing or a hood; a click takes a body in or out, eight at most, such as a liner and the casing around it. The results say of each whether it held, bulged, tore, or was gone through, with its lasting strain and how much of what flew is on its other side. A shield can only tear when Breaks at is typed."),
            en("Let go by a body that turned: instead of a speed, type how fast it turned and give its axis: click a straight or round edge or a round face, choose an axis system or a reference line, or type it. What was clicked is copied into the rows and does not follow a later change of the part. Every place of what flies starts with the speed it had there and goes on turning: a tool out of its chuck, or with What Flies only a piece of the body, as Containment says it. A body that flies whole must not be joined to what stands still."),
            en("Speed in m/s, and the axis it goes along, or a way of its own as three numbers."),
            en("Turns with: what flies also turns about its centre of mass."),
            en("Starts from the state of: a Static study on the same mesh, such as one in which the piece still turns with its wheel, or one with tightened bolts. Only its displacements, stresses and bolt tensions go in; what holds and loads the bodies from then on is what stands in this case. Without it the bodies start free of stress and bolts are not tight."),
            en("Loads: forces, pressures and the weight act from the start, all at once and as long as it lasts, which moves things up to twice as far as at rest; or by a table of times and factors in their own window, for a pulse. A pressure follows its faces."),
            en("Restraints: a Displacement moves its faces by its table over time, for a press or a cam; without a table its faces stay."),
            en("Does not bend, Force also filtered, Mass added to small elements: as in a Drop Test."),
            en("Follow for: with 0, forty passes of a wave through everything. Type a time when the bodies are apart at the start."),
        ],
        creates: en("Impact.n with its moments and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The chart shows where the energy is: what is taken for good went into lasting strain, friction and breaking. The computation is judged by the energy that is missing or too much, in joules and as a part of what was given: above 1 % use it with care, above 5 % take smaller elements. After something was let go, the unbalance left behind is given in g·mm with the force it pulls with, and an Unbalance Response study can take it from here; the rest is taken to have been in balance before. Whether a shield tears depends on the size of its elements: use three or more through its thickness and compare with a finer mesh. Metals that are strained fast are stronger than computed here, so the lasting strain is on the safe side and the force too low."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Impact); engines::impact -> kangal_analysis::structure::impact::compute_impact_on", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_case_containment",
        summary: en("Adds an Impact study in which a piece breaks off a turning body: does what is around it hold the piece, and what is left of the balance?"),
        when: en("For the hood of a grinding wheel, the housing of a fan, a pump or a turbine wheel, the guard of a saw blade or a cutter, the box around a flywheel."),
        steps: &[
            en("Analyse the turning body and the body around it, with three elements or more through the wall that is to hold."),
            en("Click Containment and click a round face or the bore of the turning body: that names the body and its axis, and of two bodies the other one is to hold the piece."),
            en("Type how fast it turned, say what breaks off and type the plastic strain the wall breaks at, then click OK."),
            en("Hold the body around it where it is held, and give the shaft its Shaft Bearings."),
            en("Click Compute. Results say whether it held, bulged, tore or was gone through."),
        ],
        inputs: &[
            en("A piece breaks off: the body that turned. Should hold it: the bodies around it, eight at most."),
            en("What flies: what lies beyond a plane, which is half of the body until you say another one; the piece with these faces; or all of the body."),
            en("Breaks along: click a flat face, or an edge the plane is square to, or choose a plane of an axis system, or type the way and a point. The Other Side Breaks Off turns it round."),
            en("Faces of the piece: click the faces of a blade, a tooth or an arm. It breaks where they end, of several ends at the one nearest to the axis. Only what hangs together with these faces flies."),
            en("It turned with, and its axis: proposed from the round faces of the body, until you click or type another one. Every place of the piece starts with the speed it had."),
            en("Breaks at a plastic strain of: from tests of the material of the wall; it decides between bulged and through, and has to be typed."),
            en("Starts from the state of: a Static study in which the body turns, so that the piece brings its stress along."),
        ],
        creates: en("Containment.n, an Impact study, with its moments and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Results give for each wall its lasting strain, the energy that took, the part of it that broke and the longest way across the largest hole; besides, the mass of the piece, the unbalance it leaves, the force that pulls at the axis with, and the hardest push on each Shaft Bearing. An Unbalance Response study can take the unbalance from here and says how the shaft runs on with it. The piece breaks off along the sides of the elements, so its mass follows their size: it stands in Results. What is left turns on; supports and joints that would stop it do not act, which is said, and without Shaft Bearings it is free and moves off the other way. For a first thickness without a mesh there are the pieces of a turning body in Hand Calculation."),
        dev: dev("commands::analysis_studies::StudySetup::containment; engines::impact::apart -> kangal_analysis::structure::impact::compute_impact_on", FILES, "Analysis::studies (analysis::Study)"),
    },
];
