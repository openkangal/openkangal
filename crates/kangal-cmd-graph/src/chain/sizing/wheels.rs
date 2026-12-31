// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wheels: a pump, a fan, a radial compressor, an axial and a radial
//! turbine (`kangal_turbo::sizing`).

use super::{
    add_machine, described, num, Asked, Described, Machine, Num, Sized, DEGREES, KELVIN, KG_M3, MM,
    PASCAL, PLAIN, RPM, WATT,
};
use kangal_loop::Blocks;
use kangal_turbo::sizing::{
    axial_turbine, compressor, fan, pump, radial_turbine, Gas, SizingError, Total,
};

pub(super) fn add(blocks: &mut Blocks) {
    add_machine::<PumpWheel>(blocks);
    add_machine::<FanWheel>(blocks);
    add_machine::<CompressorWheel>(blocks);
    add_machine::<AxialTurbine>(blocks);
    add_machine::<RadialTurbine>(blocks);
}

pub(super) const ALL: &[Described] = &[
    described::<PumpWheel>(),
    described::<FanWheel>(),
    described::<CompressorWheel>(),
    described::<AxialTurbine>(),
    described::<RadialTurbine>(),
];

fn one(v: f64) -> Vec<f64> {
    vec![v]
}

const DIAMETER: Num = num("diameter", MM, "Outer diameter of the wheel");
const POWER: Num = num("power", WATT, "Power at the shaft");
const EFFICIENCY: Num = num("efficiency", PLAIN, "An estimate, 0 to 1");
const SPEED: Num = num("speed", RPM, "Speed of the shaft, 1/min");
const MASS_FLOW: Num = num("mass_flow", PLAIN, "kg/s");
const INLET_T: Num = num("temperature", KELVIN, "Total temperature at the inlet, K");
const INLET_P: Num = num("pressure", PASCAL, "Total pressure at the inlet, Pa");
const OUTLET_T: Num = num(
    "outlet_temperature",
    KELVIN,
    "Total temperature behind it, K",
);
const OUTLET_P: Num = num("outlet_pressure", PASCAL, "Total pressure behind it, Pa");
const CP: Num = num(
    "heat_capacity",
    PLAIN,
    "Of the gas at constant pressure, J/(kg·K)",
);
const GAMMA: Num = num("gamma", PLAIN, "Ratio of the heat capacities of the gas");

struct PumpWheel;

impl Machine for PumpWheel {
    const ID: &'static str = "sizing.pump@1";
    const TITLE: &'static str = "Pump Size";
    const SUMMARY: &'static str = "The measures of a pump wheel for a flow, a head and a speed";
    const INPUTS: &'static [Num] = &[
        num("flow", PLAIN, "Volume in a second, m³/s"),
        num("head", PLAIN, "Head, m"),
        SPEED,
        num("density", KG_M3, "Of the liquid, kg/m³").usual(998.0),
        num(
            "suction_head",
            PLAIN,
            "Head above vapour pressure at the inlet, m",
        )
        .optional(),
        num("blades", PLAIN, "How many blades").usual(6.0),
        num(
            "backsweep",
            DEGREES,
            "Blade angle at the outlet, from the radius",
        )
        .usual(65.0),
        num(
            "hub",
            MM,
            "Diameter of the hub; without it one that suits the wheel",
        )
        .optional(),
    ];
    const OUTPUTS: &'static [Num] = &[
        DIAMETER,
        num("width", MM, "Width of the outlet"),
        num("eye_diameter", MM, "Diameter of the inlet"),
        num("hub_diameter", MM, "Diameter of the hub"),
        num("length", MM, "Length along the axis"),
        num(
            "blade_inlet",
            DEGREES,
            "Blade angles at the inlet: hub, mean and tip",
        ),
        EFFICIENCY,
        POWER,
        num(
            "suction_need",
            PLAIN,
            "Head above vapour pressure it needs, m",
        ),
        num("specific_speed", PLAIN, "In 1/min, m³/s and m"),
    ];

    fn size(a: &Asked) -> Result<Sized, SizingError> {
        let duty = pump::Duty {
            volume_flow: a.at(0),
            head: a.at(1),
            speed: a.at(2),
            density: a.at(3),
            suction_head: a.maybe(4),
        };
        let choice = pump::Choice {
            blades: a.count(5),
            backsweep: a.at(6),
            hub_diameter: a.maybe(7),
            ..pump::Choice::default()
        };
        let p = pump::design(&duty, &choice)?;
        Ok(Sized {
            values: vec![
                one(p.diameter),
                one(p.width),
                one(p.eye_diameter),
                one(p.hub_diameter),
                one(p.length),
                p.blade_inlet.to_vec(),
                one(p.efficiency),
                one(p.power),
                one(p.suction_need),
                one(p.specific_speed),
            ],
            warnings: p.warnings,
        })
    }
}

