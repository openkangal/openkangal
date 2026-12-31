// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of plants whose fluid boils and of oil hydraulics.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/network/boiling.rs",
    "crates/kangal-model/src/analysis/forms/network/oil.rs",
    "crates/kangal-cmd-analysis/src/forms/network/plant.rs",
    "crates/kangal-cmd-analysis/src/forms/network/hydraulics.rs",
    "crates/kangal-network/src/mover.rs",
];

pub(super) const DISPLACER: ToolHelp = ToolHelp {
    id: "ana_net_displacer",
    summary: en("Joins two points by a compressor that sweeps a volume with every turn."),
    when: en("For the compressor of a refrigerator, an air conditioner or a heat pump, and for piston and screw compressors of gases."),
    steps: &[
        en("Type the point it draws from and the one it presses to, and the volume of a turn."),
        en("Type how much of it is filled and how close the work is to the ideal one, choose what turns it, then OK."),
    ],
    inputs: &[
        en("Both points are numbers of your choice: components with the same number meet there."),
        en("Volume of a turn: of all its cylinders together."),
        en("Filled: the part of the volume that is really drawn in; 0.7 to 0.95."),
        en("Ideal work over real work: 1 presses without losses; 0.6 to 0.8 is usual."),
        en("By the pressure ratio: both as a table over the pressure behind over that before, as data sheets give them."),
        en("Shaft: the number of the one that turns it, with the turns it makes for one of the shaft; 0 lets it run at a speed of its own."),
    ],
    creates: en("Compressor by Volume.n in the loads of the study; one undo step."),
    shortcuts: NONE,
    tips: en("All of its work ends in the fluid. It is told when drops of liquid come in; let a controller keep the vapour some kelvins above boiling with the valve before the evaporator."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
};

pub(super) const EXPANDER: ToolHelp = ToolHelp {
    id: "ana_net_expander",
    summary: en("Joins two points by a steam turbine: nozzles that pass what fits through them, and a wheel that takes work."),
    when: en("For the turbine of a steam plant or one driven by the vapour of another fluid, when no map of it is known."),
    steps: &[
        en("Type the two points and the area of its nozzles."),
        en("Type its efficiency and the speed that belongs to it, choose what it turns, then OK."),
    ],
    inputs: &[
        en("Both points are numbers of your choice: components with the same number meet there."),
        en("Area of the nozzles: with their losses, that is a few per cent less than drawn."),
        en("Ideal work over real work: here the part of the ideal work it gives, at its best speed."),
        en("Best speed: its torque falls straight with the speed, and at twice this speed it gives nothing."),
        en("Shaft: the number of the one that turns it, with the turns it makes for one of the shaft; 0 lets it run at a speed of its own."),
    ],
    creates: en("Steam Turbine.n in the loads of the study; one undo step."),
    shortcuts: NONE,
    tips: en("The steam may leave wet: the table of boiling fluids says how much of it is still vapour. Several stages behind each other are several of them on one shaft."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
};

pub(super) const CYLINDER: ToolHelp = ToolHelp {
    id: "ana_net_cylinder",
    summary: en("Adds a cylinder: a piston that the pressures of two points push out and in, with its mass and its load."),
    when: en("For presses, lifts, brakes and every drive with a rod."),
    steps: &[
        en("Type the points of its two rooms, its bore, rod and stroke."),
        en("Type the mass it moves and the load, then OK."),
        en("Look for what happens over time: in a steady state it is held where it starts."),
    ],
    inputs: &[
        en("Pushes out at point, pushes in at point: 0 leaves that side open to the air, as in a cylinder of one way."),
        en("Rod: on the side that is pushed in; a second rod on the other side makes it work both ways alike."),
        en("Volume that stays: in each room when the piston is all the way there, with the oil in the hoses."),
        en("Moves a mass: of the piston, the rod and all that goes with them."),
        en("Load: against the way out; below 0 it pulls out. Even or as a table over time."),
        en("Spring: loose when the rod is all the way in; it pushes back in."),
        en("Rubbing: while it slides, and just before it does. It holds a load only nearly: the rod creeps by less than a millimetre in a second."),
        en("Leak past the piston: at 100 bar between the rooms."),
    ],
    creates: en("Cylinder.n in the loads of the study; one undo step."),
    shortcuts: NONE,
    tips: en("Oil gives, so a mass on a cylinder swings; the volumes that stay and the air in the oil decide how slowly. The ends of the stroke give by some hundredths of a millimetre."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
};

pub(super) const FOUR_WAY: ToolHelp = ToolHelp {
    id: "ana_net_four_way",
    summary: en("Adds a valve with a spool that joins a supply and a tank to the two sides of a cylinder or motor, one way or the other."),
    when: en("For steering cylinders and oil motors: switched, over time, or by a controller."),
    steps: &[
        en("Type the points of supply, tank and both sides."),
        en("Type what one edge passes and where the spool is, then OK."),
    ],
    inputs: &[
        en("Flow coefficient of an edge: Kv fully open, in m\u{b3}/h of water at a difference of 1 bar. A data sheet with Q l/min at 70 bar over both edges has Kv near 0.06 Q / 5.9."),
        en("Lap: the part of its way the spool goes before an edge opens; below 0 all four edges are a little open in the middle."),
        en("Place of the spool: from -1 (supply to B) over 0 (shut) to 1 (supply to A), even or as a table over time. A controller moves it all the way instead: its output of a half is the middle."),
        en("Own frequency and damping: how quickly it follows."),
    ],
    creates: en("Four-Way Valve.n in the loads of the study; one undo step."),
    shortcuts: NONE,
    tips: en("It makes four flows in the table, one for each edge. A shut edge still passes a ten-millionth."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
};

pub(super) const OIL_PUMP: ToolHelp = ToolHelp {
    id: "ana_net_oil_pump",
    summary: en("Joins two points by a pump or a motor that moves a volume with every turn."),
    when: en("For gear, vane and piston pumps and for the motors of hydraulic drives."),
    steps: &[
        en("Type the two points and the volume of a turn."),
        en("Type what leaks and what rubs, choose the shaft, then OK."),
    ],
    inputs: &[
        en("Both points are numbers of your choice: components with the same number meet there."),
        en("Leak: back through its gaps at 100 bar between the two points."),
        en("Torque of its rubbing: whatever the pressure."),
        en("Shaft: the number of the one that turns it, with the turns it makes for one of the shaft; 0 lets it run at a speed of its own."),
    ],
    creates: en("Oil Pump or Motor.n in the loads of the study; one undo step."),
    shortcuts: NONE,
    tips: en("It is a pump while the pressure behind it is higher, and a motor that drives its shaft while it is lower. A pump that runs against a shut valve has no limit: put a relief valve beside it."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
};

pub(super) const FLOW_VALVE: ToolHelp = ToolHelp {
    id: "ana_net_flow_valve",
    summary: en("Joins two points by a valve that keeps its flow whatever the pressures."),
    when: en("For cylinders that have to move evenly under any load."),
    steps: &[
        en("Type the two points and the flow, then OK."),
    ],
    inputs: &[
        en("Both points are numbers of your choice: components with the same number meet there."),
        en("Keeps a flow: fully open, in litres a minute."),
        en("Needs a difference of: below it the flow falls with the root of the pressure; about 0.5 MPa is usual."),
        en("Opening: a part of the flow, even or as a table over time."),
        en("Controller: the number of the one that opens and closes it."),
    ],
    creates: en("Flow Control Valve.n in the loads of the study; one undo step."),
    shortcuts: NONE,
    tips: en("It keeps the flow both ways; put a check valve beside it to let it run back freely."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form, Item::rows)"),
};
