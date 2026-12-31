// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: convection whose film follows from formulas
//! (docs/design/heat.md, "Turning surfaces", "Cooled walls", "Boiling walls").

use super::analysis::dev;
use super::study_heat::{CASE, FACES};
use super::{en, Text, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/heat_walls/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/heat_walls.rs",
    "crates/kangal-analysis/src/heat/blown.rs",
    "crates/kangal-analysis/src/heat/turning.rs",
    "crates/kangal-analysis/src/heat/cooled.rs",
];

const BOILING_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/heat_walls/boiling.rs",
    "crates/kangal-cmd-analysis/src/engines/boiling_walls.rs",
    "crates/kangal-analysis/src/heat/boiling.rs",
    "crates/kangal-matdata/src/boiling_water.rs",
];

const SCHEDULE: Text = en("Follows a schedule: a table takes the place of the numbers that change; its row names the columns. Straight between two rows, two rows at one time are a jump, the first and the last stay. A Steady Heat study, which knows no time, uses the last row.");
const FLUID: Text = en("Fluid: air at the pressure given, or your own values for water, oil or another gas. They are taken at the temperature of the fluid.");

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_blown_surface",
        summary: en("Cools or warms faces in a stream, with the film worked out from its speed."),
        when: en("For parts in the air of a fan or in the wind, pipes across a stream, and bores with water or air through them, when you know the speed but no film coefficient."),
        steps: &[
            en("Click Blown Surface and the faces."),
            en("Say what they are, type the speed, the size and how warm the fluid is, and click OK."),
            en("Compute: the solution says which film came out, with the Reynolds number."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("The faces are: flat and blown along, with a sharp front edge or stirred from the edge on, as behind a fan; a rod across the stream; a ball; or a bore."),
            en("Speed of the fluid: far from the faces, in a bore the mean one."),
            en("Length along the stream, or Diameter: the size the film goes by. It is typed, for the faces may be a part of something longer."),
            en("About how warm the faces get: the formulas take the fluid at the mean of this and its own temperature. A guess does; correct it when the result is far off."),
            en("Fluid: air at a height above the sea, water from 0 to 100 \u{b0}C, or your own values."),
        ],
        creates: en("Blown Surface.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("The film is the mean one over the faces: at a front edge it is higher, further down lower. Outside the speeds and sizes a formula was measured for the study refuses to compute and says so; then type a film in Convection, or compute the flow. Slow air also rises by its warmth: below about 0.5 m/s compare with still air."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, BLOWN_SURFACE)); engines::heat_walls -> kangal_analysis::heat::Blown", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_turning_surface",
        summary: en("Cools or warms faces that turn, with the film worked out from their speed."),
        when: en("For discs, shafts, wheels, rotors in a housing, brake discs, spindles, and bores with a flow through them, when you know the speed but no film coefficient."),
        steps: &[
            en("Click Turning Surface and the faces: only the sides of a disc, or only the round ones."),
            en("Say what they are, type the gap or the flow, the speed, and how warm the fluid is, and click OK."),
            en("For a run from cold to hot switch on Follows a schedule and type or paste its table."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("The faces are: a disc in the open, a disc beside a wall, a shaft in the open, round with a housing close by, or a bore with flow through it."),
            en("Turns about: the axis of the round faces, or of the largest circle of flat ones; or X, Y or Z through a point."),
            en("Temperature of the fluid: in a gap, that of the wall on the other side. Fluid that is dragged along warms up; that is added."),
            FLUID,
            en("Film at rest: the film is never less."),
            en("Speed, Flow, Temperature, Pressure from: a shaft, component or point of a computed Flow Network. Each takes the place of its column in the schedule."),
            SCHEDULE,
        ],
        creates: en("Turning Surface.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("The formulas are measured on smooth faces with nothing blown on them. When the size or the speed lies outside what was measured, the solution says so. For the housing side of a narrow gap add a second Turning Surface with the same gap. That a bore turns is left out."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, TURNING_SURFACE)); engines::heat_walls -> kangal_analysis::heat::Turning", FILES, "Study::loads (Load::Form), Item::rows"),
    },
    ToolHelp {
        id: "ana_cooled_wall",
        summary: en("Puts hot gas on a wall that a coolant passes through many small holes, without drawing them."),
        when: en("For linings of burners and furnaces, cooled blades and porous walls."),
        steps: &[
            en("Click Cooled Wall and the faces on the hot side."),
            en("Type the film and temperature of the hot gas, the coolant and its holes, and what it does once it is out, and click OK."),
            en("Give the cold side its own Convection."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("Coolant through the wall: kg in a second for each square metre of the wall, not of the holes."),
            en("Holes: diameter, length and the distance from hole to hole. They say how much heat the coolant takes from the wall on its way."),
            en("Once it is out: rows lay one film over the other, along the way the gas goes; or an effectiveness you know; or an even flow out of a porous wall; or nothing."),
            en("Temperature from: a point of a computed Flow Network as the hot gas; the coolant stays as typed."),
            en("Mixing: 0.05 was measured behind a burner, 0.15 within one, 0.01 in a calm wind tunnel. More mixing, less cover."),
            FLUID,
            SCHEDULE,
        ],
        creates: en("Cooled Wall.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("The effect is spread evenly: the hot spots between single holes are not seen. Rows assume that the jets stay on the wall; blown too hard they lift off and cover less. To compute the film itself use Blowing Wall in a flow case."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, COOLED_WALL)); engines::heat_walls -> kangal_analysis::heat::CooledWall", FILES, "Study::loads (Load::Form), Item::rows"),
    },
    ToolHelp {
        id: "ana_boiling_wall",
        summary: en("Cools warm faces with a liquid that boils on them: the bubbles take the more heat the warmer the wall is, and a note warns when there is more heat than they can take."),
        when: en("For boilers, heating rods, hot plates, steam generators, quenched or jacket-cooled parts and chips cooled by a boiling liquid."),
        steps: &[
            en("Click Boiling Wall and the faces the liquid wets."),
            en("Say what boils and at which pressure, how warm the liquid is, and of what the surface is, and click OK."),
            en("Compute, and read the first note of the solution: how near the wall is to the most the bubbles can take."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("Liquid: water from 0.01 to 1.5 MPa absolute, whose values are known, or your own values where it boils."),
            en("Temperature of the liquid: that at which it boils, or colder. A colder liquid can take more."),
            en("Film while it does not boil: from the flow past the wall, or by itself; it goes on beside the bubbles."),
            en("Surface: how well bubbles form on it, measured. Rough, scored or coated walls differ; then type your own factor."),
        ],
        creates: en("Boiling Wall.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("Formulas of Rohsenow for the bubbles and Zuber for the most heat, for a wide wall and a liquid that is not blown past: the temperature above boiling is good to about a quarter, the heat at a given temperature only to a factor of two. Past the most a film of vapour lies on the wall and it gets much hotter than told; that state is not computed. Not for vapour in narrow gaps or inside tubes that run dry."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, BOILING_WALL)); engines::boiling_walls -> kangal_analysis::heat::Boiling", BOILING_FILES, "Study::loads (Load::Form)"),
    },
];
