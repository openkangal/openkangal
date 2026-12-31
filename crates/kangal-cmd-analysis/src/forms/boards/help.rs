// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of the studies of circuit boards.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/boards/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/boards/mod.rs",
    "crates/kangal-boards/src/lib.rs",
];

const ON_FACES: &str = "commands::analysis_supports::OnFaces (What::Load(Load::Form))";
const LOADS: &str = "Study::loads (Load::Form)";

pub(super) const COOLED: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_board",
        summary: en("Adds a case that computes how warm a circuit board and each of its parts get, and how long their solder lasts."),
        when: en("When you know the board, its layers and the power of its parts, and want to see which junction gets too warm and what helps: more copper, vias, a heat sink, air."),
        steps: &[
            en("Draw the board as a plate with its holes and cut-outs, and give it a laminate as material (FR-4 laminate, for example)."),
            en("Click Circuit Board, say how many layers of copper it has, how much of them is copper and what the air does, and click OK."),
            en("Click Table of Board Parts and type or paste the parts with their places, sizes and powers; or add them one at a time with Board Part."),
            en("Add Copper Areas and Vias where the board has them."),
            en("Click Compute. Results shows the temperatures on the board and the parts, a table with the margin of every part, and where the heat goes."),
        ],
        inputs: &[
            en("Layers of copper and their thickness: 0.035 mm is the usual foil. The layers are spread evenly over the thickness of the board, the first on its top, the last on its bottom."),
            en("Copper share: how much of a layer is copper, 0 to 1. The outer layers count as tracks, the inner ones as planes with gaps or as tracks; planes conduct much better for the same share."),
            en("Laminate conducts along itself: from its data sheet. Through the board the conductivity of the material counts."),
            en("Air: still beside an upright board (its height is the size along the second axis), still above and below a level one, blown along the first axis, or a film coefficient of your own. With a flow study under Cooled or heated by, the films come from there, place by place."),
            en("Emissivity: 0.9 for lacquered boards and black parts, 0 leaves radiation out."),
            en("Temperature of a cold wall: of the housing that parts lean against with a gap filler."),
            en("Life of the solder: the solder, whether a cycle is switching on and off (from the temperature around to the ones computed) or the whole board cold and hot, how long each end lasts, and how many cycles a day. One of the events of a year takes the Board Events of the study instead, and a course of temperatures: hours and °C, straight in between, begun anew when it ends. Its cycles are counted, swings under 2 K passed over."),
            en("Life of the copper in plated holes: for every Vias of the study. How much the laminate grows in its thickness, below and above its glass point, stands in its data sheet. The strain gathers in the middle of the hole or at a knee: 1 is the best case, published papers name 2.5 to 5, and at 2.5 the life falls to a tenth."),
            en("The Weibull slope of the holes says how little their lives scatter; 4 is a start of ours, no published value."),
            en("The size of the cells comes from the mesh of the study."),
        ],
        creates: en("Circuit Board.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Each part is two resistances from its junction, to the board and to the top of its case, as data sheets give them; this is good to about 10 to 30 %. The life of solder is a rule fitted to tests: half or twice the number is normal, so compare designs with it rather than promise years. Failures over the years takes all places as independent and a group of vias as one; it says 1, 10 and 50 of 100 boards. Limits used up shows junctions and lives together, the worst first."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, BOARD); forms::boards::cooling -> kangal_boards::cool, solder::Soldered::life", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_board_part",
        summary: en("Puts a part with its power on a circuit board."),
        when: en("In a Circuit Board study or a Board Vibration study, once for each part. Table of Board Parts takes many at once."),
        steps: &[
            en("Type its middle in the axes of the part drawing, its size and its side."),
            en("Type its power and the two resistances of its data sheet, and click OK."),
        ],
        inputs: &[
            en("Middle: along the two axes of the part that lie in the board, usually X and Y, from the origin."),
            en("Top is the side from which the first axis turns anticlockwise into the second; for a board drawn in the XY plane it is the side towards Z."),
            en("Junction to board and junction to case, K/W: how much warmer the junction is than the board or the top of the case for each watt that goes that way."),
            en("Its top is cooled by the air, by a heat sink through a gap filler, or by a cold wall through one. A filler of thickness t, conductivity k and area A has t / (k A)."),
            en("Joined by, height of the solder and expansion: for the life of the solder and for vibration. Leads also have a stiffness and an area of solder."),
            en("Mass: for vibration."),
            en("It runs in pulses: the power is that while it is on; say for how long, how long one round of on and off is, and how much heat the part stores (its mass times its heat capacity). The table then has its highest temperatures, and a diagram a whole round. The longest round must be a whole number of rounds of the other parts."),
        ],
        creates: en("Board Part.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Take junction to board, not junction to ambient, from the data sheet: the second one already has a board and air in it."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
    ToolHelp {
        id: "ana_board_copper",
        summary: en("Gives a rectangle of one layer, or a whole layer, another share of copper."),
        when: en("For a plane under a hot part, a cut in a plane, or a layer that is not like the others."),
        steps: &[
            en("Say which layer and how much of it is copper there."),
            en("Type the place and the size, and click OK."),
        ],
        inputs: &[
            en("Layer: 1 is on the top."),
            en("Length and width 0: the whole layer."),
        ],
        creates: en("Copper Area.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Where two areas overlap, the later one counts."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
    ToolHelp {
        id: "ana_board_vias",
        summary: en("Puts plated holes through the board that carry heat to the other side."),
        when: en("Under a part with a thermal pad, or round it."),
        steps: &[
            en("Type the rectangle the vias stand in and how many there are."),
            en("Type their diameter and plating, and click OK."),
        ],
        inputs: &[
            en("Diameter as drilled; the plating grows inwards. 0.025 mm is usual."),
            en("Filling: 0 for empty holes, about 50 for solder, 390 for copper."),
        ],
        creates: en("Vias.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("They go through all layers and join them."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
    ToolHelp {
        id: "ana_board_event",
        summary: en("Says one thing that comes back during the year of a circuit board: switching on and off, or days that are cold and hot."),
        when: en("In a Circuit Board study whose life is made of the events of a year, once for each kind of event."),
        steps: &[
            en("In the study, switch Life of the solder on and choose one of the events of a year for a cycle."),
            en("Click Board Event, say what happens and how often a year, and click OK."),
            en("Click Compute. Results shows what each event uses up of the life of every part, and how many boards have failed over the years."),
        ],
        inputs: &[
            en("Switched on and off: from the temperature around to those computed. All of it cold and hot: two temperatures for the whole board, as in a chamber or outdoors."),
            en("Time at each end: the longer it lasts, the more the solder creeps."),
        ],
        creates: en("Board Event.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The shares of all events add up, whatever their order. A measured course of temperatures goes into the study itself, not here."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
    ToolHelp {
        id: "ana_board_body",
        summary: en("Says which of several bodies is the circuit board."),
        when: en("When the analysis is of a product, for example a board in its housing. With a single body it is not needed."),
        steps: &[en("Click a face of the board and click OK.")],
        inputs: &[en("Faces: any face of the board.")],
        creates: en("Board.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The other bodies do not take part in this study; a flow study can use all of them and give its films to the board."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
];

pub(super) const SHAKEN: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_board_shaken",
    summary: en("Adds a case that computes how a circuit board swings when its frame shakes, and how long the leads and the solder of its parts bear it."),
    when: en("For boards in vehicles, machines and aircraft, against a random vibration or a sine sweep."),
    steps: &[
        en("Draw the board as a plate and give it its material."),
        en("Click Board Vibration, say how the frame shakes, and click OK."),
        en("Hold the board: Clamp on the walls of its screw holes or on an edge that is gripped, Displacement 0 square to the board on an edge that only rests in a guide."),
        en("Add the parts with Table of Board Parts or Board Part: place, size, mass and how they are joined."),
        en("Click Compute. Results shows the swing of the board, its motions, and for every part the bow under it, the bow it bears and the hours until it fails."),
    ],
    inputs: &[
        en("At all frequencies at once: a density in g²/Hz that rises by 3 dB for each doubling, stays, and falls by 3 dB again. At one after the other: a sine of one size, taken at its worst frequency."),
        en("Once, by a blow: half a sine of so many g and so many seconds, 50 g and 11 ms for example. The motion of the board is followed in time."),
        en("Edges that rest resist tilting: a guide or a clip that grips a little lies between an edge that only rests and one that is clamped. Take the number from a measured frequency, not from a list."),
        en("Damping ratio: 0.05 is a usual start for a loaded board; measure it when it matters."),
        en("Motions looked for: enough of them carry most of the mass; Results says when they do not."),
        en("The size of the cells comes from the mesh of the study."),
    ],
    creates: en("Board Vibration.n with its restraints, loads, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The limit is a published rule for how far a board may bow under a part, taken here from how much it really bends at the part. The parts are masses only: they do not stiffen the board. The limit for a blow is six times that for shaking, from old tests of parts with leads; for balls and pads it is a guess."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, BOARD_SHAKEN); forms::boards::shaking -> kangal_boards::plate, shaking::shaken", FILES, "Analysis::studies (analysis::Study)"),
}];

pub(super) const PRESSED: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_board_pressed",
        summary: en("Adds a case that computes how a circuit board bends under forces at rest, and how much that strains it at the corners of its parts."),
        when: en("Before a bed of test needles is built, for plugs that are pushed in, and for boards that are pressed when they are mounted."),
        steps: &[
            en("Draw the board as a plate and give it its material."),
            en("Click Board Bending and click OK."),
            en("Hold the board where screws or supports are: Clamp, or Displacement 0 square to the board."),
            en("Add a Board Force for each needle or plug, and the parts with Table of Board Parts or Board Part."),
            en("Click Compute. Results shows the bent board, its strain, and the strain at every part."),
        ],
        inputs: &[
            en("Strain allowed at a part, millionths: from the maker of the part. It depends on the thickness of the board and on how fast it is bent, so the program names none; at 0 the strains are only shown."),
            en("Edges that rest resist tilting: 0 for an edge that lies loose."),
            en("The size of the cells comes from the mesh of the study."),
        ],
        creates: en("Board Bending.n with its restraints, loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The parts do not stiffen the board here, so its strain beside a large stiff part is higher in truth. Right under a needle the strain is a peak that depends on the patch."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, BOARD_PRESSED); forms::boards::pressing -> kangal_boards::plate::Plate::pressed", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_board_needle",
        summary: en("Presses on a circuit board at one place."),
        when: en("In a Board Bending study, once for each needle, plug or finger."),
        steps: &[
            en("Type the place in the axes of the part drawing."),
            en("Type the force and the side of the square it presses on, and click OK."),
        ],
        inputs: &[
            en("Force: above 0 it presses into the top, below 0 it pushes up from the bottom, as test needles do."),
        ],
        creates: en("Board Force.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("At least half of the patch must be on the board."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
];

pub(super) const TABLE: &[ToolHelp] = &[ToolHelp {
    id: "ana_board_parts",
    summary: en("Shows all parts of a circuit board in one table, to type, paste, copy from another case or read from a file."),
    when: en("In a Circuit Board study or a Board Vibration study, whenever there is more than a handful of parts."),
    steps: &[
        en("Click Add a part and type into the cells, or copy the parts in a spreadsheet, click the table and paste."),
        en("Switch The table shows to joints and mass for how the parts are soldered."),
        en("Click OK."),
    ],
    inputs: &[
        en("Pasted lines have the columns in the order shown; apart by tabs or semicolons. A part whose name is there already is changed, any other is added, and an empty cell changes nothing. A first line of headings is passed over."),
        en("Add one like this: a copy of the marked part beside it."),
        en("Parts of another case: so the heat and the vibration of a board need its parts only once."),
        en("Read from a file: the same table as text, or a board file of the Intermediate Data Format 3.0 (often .emn) with places and sides. Read its library file (.emp) as well: it has the sizes, heights, powers and resistances."),
    ],
    creates: en("Changes, adds and removes the Board Parts of the case; one undo step."),
    shortcuts: NONE,
    tips: en("Places are in the axes of the part drawing: draw the board from the same origin as the file has it."),
    dev: dev("forms::boards::table::PartsTable; import::idf::read", FILES, LOADS),
}];
