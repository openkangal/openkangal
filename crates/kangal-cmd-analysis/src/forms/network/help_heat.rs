// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of the components of Flow Network that hold heat, and of holes
//! and wheels the fluid cools and pushes.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/network/heat.rs",
    "crates/kangal-model/src/analysis/forms/network/cooling.rs",
    "crates/kangal-cmd-analysis/src/forms/network/metal.rs",
    "crates/kangal-network/src/body.rs",
    "crates/kangal-network/src/solve/warm.rs",
];

pub(super) const METAL: ToolHelp = ToolHelp {
        id: "ana_net_metal",
        summary: en("Adds a part that holds heat: a wall, a rotor, a housing, the plates of a cooler."),
        when: en("When warming up, cooling down or the heat that soaks back after a stop matters, or where a clearance follows the heat."),
        steps: &[
            en("Give it a number, type its mass, heat capacity and temperature at the start, then OK."),
            en("Add Heat Paths that name this number."),
        ],
        inputs: &[
            en("Heat capacity: some 460 J/(kg K) for steel, 900 for aluminium; or a table by the temperature."),
            en("Heat made in it: by friction or a current."),
        ],
        creates: en("Metal Part.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("It has one temperature everywhere. Divide a thick part into several joined by Heat Paths. In the steady state it is as warm as its paths make it; without any it stays as it starts."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };

pub(super) const HEAT_PATH: ToolHelp = ToolHelp {
        id: "ana_net_heat_path",
        summary: en("Lets heat pass between a metal part and a stream, another metal part, the fluid at a point or the surroundings."),
        when: en("For cooled walls, blades in hot gas, bearings beside a hot wheel and housings in the open."),
        steps: &[
            en("Type the number of the metal part and choose where the heat goes."),
            en("Type how well it passes, then OK."),
        ],
        inputs: &[
            en("The stream through a component: type the two points it stands between; with several side by side the first one is taken."),
            en("Heat transfer: known at one flow and growing with it (to the power 0.8 when turbulent); the same at any flow; or computed, for a pipe or heater and for a room beside a disc."),
            en("Another metal part, surroundings: heat that passes for a kelvin, and the area that radiates times its emissivity."),
            en("Surroundings: their temperature, even or as a table over time."),
        ],
        creates: en("Heat Path.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("When nothing flows no heat goes into a stream. Give a housing a path to the surroundings, or it never cools down after a stop."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };

pub(super) const HOLES: ToolHelp = ToolHelp {
        id: "ana_net_holes",
        summary: en("Joins two points by holes in something that turns: they press the fluid outwards and take work for it."),
        when: en("For cooling air through discs and blades, and oil through shafts."),
        steps: &[
            en("Type the two points, the number and size of the holes and the radii they begin and end at."),
            en("Choose the shaft that turns them, then OK."),
        ],
        inputs: &[
            en("Radius of the inlet edge: a round edge lets much more through than a sharp one."),
            en("Swirl of what flows in: how fast it turns before the holes, over their speed there; 1 with them, 0 at rest. At a point that is the edge of a Room beside a Disc the room says it, and this does not count."),
            en("On shaft, Turns for one of the shaft, Runs at: the shaft that turns it by its number and the gear between them; without a shaft it runs at an even speed."),
        ],
        creates: en("Turning Holes.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("How much passes a hole follows from its edge, its length and the Reynolds number. What it loses where the stream has to turn into it is not looked at. Holes at one radius that do not turn are plain holes."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };

pub(super) const WHEEL_FLOW: ToolHelp = ToolHelp {
        id: "ana_net_wheel_flow",
        summary: en("Counts the pressure and the momentum of the flow that enters or leaves a wheel in the axial thrust of its shaft."),
        when: en("Beside Room beside a Disc and Face under Pressure, to find what the thrust bearing carries."),
        steps: &[
            en("Type the shaft, the points of the component the flow runs through, and whether it enters or leaves there."),
            en("Type the area across the flow and its angle to the axis, then OK."),
        ],
        inputs: &[
            en("Angle: 0 along the axis; 90 degrees is a radial flow, which pushes nothing; more turns back against the axis."),
        ],
        creates: en("Flow through a Wheel.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("Give a radial compressor its eye here (it enters), and its back and its shroud as rooms beside a disc. An axial wheel has a flow that enters and one that leaves."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };
