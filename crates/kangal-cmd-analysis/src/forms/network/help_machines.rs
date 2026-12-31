// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of the components of Flow Network that turn, and of what steers
//! them.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/network.rs",
    "crates/kangal-cmd-analysis/src/forms/network/asked.rs",
    "crates/kangal-cmd-analysis/src/forms/network/machines.rs",
    "crates/kangal-network/src/lib.rs",
];

pub(super) const PUMP: ToolHelp = ToolHelp {
        id: "ana_net_pump",
        summary: en("Joins two points by a pump or a fan."),
        when: en("For liquids, and for air that is hardly pressed."),
        steps: &[
            en("Type the two points."),
            en("Type one point of it, paste its curve, or let the curve be computed from a wheel, then OK."),
        ],
        inputs: &[
            en("Both points are numbers of your choice: components with the same number meet there."),
            en("One point: 4/3 of its head at no flow, nothing at twice its flow. Its curve: rows of flow, head or pressure, and efficiency."),
            en("One point, a wheel is sized for it: a centrifugal pump or an axial fan of that duty, whose curve is computed from its dimensions. A Bladed Wheel of the document: the curve of a drawn pump, whose volute is taken to suit the flow that meets its blades best."),
            en("Gap: of a pump that between wheel and housing around the eye, of a fan that over its blades. Roughness of the walls of a pump: 0.01 mm machined, 0.05 to 0.3 mm cast. Both cost head and efficiency."),
            en("Gives: a head in metres, or a pressure at a density, as the makers of fans say it."),
            en("Speed these values are for: at others the flow goes with the speed, the head with its square."),
            en("On shaft, Turns for one of the shaft, Runs at: the shaft that turns it by its number and the gear between them; without a shaft it runs at an even speed."),
        ],
        creates: en("Pump or Fan.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("A curve from dimensions is good to about a tenth, and to a fifth or worse below half the flow the machine is made for, or once a fan has stalled: the chart shows between which lines it lies. Without a speed that suits the duty no wheel can be sized. An efficiency of 0 at no flow is not used. The liquid is not looked at inside: whether it boils at the inlet is told by the pressure there."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };

pub(super) const COMPRESSOR: ToolHelp = ToolHelp {
        id: "ana_net_compressor",
        summary: en("Joins two points by a compressor with its map."),
        when: en("For turbochargers, blowers and gas turbines."),
        steps: &[
            en("Type the two points."),
            en("Choose what is known: its map, one point, or a radial compressor wheel drawn in the document; then OK."),
        ],
        inputs: &[
            en("Both points are numbers of your choice: components with the same number meet there."),
            en("Its map: rows of speed, flow, pressure ratio and efficiency, at least two for each speed; pasted from a spreadsheet."),
            en("One point: a radial wheel is sized for it, and its map computed."),
            en("A Bladed Wheel: by its number among the wheels in the tree, with the vanes of its diffuser."),
            en("Pressure and temperature before it: the state the values are for; at others the map is corrected."),
            en("On shaft, Turns for one of the shaft, Runs at: the shaft that turns it by its number and the gear between them; without a shaft it runs at an even speed."),
        ],
        creates: en("Compressor.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("A computed map is an estimate from losses measured on other wheels; a measured one is better. Beyond the surge line it is told, but the surging itself is not real there."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };

pub(super) const TURBINE: ToolHelp = ToolHelp {
        id: "ana_net_turbine",
        summary: en("Joins two points by a turbine with its map."),
        when: en("For turbochargers, expanders and gas turbines."),
        steps: &[
            en("Type the two points."),
            en("Choose what is known: its map, one point, or a turbine wheel drawn in the document; then OK."),
        ],
        inputs: &[
            en("Both points are numbers of your choice: components with the same number meet there."),
            en("Its map: rows of speed, flow, pressure ratio before over behind, and efficiency."),
            en("One point: an axial or a radial stage is sized for it, and its map computed."),
            en("A Bladed Wheel: by its number among the wheels in the tree, with the guide vanes before it."),
            en("On shaft, Turns for one of the shaft, Runs at: the shaft that turns it by its number and the gear between them; without a shaft it runs at an even speed."),
        ],
        creates: en("Turbine.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("It works on a gas only. Swirl behind the wheel is lost."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };

pub(super) const DISC_ROOM: ToolHelp = ToolHelp {
        id: "ana_net_disc_room",
        summary: en("Joins two points by the room between a turning disc and a wall."),
        when: en("To find the pressure behind a wheel, the thrust it makes and the friction of the disc."),
        steps: &[
            en("Type the points at the inner and the outer edge, the radii and the gap, then OK."),
        ],
        inputs: &[
            en("Swirl of what flows in: how fast it turns, over the speed of the disc; 0.43 is that of a closed room."),
            en("The wall opposite turns too: the room between two discs of one rotor."),
            en("Pushes the shaft: which way the pressure in it presses the disc."),
            en("On shaft, Turns for one of the shaft, Runs at: the shaft that turns it by its number and the gear between them; without a shaft it runs at an even speed."),
        ],
        creates: en("Room beside a Disc.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("For turbulent flow and gaps wider than the layers on disc and wall. The thrust is counted against the pressure around the network."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };

pub(super) const FACE: ToolHelp = ToolHelp {
        id: "ana_net_face",
        summary: en("Lets a pressure push on a ring of a shaft along its axis."),
        when: en("For the front of a wheel, a balance piston, a step: together with the rooms beside discs it gives the load of the bearing."),
        steps: &[
            en("Type the shaft, the points whose pressure stands at both edges, and the radii, then OK."),
        ],
        inputs: &[
            en("Point at its inner and at its outer edge: the same number for an even pressure; else it grows with the area."),
        ],
        creates: en("Face under Pressure.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("Counted against the pressure around the network. The momentum of the flow through a wheel is not added."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };

pub(super) const SHAFT: ToolHelp = ToolHelp {
        id: "ana_net_shaft",
        summary: en("Adds a shaft that machines, motors and brakes turn together."),
        when: en("Where a machine drives another, or where a start or a stop is looked at."),
        steps: &[
            en("Give it a number, say how it turns, then OK."),
            en("Type the same number in the machines on it."),
        ],
        inputs: &[
            en("Freely: its speed is found. Inertia: of all that turns with it; Speed: where it starts."),
            en("At a held speed, or at a speed over time: the power that needs is found."),
            en("Friction: a torque, and one that grows with the speed."),
            en("Part of the driving power that arrives: less than 1 for losses of gears and bearings."),
        ],
        creates: en("Shaft.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("A machine with a gear turns with its own ratio. In a steady state a free shaft has the speed at which all torques are even."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };

pub(super) const MOTOR: ToolHelp = ToolHelp {
        id: "ana_net_motor",
        summary: en("Drives or brakes a shaft from outside the network."),
        when: en("For motors, starters, generators, propellers and loads."),
        steps: &[
            en("Type the shaft, choose how its torque goes with the speed, type its size, then OK."),
        ],
        inputs: &[
            en("Is the same at any speed; Falls to nothing at a speed (a starter); Follows an even power (a generator); Grows with the square of the speed (a propeller or a fan)."),
            en("Changes over time: a table of times and the part of its torque."),
            en("Controller: the number of the one that turns it up and down."),
        ],
        creates: en("Motor or Brake.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("A brake stops a shaft, it does not turn it backwards."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };

pub(super) const CONTROLLER: ToolHelp = ToolHelp {
        id: "ana_net_controller",
        summary: en("Keeps a temperature, a pressure, a flow or a speed by opening a valve or turning up a heater or a motor."),
        when: en("For thermostats, pressure regulators and governors."),
        steps: &[
            en("Give it a number, choose what it keeps and where it senses it."),
            en("Type the value wanted and the band, then OK."),
            en("Type the same number in the valve, heater or motor it steers."),
        ],
        inputs: &[
            en("Kelvins above boiling: of the vapour at a point, as the valve before an evaporator keeps them; it opens further when there are too many."),
            en("Band: the error that takes it from closed to open. Narrow bands act strongly and may swing."),
            en("Opens further when it is too low (a heater) or too high (a cooling valve)."),
            en("Takes away what is left of the error, and its reset time: without it an error is left that opens it far enough."),
        ],
        creates: en("Controller.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("Its output goes from 0 to 1. It senses at once: a slow sensor is not looked at."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
    };