struct FanWheel;

impl Machine for FanWheel {
    const ID: &'static str = "sizing.fan@1";
    const TITLE: &'static str = "Fan Size";
    const SUMMARY: &'static str = "The measures of an axial fan for a flow and a pressure rise";
    const INPUTS: &'static [Num] = &[
        num("flow", PLAIN, "Volume in a second, m³/s"),
        num("rise", PASCAL, "Rise of the total pressure, Pa"),
        SPEED.optional(),
        DIAMETER.optional(),
        num("density", KG_M3, "Of the gas, kg/m³").usual(1.2),
        num("blades", PLAIN, "How many blades").usual(9.0),
        num("hub_ratio", PLAIN, "Hub over tip diameter").usual(0.4),
        num("clearance", MM, "Gap between the blades and the duct").usual(1.0),
    ];
    const OUTPUTS: &'static [Num] = &[
        SPEED,
        DIAMETER,
        num("hub_diameter", MM, "Diameter of the hub"),
        num(
            "blade_inlet",
            DEGREES,
            "Blade angles at the front: hub, mean and tip",
        ),
        num(
            "blade_outlet",
            DEGREES,
            "Blade angles at the back: hub, mean and tip",
        ),
        num("chord", MM, "Lengths of the blade: hub, mean and tip"),
        EFFICIENCY,
        POWER,
    ];

    fn size(a: &Asked) -> Result<Sized, SizingError> {
        let duty = fan::Duty {
            volume_flow: a.at(0),
            pressure: a.at(1),
            speed: a.maybe(2),
            diameter: a.maybe(3),
            density: a.at(4),
        };
        let choice = fan::Choice {
            blades: a.count(5),
            hub_ratio: a.at(6),
            clearance: a.at(7),
            ..fan::Choice::default()
        };
        let f = fan::design(&duty, &choice)?;
        let of = |read: fn(&fan::Section) -> f64| f.sections.iter().map(read).collect();
        Ok(Sized {
            values: vec![
                one(f.speed),
                one(f.diameter),
                one(f.hub_diameter),
                of(|s| s.blade_inlet),
                of(|s| s.blade_outlet),
                of(|s| s.chord),
                one(f.efficiency),
                one(f.power),
            ],
            warnings: f.warnings,
        })
    }
}

struct CompressorWheel;

impl Machine for CompressorWheel {
    const ID: &'static str = "sizing.compressor@1";
    const TITLE: &'static str = "Compressor Size";
    const SUMMARY: &'static str = "The measures of a radial compressor stage";
    const INPUTS: &'static [Num] = &[
        MASS_FLOW,
        num(
            "pressure_ratio",
            PLAIN,
            "Total pressure behind it over that before it",
        ),
        SPEED.optional(),
        DIAMETER.optional(),
        INLET_T.usual(288.15),
        INLET_P.usual(101_325.0),
        num("blades", PLAIN, "How many full blades").usual(7.0),
        num(
            "backsweep",
            DEGREES,
            "Blade angle at the outlet, from the radius",
        )
        .usual(35.0),
        num("clearance", MM, "Gap between the blades and the casing").usual(0.3),
        CP.usual(Gas::AIR.cp),
        GAMMA.usual(Gas::AIR.gamma),
    ];
    const OUTPUTS: &'static [Num] = &[
        SPEED,
        DIAMETER,
        num("width", MM, "Width of the outlet"),
        num("eye_diameter", MM, "Diameter of the inlet"),
        num("hub_diameter", MM, "Diameter of the hub"),
        num("length", MM, "Length along the axis"),
        num("diffuser_diameter", MM, "Outer diameter of the diffuser"),
        EFFICIENCY,
        POWER,
        OUTLET_T,
        OUTLET_P,
    ];

    fn size(a: &Asked) -> Result<Sized, SizingError> {
        let duty = compressor::Duty {
            mass_flow: a.at(0),
            pressure_ratio: a.at(1),
            speed: a.maybe(2),
            diameter: a.maybe(3),
            inlet: Total {
                t: a.at(4),
                p: a.at(5),
            },
            gas: gas(a, 9),
        };
        let choice = compressor::Choice {
            blades: a.count(6),
            backsweep: a.at(7),
            clearance: a.at(8),
            ..compressor::Choice::default()
        };
        let c = compressor::design(&duty, &choice)?;
        Ok(Sized {
            values: vec![
                one(c.speed),
                one(c.diameter),
                one(c.width),
                one(c.eye_diameter),
                one(c.hub_diameter),
                one(c.length),
                one(c.diffuser.outlet_diameter),
                one(c.efficiency),
                one(c.power),
                one(c.outlet_total.t),
                one(c.outlet_total.p),
            ],
            warnings: c.warnings,
        })
    }
}

