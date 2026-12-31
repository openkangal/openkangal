// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the studies of heat and their loads (docs/design/heat.md).

use super::analysis::{dev, FINER};
use super::{en, Text, ToolHelp, NONE};

const HEAT_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/kinds/heat.rs",
    "crates/kangal-cmd-analysis/src/engines/heat.rs",
    "crates/kangal-cmd-analysis/src/engines/heat_material.rs",
    "crates/kangal-analysis/src/heat/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/finer.rs",
];
pub(super) const HEAT_LOAD_FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/commands/analysis_supports.rs",
    "crates/kangal-cmd-analysis/src/commands/analysis_heat_values.rs",
    "crates/kangal-cmd-analysis/src/commands/analysis_load_table.rs",
    "crates/kangal-cmd-analysis/src/engines/heat_loads.rs",
];
/// Of every load whose value can change.
const FOLLOWS: Text = en("Temperature from: a point or a metal part of a computed Flow Network. In Heat over Time the whole course is followed, else the last moment or one you choose.");
pub(super) const TABLE: Text = en("Over time: in Heat over Time a table of times and values in place of the one value, as 0 20; 60 80; 60 20 or two columns of a spreadsheet; straight between the times, two values at one time are a jump, the last one stays.");

const BY_PLACE: Text = en("Differs from place to place, for a film coefficient and for heat for each area: by a formula of the place, such as 500 W/m2 * (1 + z / 60 mm), or from values at points pasted from a table (x y z in mm, then the value in W/(m\u{b2}\u{b7}K) or W/m\u{b2}). They act so many Times; a table over time changes how many.");
const WARMER_BY_PLACE: Text = en("Differs from place to place: so many K warmer than the temperature above, by a formula of the place, such as 80 K * z / 60 mm, or from values at points pasted from a table (x y z in mm, then K). With 0 \u{b0}C above, a table can hold the temperatures in \u{b0}C.");

const SLICE: Text = en("Bodies taken as: Whole bodies, or a slice of them, which is computed in a moment: flat across long or thin bodies, or round about an axis. Click a flat face to cut along it, or a round face or an edge for the axis. A Static study on the same slice and mesh takes its temperatures.");

pub(super) const CASE: Text =
    en("Case: which heat case it goes into; asked for only when there are several.");
pub(super) const FACES: Text = en("Faces: the faces it stands on; click one again to take it out. Named face groups can be marked too.");

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_heat",
        summary: en("Adds a case that finds the temperatures of the part when they no longer change."),
        when: en("To see how hot a part gets and where the heat goes: a housing with electronics, a brake, a wall between hot and cold."),
        steps: &[
            en("Click Steady Heat and OK. The ribbon now shows the loads of heat."),
            en("Say what brings heat in and what takes it out: Fixed Temperature, Convection, Heat Flow, Radiation, Heat Source."),
            en("Click Compute, then look at the temperatures or the heat flux in Results."),
        ],
        inputs: &[
            en("Name: Steady Heat.n by default."),
            SLICE,
            en("Cooled or heated by: a flow case with heat, when there is one. Its film coefficients act on all walls the fluid touches, except those with a fixed temperature or a convection of their own."),
            en("Compute the flow again until both agree: the walls of the flow get the temperatures found here and the flow is computed anew, round after round. Without it the fluid next to the walls stays as warm as the flow case has it, which is only right when its walls were about as warm. The same can be had with more to set: choose this study at Answered by in the flow study."),
            en("Heated by the field of: an Alternating Field study, when there is one. The heat it makes in every body goes in where it is made, also when the meshes differ."),
            FINER,
            en("What must stand still are the highest and the lowest temperature and the heat through each load."),
        ],
        creates: en("Steady Heat.n with its own loads, solution and sensors, on the mesh of the case that was current; one undo step."),
        shortcuts: NONE,
        tips: en("At least one fixed temperature, convection, radiation or flow is needed: without them the part would warm up for ever. The material needs its thermal conductivity. Bodies that are joined or touch pass heat at the full contact; a spring passes none."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::HeatSteady); engines::heat -> kangal_analysis::heat", HEAT_FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_case_heat_time",
        summary: en("Adds a case that follows the temperatures while they change."),
        when: en("To see how fast a part warms up or cools down, and how hot it gets on the way."),
        steps: &[
            en("Click Heat over Time, type how long it runs and the temperature it starts at, and click OK."),
            en("Add the loads of heat, then Compute. In Results choose a moment in the table or press Play."),
        ],
        inputs: &[
            SLICE,
            en("Runs for: from 0 to this time; 10 minutes by default."),
            en("Starts at: the even temperature of the part at time 0; or Start from: the temperatures of another heat case."),
            en("Cooled or heated by: a flow case with heat. The fluid next to the walls stays as warm as that case has it, so give its walls about the temperatures you expect."),
            en("Heated by the field of: an Alternating Field study, when there is one. The heat it makes in every body goes in where it is made, also when the meshes differ."),
            en("Error of a step: how far a step may be off, in K; smaller steps are made until it is met."),
            en("Moments kept: how many pictures there are, evenly spread."),
            en("End when nothing changes any more: it stops as soon as the temperatures would go no further than this, however long it runs; not while a load still changes or switches. End at a temperature: it stops when the warmest place gets there, from below or above, and the solution says when."),
            FINER,
        ],
        creates: en("Heat over Time.n with its own loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The material needs its density and heat capacity besides the conductivity. A sudden change at a face needs small elements there: use Thin Layers."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::HeatOverTime); engines::heat -> kangal_analysis::heat", HEAT_FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_fixed_temperature",
        summary: en("Gives faces a temperature that stays."),
        when: en("Where the temperature is known: a face on a cooled plate, a wall in boiling water."),
        steps: &[
            en("Click Fixed Temperature, click the faces, type the temperature and click OK."),
        ],
        inputs: &[CASE, FACES, en("Temperature: of the faces."), FOLLOWS, WARMER_BY_PLACE, TABLE],
        creates: en("Fixed Temperature.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("It gives and takes as much heat as is needed; Results says how much. When only the air around is known, use Convection."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::FixedTemperature)), rows in analysis_heat_values", HEAT_LOAD_FILES, "Study::loads (Load::FixedTemperature)"),
    },
    ToolHelp {
        id: "ana_convection",
        summary: en("Lets air or a liquid that passes by warm or cool faces."),
        when: en("For every face that touches air, water or oil."),
        steps: &[
            en("Click Convection, click the faces, type the film coefficient and the temperature around, and click OK."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("Film coefficient is: given, or that of still air, which follows from the shape of the faces and from how warm they get; then Up says which way is away from the ground."),
            en("Film coefficient: how well the heat goes over. Still air 5 to 25, a fan 25 to 250, flowing water 500 to 10000 W/(m\u{b2}\u{b7}K)."),
            en("Temperature around: of the air or liquid away from the face."),
            FOLLOWS,
            BY_PLACE,
            en("Table is of: in Heat over Time, which of the two the table below changes."),
            TABLE,
        ],
        creates: en("Convection.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("The film coefficient is the least certain number of most heat cases: try the lowest and the highest that can be. Still air counts each plane, cylinder or ball by itself, with nothing near that stops the stream; it does not hold for the inside of a pipe or for fins close together. No wind is in it."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Convection)), rows in analysis_heat_values", HEAT_LOAD_FILES, "Study::loads (Load::Convection)"),
    },
    ToolHelp {
        id: "ana_heat_flow",
        summary: en("Brings a known amount of heat in through faces."),
        when: en("When the power is known: a heater, a chip, the friction of a brake."),
        steps: &[
            en("Click Heat Flow, click the faces, type the heat and click OK."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("Heat: in W for all faces together, or for each area; positive goes in, negative comes out."),
            BY_PLACE,
            TABLE,
        ],
        creates: en("Heat Flow.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("A face without any load of heat lets none through."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::HeatFlow)), rows in analysis_heat_values", HEAT_LOAD_FILES, "Study::loads (Load::HeatFlow, Load::HeatFlux)"),
    },
    ToolHelp {
        id: "ana_radiation",
        summary: en("Lets faces radiate heat to their surroundings or to each other, and take it up from there."),
        when: en("For hot parts, from about 100 \u{b0}C on, and in a vacuum."),
        steps: &[
            en("Click Radiation, click the faces, type the emissivity and the temperature around, and click OK."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("Emissivity: from 0 to 1. Polished metal about 0.05, oxidised steel and paint 0.8 to 0.95."),
            en("The faces see: large surroundings only; each other and the surroundings past them; or each other only, when together they close a space."),
            en("Temperature around: of the surroundings."),
            FOLLOWS,
            TABLE,
        ],
        creates: en("Radiation.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("For faces that see each other add a Radiation with that setting for each emissivity: all of them in the case see each other, also over a gap to another body, and the other faces of the bodies stand in the way. Results says which part of the views the numbers missed."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Radiation)), rows in analysis_heat_values", HEAT_LOAD_FILES, "Study::loads (Load::Radiation)"),
    },
    ToolHelp {
        id: "ana_heat_source",
        summary: en("Makes heat inside bodies."),
        when: en("For a coil, a resistor or anything that carries a current."),
        steps: &[
            en("Click Heat Source, click a face of each body that makes heat, or none for all, type the heat and click OK."),
        ],
        inputs: &[
            CASE,
            en("Faces: they only say which bodies are meant; none: all of them."),
            en("Heat made inside: in W for these bodies together, even over their volume."),
            TABLE,
        ],
        creates: en("Heat Source.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("The heat has to leave somewhere: add convection, radiation or a fixed temperature."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::HeatSource)), rows in analysis_heat_values", HEAT_LOAD_FILES, "Study::loads (Load::HeatSource)"),
    },
];
