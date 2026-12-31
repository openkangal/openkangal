// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Nonlinear Static study (docs/design/nonlinear-case.md).

use super::analysis::{dev, FINER};
use super::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/kinds/nonlinear.rs",
    "crates/kangal-cmd-analysis/src/engines/nonlinear/mod.rs",
    "crates/kangal-cmd-analysis/src/commands/loading.rs",
    "crates/kangal-analysis/src/structure/nonlinear/mod.rs",
    "crates/kangal-fe/src/nonlinear/mod.rs",
];

const STEP_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/load_steps.rs",
    "crates/kangal-cmd-analysis/src/commands/load_steps.rs",
    "crates/kangal-cmd-analysis/src/engines/nonlinear/stepped.rs",
    "crates/kangal-fe/src/nonlinear/going_on.rs",
    "crates/kangal-fe/src/nonlinear/changing.rs",
];

/// Load Steps.
const STEPS: ToolHelp = ToolHelp {
    id: "ana_load_steps",
    summary: en("Makes a nonlinear case go by steps: in each, every load and every bolt goes to a value of its own, one after the other."),
    when: en("When the order counts: bolts tightened in turn, a press fit before the pressure, loads that come and go, repeated loading, building in stages, a body that folds and touches itself, a press fit pushed in little by little, a weld bead that appears, a clamp taken away, a load that rests for hours."),
    steps: &[
        en("Add a Nonlinear Static study with its restraints and loads, then click Load Steps."),
        en("Add a step, choose a load or bolt under In this step, say that it changes and give how many times its size it reaches at the end."),
        en("Click OK, then Compute. Results lists the states with the step they stand in."),
    ],
    inputs: &[
        en("What a step does not change stays as the step before left it."),
        en("Bolts go to so many times the tension they are tightened to; 0 leaves them loose. A bolt that a later step does not name keeps its length, so its tension changes with the others. Bolts named in no step are tightened together before the first."),
        en("Loads are named in one step at least, or switched off."),
        en("From other studies: temperatures and pressures that are led in. Displacements: all that restraints ask for, together."),
        en("Bodies, joined faces and restraints can come or go at the start of a step. What comes in the first step that names it was not there before. A body that comes is without stress in the shape the parts around it have then, at the temperature of its place or at one given; its loads rise over the step. What goes leaves its forces to the rest, evenly over the step."),
        en("It lasts: hours in which metals creep and plastics relax."),
        en("States kept in it: 1 keeps its end alone."),
    ],
    creates: en("The table of the study, and Loads set to By steps; one undo step. With no steps left the loads rise again."),
    shortcuts: NONE,
    tips: en("Steps added at the end go on from the state of the last run: only they are computed, as long as nothing else has changed and the results are kept. A changed step before them begins from the first again. A body can come and go when only joined faces hold it to others: bolts, springs, welds and connectors on it are refused. An elastic support can go but not come."),
    dev: dev("commands::load_steps::LoadSteps; engines::nonlinear::stepped -> kangal_fe::nonlinear::run_on", STEP_FILES, "Study::steps (analysis::LoadStep)"),
};

pub const ENTRIES: &[ToolHelp] = &[STEPS, ToolHelp {
    id: "ana_case_nonlinear",
    summary: en("Adds a case that follows a part while its loads grow: where it yields, how far it bends, what its bolts, welds, joints and faces carry, how it creeps, and the load at which it gives way."),
    when: en("When a static case shows stresses above the yield strength, when a thin part bends by more than its thickness, or for rubber."),
    steps: &[
        en("Click Nonlinear Static, say whether metals yield and whether it bends far, and how the loads go, then click OK."),
        en("Hold the part and add its loads, or copy them from a static case."),
        en("Click Compute, then pick a state in Results and look at the plastic strain and the curve of the load."),
    ],
    inputs: &[
        en("Metals yield: along the stress-strain curve of the material; without one at its yield strength, never carrying more."),
        en("It bends or turns far: the balance is that of the bent part. Needed for rubber. Welds, joints, struts, bolts and springs turn with the parts then."),
        en("Loads: they rise, rise and come off again, go to and fro once, or go by the table of Load Steps."),
        en("Largest, times the loads: with 5 the loads grow until the part gives way or five times is reached."),
        en("States kept on each way: 10 to start with."),
        en("The largest load stands, metals creep: so many hours at the temperature of the materials. Each metal that is to creep needs the values of its creep rate, each plastic or rubber that is to relax those of its relaxation; those of the library have none."),
        en("Go on beyond the largest load: for thin arches, domes and columns that snap over. The load is found step by step and may fall. Without bolts, faces that part or temperatures."),
        en("Bodies touch themselves (with large displacements): where a body folds, a spring closes or a ring is pinched, its parts press on each other instead of going through each other, with the friction given. Steps then go no further than what is surely free between them, so it takes longer; the notes say what touches in the end."),
        en("Overlaps come little by little: what the faces of connections that can part are drawn or set into each other presses over the first kept state or step, not all at once. For large press fits, and where friction or yielding makes the way matter."),
        en("Put elements right that get bad on the way (with large displacements): when elements get flat, lose their volume or no step goes on, the nodes inside go to better places, stress and lasting strain go over, balance is found again and the run goes on. The skin keeps its nodes, so a skin that folds still ends the run. The notes say how often, and what was lost."),
        en("Weak damping, to get over a snap: where the load finds no balance near by, the part moves on through a thin syrup to the next one. The notes say how much work it took. Not together with creep or the way beyond the largest load."),
        en("Begin a little bent: a straight column stays straight in a computation. It starts from one of its buckling shapes under these loads, off by the amount given."),
        en("Drawn as it is under its loads: for a blade, a spring or a rubber part that has its wanted shape only when loaded. The study looks for the shape to make, so that these loads bring it into the drawn one: it runs again and again and corrects by what it missed. The last run is the proof, and Results says what is left. Only for loads that rise or go by steps."),
        en("Temperatures: of a study of heat, led in on the Study Map; they strain the part as the loads grow."),
        FINER,
    ],
    creates: en("Nonlinear Static.n with its states and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("It takes many times as long as a static case: begin with a coarse mesh. When the load comes no further, Results says why and shows the last state in balance. What stays after the loads have come off is the lasting shape, and its stresses are the residual ones. Between faces that can part the picture shows the contact pressure, on one of the two faces. Rubber takes the laws of Neo-Hooke, Mooney-Rivlin, Yeoh and Ogden; the first two do not follow its stiffening near its end. Material from Test fits them to a measured curve and says where they are stable."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Nonlinear); engines::nonlinear -> kangal_analysis::structure::nonlinear", FILES, "Analysis::studies (analysis::Study)"),
}];