/// The gas of inputs `i` and the one after it.
fn gas(a: &Asked, i: usize) -> Gas {
    Gas {
        cp: a.at(i),
        gamma: a.at(i + 1),
    }
}

/// The work of a turbine, J/kg: the power its shaft has to give for each
/// kilogram that goes through.
fn work(a: &Asked, power: usize, flow: usize) -> f64 {
    a.at(power) / a.at(flow)
}

struct AxialTurbine;

impl Machine for AxialTurbine {
    const ID: &'static str = "sizing.axial_turbine@1";
    const TITLE: &'static str = "Axial Turbine Size";
    const SUMMARY: &'static str = "The measures of an axial turbine stage for the power wanted; its blades are taken to thin to half at the tip";
    const INPUTS: &'static [Num] = &[
        MASS_FLOW,
        num("power", WATT, "Power it has to give"),
        SPEED,
        INLET_T,
        INLET_P,
        num(
            "tip",
            MM,
            "Outer diameter of the blades; without it one that suits the load",
        )
        .optional(),
        CP.usual(Gas::COMBUSTION.cp),
        GAMMA.usual(Gas::COMBUSTION.gamma),
        num(
            "density",
            KG_M3,
            "Of the blades, kg/m³: for the pull on their roots",
        )
        .usual(8000.0),
        num("clearance", MM, "Gap over the blades").usual(0.3),
    ];
    const OUTPUTS: &'static [Num] = &[
        num("tip_diameter", MM, "Outer diameter of the blades"),
        num("hub_diameter", MM, "Diameter at their roots"),
        num("chord", MM, "Length of a blade"),
        num("blades", PLAIN, "How many blades"),
        num("vanes", PLAIN, "How many guide vanes before them"),
        EFFICIENCY,
        POWER,
        OUTLET_T,
        OUTLET_P,
    ];

    fn size(a: &Asked) -> Result<Sized, SizingError> {
        let duty = axial_turbine::Duty {
            mass_flow: a.at(0),
            work: work(a, 1, 0),
            speed: a.at(2),
            inlet: Total {
                t: a.at(3),
                p: a.at(4),
            },
            tip_diameter: a.maybe(5),
            gas: gas(a, 6),
        };
        let choice = axial_turbine::Choice {
            density: a.at(8),
            clearance: a.at(9),
            ..axial_turbine::Choice::default()
        };
        let t = axial_turbine::design(&duty, &choice)?;
        Ok(Sized {
            values: vec![
                one(t.rotor.tip_diameter),
                one(t.rotor.hub_diameter),
                one(t.rotor.chord),
                one(f64::from(t.rotor.blades)),
                one(f64::from(t.vanes.blades)),
                one(t.efficiency),
                one(t.power),
                one(t.outlet_total.t),
                one(t.outlet_total.p),
            ],
            warnings: t.warnings,
        })
    }
}

struct RadialTurbine;

impl Machine for RadialTurbine {
    const ID: &'static str = "sizing.radial_turbine@1";
    const TITLE: &'static str = "Radial Turbine Size";
    const SUMMARY: &'static str = "The measures of a radial turbine wheel for the power wanted";
    const INPUTS: &'static [Num] = &[
        MASS_FLOW,
        num("power", WATT, "Power it has to give"),
        SPEED.optional(),
        DIAMETER.optional(),
        INLET_T,
        INLET_P,
        num("blades", PLAIN, "How many blades").usual(12.0),
        CP.usual(Gas::COMBUSTION.cp),
        GAMMA.usual(Gas::COMBUSTION.gamma),
    ];
    const OUTPUTS: &'static [Num] = &[
        SPEED,
        DIAMETER,
        num("width", MM, "Width of the inlet at the rim"),
        num("hub_diameter", MM, "Diameter of the hub at the outlet"),
        num("outlet_diameter", MM, "Outer diameter of the outlet"),
        EFFICIENCY,
        POWER,
        OUTLET_T,
        OUTLET_P,
    ];

    fn size(a: &Asked) -> Result<Sized, SizingError> {
        let duty = radial_turbine::Duty {
            mass_flow: a.at(0),
            work: work(a, 1, 0),
            speed: a.maybe(2),
            diameter: a.maybe(3),
            inlet: Total {
                t: a.at(4),
                p: a.at(5),
            },
            gas: gas(a, 7),
        };
        let choice = radial_turbine::Choice {
            blades: a.count(6),
            ..radial_turbine::Choice::default()
        };
        let t = radial_turbine::design(&duty, &choice)?;
        Ok(Sized {
            values: vec![
                one(t.speed),
                one(t.diameter),
                one(t.width),
                one(t.hub_diameter),
                one(t.outlet_diameter),
                one(t.efficiency),
                one(t.power),
                one(t.outlet_total.t),
                one(t.outlet_total.p),
            ],
            warnings: t.warnings,
        })
    }
}
