// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a gas does between machines: it is heated, and it leaves through a
//! nozzle (one-dimensional, a perfect gas).

use super::{
    add_machine, described, num, Asked, Described, Machine, Num, Sized, KELVIN, MM, NEWTON, PASCAL,
    PLAIN, WATT,
};
use kangal_loop::Blocks;
use kangal_turbo::sizing::{Gas, SizingError, Total};
use std::f64::consts::PI;

pub(super) fn add(blocks: &mut Blocks) {
    add_machine::<Heating>(blocks);
    add_machine::<Nozzle>(blocks);
}

pub(super) const ALL: &[Described] = &[described::<Heating>(), described::<Nozzle>()];

/// `v` when it is a number above zero.
fn positive(v: f64, what: &'static str) -> Result<f64, SizingError> {
    match v.is_finite() && v > 0.0 {
        true => Ok(v),
        false => Err(SizingError::BadInput(what)),
    }
}

struct Heating;

impl Machine for Heating {
    const ID: &'static str = "sizing.heating@1";
    const TITLE: &'static str = "Gas Heating";
    const SUMMARY: &'static str = "The heat or fuel that brings a gas to a temperature";
    const INPUTS: &'static [Num] = &[
        num("mass_flow", PLAIN, "kg/s"),
        num("temperature", KELVIN, "Before it, K"),
        num("pressure", PASCAL, "Before it, Pa"),
        num("wanted", KELVIN, "The temperature behind it, K"),
        num("loss", PLAIN, "The part of the pressure it loses, 0 to 1").usual(0.05),
        num(
            "efficiency",
            PLAIN,
            "The part of the heat that reaches the gas",
        )
        .usual(0.95),
        num(
            "fuel_heat",
            PLAIN,
            "Heat of a kilogram of fuel, J/kg; 0: heated from outside",
        )
        .usual(43e6),
        num("heat_capacity", PLAIN, "Of the hot gas, J/(kg·K)").usual(Gas::COMBUSTION.cp),
    ];
    const OUTPUTS: &'static [Num] = &[
        num("heat", WATT, "The heat it takes"),
        num("fuel", PLAIN, "Fuel, kg/s"),
        num("outlet_flow", PLAIN, "Gas with the fuel in it, kg/s"),
        num("outlet_temperature", KELVIN, "K"),
        num("outlet_pressure", PASCAL, "Pa"),
    ];

    fn size(a: &Asked) -> Result<Sized, SizingError> {
        let flow = positive(a.at(0), "mass flow")?;
        let (from, to) = (positive(a.at(1), "temperature")?, a.at(3));
        let (loss, efficiency, fuel_heat) = (a.at(4), a.at(5), a.at(6));
        if !(to > from) {
            return Err(SizingError::BadInput("temperature wanted"));
        }
        if !(0.0..1.0).contains(&loss) {
            return Err(SizingError::BadInput("loss of pressure"));
        }
        if !(efficiency > 0.0 && efficiency <= 1.0) || !(fuel_heat >= 0.0) {
            return Err(SizingError::BadInput("efficiency"));
        }
        let heat = flow * positive(a.at(7), "heat capacity")? * (to - from) / efficiency;
        let fuel = if fuel_heat > 0.0 {
            heat / fuel_heat
        } else {
            0.0
        };
        let pressure = positive(a.at(2), "pressure")? * (1.0 - loss);
        Ok(Sized {
            values: [heat, fuel, flow + fuel, to, pressure]
                .map(|v| vec![v])
                .into(),
            warnings: Vec::new(),
        })
    }
}

struct Nozzle;

impl Machine for Nozzle {
    const ID: &'static str = "sizing.nozzle@1";
    const TITLE: &'static str = "Nozzle Size";
    const SUMMARY: &'static str =
        "The outlet and the thrust of a nozzle that narrows, at rest; the flow may be sonic there";
    const INPUTS: &'static [Num] = &[
        num("mass_flow", PLAIN, "kg/s"),
        num("temperature", KELVIN, "Total temperature before it, K"),
        num("pressure", PASCAL, "Total pressure before it, Pa"),
        num("outside", PASCAL, "Pressure outside, Pa").usual(101_325.0),
        num("efficiency", PLAIN, "Of the expansion, 0 to 1").usual(0.95),
        num("heat_capacity", PLAIN, "Of the gas, J/(kg·K)").usual(Gas::COMBUSTION.cp),
        num("gamma", PLAIN, "Ratio of its heat capacities").usual(Gas::COMBUSTION.gamma),
    ];
    const OUTPUTS: &'static [Num] = &[
        num("diameter", MM, "Of a round outlet"),
        num("jet_speed", PLAIN, "Speed of the gas in the outlet, m/s"),
        num("thrust", NEWTON, "At rest"),
    ];

    /// As in Saravanamuttoo and others, *Gas Turbine Theory*, chapter 3.
    fn size(a: &Asked) -> Result<Sized, SizingError> {
        let flow = positive(a.at(0), "mass flow")?;
        let before = Total {
            t: positive(a.at(1), "temperature")?,
            p: positive(a.at(2), "pressure")?,
        };
        let outside = positive(a.at(3), "pressure outside")?;
        let efficiency = a.at(4);
        let gas = Gas {
            cp: positive(a.at(5), "heat capacity")?,
            gamma: a.at(6),
        };
        if !(gas.gamma > 1.0 && gas.gamma < 2.0) {
            return Err(SizingError::BadInput("ratio of the heat capacities"));
        }
        let sonic = (gas.gamma - 1.0) / (gas.gamma + 1.0);
        if !(efficiency > sonic && efficiency <= 1.0) {
            return Err(SizingError::BadInput("efficiency"));
        }
        if before.p <= outside {
            return Err(SizingError::NoWork);
        }
        let critical = (1.0 - sonic / efficiency).powf(1.0 / gas.exponent());
        let p = outside.max(before.p * critical);
        let drop = efficiency * (1.0 - (p / before.p).powf(gas.exponent()));
        let speed = (2.0 * gas.cp * before.t * drop).sqrt();
        let area = flow * gas.r() * before.t * (1.0 - drop) / (p * speed);
        let thrust = flow * speed + (p - outside) * area;
        let diameter = 2.0 * (area / PI).sqrt();
        Ok(Sized {
            values: [diameter, speed, thrust].map(|v| vec![v]).into(),
            warnings: Vec::new(),
        })
    }
}
