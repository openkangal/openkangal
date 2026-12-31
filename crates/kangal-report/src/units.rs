// SPDX-License-Identifier: AGPL-3.0-or-later
//! Quantities, the unit their values are given in, and the unit each system shows them in.
//! Design note: docs/design/analysis-report.md.

use serde::{Deserialize, Serialize};

const LBF: f64 = 4.4482216152605;
const LB: f64 = 0.45359237;
const INCH: f64 = 0.0254;
const FOOT: f64 = 0.3048;
/// International table Btu in joules.
const BTU: f64 = 1055.05585262;

/// The units a whole report is written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitSystem {
    /// mm, N, MPa, kg, °C.
    #[default]
    Metric,
    /// m, N, Pa, kg, K.
    Si,
    /// in, lbf, psi, lb, °F.
    UsInch,
}

/// What a number is. The comment names the unit the caller gives the value in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantity {
    /// A number without a unit (strain, a factor).
    #[default]
    None,
    /// A fraction of one, shown in per cent.
    Share,
    /// mm
    Length,
    /// mm²
    Area,
    /// mm³
    Volume,
    /// rad, shown in degrees.
    Angle,
    /// kg
    Mass,
    /// kg/m³
    Density,
    /// N
    Force,
    /// N·mm
    Moment,
    /// MPa; also pressure and elastic modulus.
    Stress,
    /// N·mm
    Energy,
    /// N/mm, also a force along a line.
    Stiffness,
    /// s
    Time,
    /// Hz
    Frequency,
    /// mm/s
    Velocity,
    /// mm/s²
    Acceleration,
    /// rad/s
    AngularVelocity,
    /// K, on the absolute scale.
    Temperature,
    /// K, between two temperatures.
    TemperatureDifference,
    /// 1/K
    Expansion,
    /// W
    HeatFlow,
    /// W/m²
    HeatFlux,
    /// W/(m·K)
    Conductivity,
    /// W/(m²·K)
    HeatTransfer,
    /// J/(kg·K)
    SpecificHeat,
    /// Any other unit, by its symbol. It is never converted.
    Other(String),
}

/// How a value is shown: `shown = given * factor + offset`.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub symbol: String,
    pub factor: f64,
    pub offset: f64,
}

impl Unit {
    pub fn show(&self, given: f64) -> f64 {
        given * self.factor + self.offset
    }
}

impl Quantity {
    /// The unit of this quantity in `system`.
    pub fn unit(&self, system: UnitSystem) -> Unit {
        use UnitSystem::*;
        let foot2 = FOOT * FOOT;
        let btu_h = BTU / 3600.0;
        // One row per quantity: metric, SI, US inch.
        let row: [(&str, f64); 3] = match self {
            Quantity::None => [("", 1.0); 3],
            Quantity::Share => [("%", 100.0); 3],
            Quantity::Length => [("mm", 1.0), ("m", 1e-3), ("in", 1.0 / 25.4)],
            Quantity::Area => [("mm²", 1.0), ("m²", 1e-6), ("in²", 1.0 / 645.16)],
            Quantity::Volume => [("mm³", 1.0), ("m³", 1e-9), ("in³", 1.0 / 16387.064)],
            Quantity::Angle => [("°", 180.0 / std::f64::consts::PI); 3],
            Quantity::Mass => [("kg", 1.0), ("kg", 1.0), ("lb", 1.0 / LB)],
            Quantity::Density => [
                ("kg/m³", 1.0),
                ("kg/m³", 1.0),
                ("lb/in³", INCH * INCH * INCH / LB),
            ],
            Quantity::Force => [("N", 1.0), ("N", 1.0), ("lbf", 1.0 / LBF)],
            Quantity::Moment => [("N·m", 1e-3), ("N·m", 1e-3), ("lbf·in", 1.0 / (LBF * 25.4))],
            Quantity::Stress => [("MPa", 1.0), ("Pa", 1e6), ("psi", 1e6 * INCH * INCH / LBF)],
            Quantity::Energy => [("J", 1e-3), ("J", 1e-3), ("in·lbf", 1.0 / (LBF * 25.4))],
            Quantity::Stiffness => [("N/mm", 1.0), ("N/m", 1e3), ("lbf/in", 25.4 / LBF)],
            Quantity::Time => [("s", 1.0); 3],
            Quantity::Frequency => [("Hz", 1.0); 3],
            Quantity::Velocity => [("mm/s", 1.0), ("m/s", 1e-3), ("in/s", 1.0 / 25.4)],
            Quantity::Acceleration => [("mm/s²", 1.0), ("m/s²", 1e-3), ("in/s²", 1.0 / 25.4)],
            Quantity::AngularVelocity => [("rad/s", 1.0); 3],
            Quantity::Temperature => [("°C", 1.0), ("K", 1.0), ("°F", 1.8)],
            Quantity::TemperatureDifference => [("K", 1.0), ("K", 1.0), ("°F", 1.8)],
            Quantity::Expansion => [("1/K", 1.0), ("1/K", 1.0), ("1/°F", 1.0 / 1.8)],
            Quantity::HeatFlow => [("W", 1.0), ("W", 1.0), ("Btu/h", 1.0 / btu_h)],
            Quantity::HeatFlux => [("W/m²", 1.0), ("W/m²", 1.0), ("Btu/(h·ft²)", foot2 / btu_h)],
            Quantity::Conductivity => [
                ("W/(m·K)", 1.0),
                ("W/(m·K)", 1.0),
                ("Btu/(h·ft·°F)", FOOT / (btu_h * 1.8)),
            ],
            Quantity::HeatTransfer => [
                ("W/(m²·K)", 1.0),
                ("W/(m²·K)", 1.0),
                ("Btu/(h·ft²·°F)", foot2 / (btu_h * 1.8)),
            ],
            Quantity::SpecificHeat => [
                ("J/(kg·K)", 1.0),
                ("J/(kg·K)", 1.0),
                ("Btu/(lb·°F)", LB / (BTU * 1.8)),
            ],
            Quantity::Other(symbol) => {
                return Unit {
                    symbol: symbol.clone(),
                    factor: 1.0,
                    offset: 0.0,
                }
            }
        };
        let (symbol, factor) = row[match system {
            Metric => 0,
            Si => 1,
            UsInch => 2,
        }];
        let offset = match (self, system) {
            (Quantity::Temperature, Metric) => -273.15,
            (Quantity::Temperature, UsInch) => -459.67,
            _ => 0.0,
        };
        Unit {
            symbol: symbol.to_string(),
            factor,
            offset,
        }
    }
}
