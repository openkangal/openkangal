// SPDX-License-Identifier: AGPL-3.0-or-later
//! Physical quantities of the values of a condition and their units.
//! Design note: docs/design/analysis-conditions.md.
//!
//! The base units are those of the solvers: mm, N, s, K, kg, rad. Power
//! follows from them as N·mm/s = mW, so a flux is mW/mm² and a conductivity
//! in W/(m·K) has the same number in mW/(mm·K). A mass in kg times mm/s² is
//! 0.001 N: a solver multiplies by [`Quantity::KG_MM_S2_IN_N`].

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quantity {
    Number,
    Length,
    Angle,
    Time,
    Frequency,
    Force,
    ForcePerLength,
    Moment,
    Pressure,
    Stiffness,
    StiffnessPerArea,
    Mass,
    Density,
    Acceleration,
    AngularVelocity,
    AngularAcceleration,
    Temperature,
    Power,
    HeatFlux,
    HeatSource,
    HeatTransfer,
}

/// A unit: base value = value · factor + offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    pub symbol: &'static str,
    pub factor: f64,
    pub offset: f64,
}

const fn u(symbol: &'static str, factor: f64) -> Unit {
    Unit {
        symbol,
        factor,
        offset: 0.0,
    }
}

const LBF: f64 = 4.448_221_615_260_5;
const INCH: f64 = 25.4;
/// Pound-force per square inch in MPa.
const PSI: f64 = LBF / (INCH * INCH);

impl Unit {
    pub fn to_base(&self, x: f64) -> f64 {
        x * self.factor + self.offset
    }

    pub fn from_base(&self, x: f64) -> f64 {
        (x - self.offset) / self.factor
    }
}

impl Quantity {
    /// One kg·mm/s² in N.
    pub const KG_MM_S2_IN_N: f64 = 1e-3;

    /// The units of the quantity, the base unit first.
    pub fn units(self) -> &'static [Unit] {
        match self {
            Quantity::Number => const { &[u("", 1.0), u("%", 0.01)] },
            Quantity::Length => {
                const {
                    &[
                        u("mm", 1.0),
                        u("um", 1e-3),
                        u("cm", 10.0),
                        u("m", 1e3),
                        u("in", INCH),
                    ]
                }
            }
            Quantity::Angle => const { &[u("rad", 1.0), u("deg", PI / 180.0)] },
            Quantity::Time => {
                const { &[u("s", 1.0), u("ms", 1e-3), u("min", 60.0), u("h", 3600.0)] }
            }
            Quantity::Frequency => const { &[u("Hz", 1.0), u("kHz", 1e3)] },
            Quantity::Force => const { &[u("N", 1.0), u("kN", 1e3), u("MN", 1e6), u("lbf", LBF)] },
            Quantity::ForcePerLength => const { &[u("N/mm", 1.0), u("N/m", 1e-3), u("kN/m", 1.0)] },
            Quantity::Moment => {
                const {
                    &[
                        u("N·mm", 1.0),
                        u("N·m", 1e3),
                        u("kN·m", 1e6),
                        u("lbf·in", LBF * INCH),
                    ]
                }
            }
            Quantity::Pressure => {
                const {
                    &[
                        u("MPa", 1.0),
                        u("Pa", 1e-6),
                        u("kPa", 1e-3),
                        u("GPa", 1e3),
                        u("bar", 0.1),
                        u("N/mm²", 1.0),
                        u("psi", PSI),
                    ]
                }
            }
            Quantity::Stiffness => const { &[u("N/mm", 1.0), u("N/m", 1e-3), u("kN/mm", 1e3)] },
            Quantity::StiffnessPerArea => {
                const { &[u("N/mm³", 1.0), u("MPa/mm", 1.0), u("N/m³", 1e-9)] }
            }
            Quantity::Mass => {
                const {
                    &[
                        u("kg", 1.0),
                        u("g", 1e-3),
                        u("t", 1e3),
                        u("lb", 0.453_592_37),
                    ]
                }
            }
            Quantity::Density => const { &[u("kg/mm³", 1.0), u("kg/m³", 1e-9), u("g/cm³", 1e-6)] },
            Quantity::Acceleration => const { &[u("mm/s²", 1.0), u("m/s²", 1e3), u("g", 9806.65)] },
            Quantity::AngularVelocity => {
                const { &[u("rad/s", 1.0), u("rpm", PI / 30.0), u("deg/s", PI / 180.0)] }
            }
            Quantity::AngularAcceleration => const { &[u("rad/s²", 1.0), u("deg/s²", PI / 180.0)] },
            Quantity::Temperature => {
                const {
                    &[
                        u("K", 1.0),
                        Unit {
                            symbol: "°C",
                            factor: 1.0,
                            offset: 273.15,
                        },
                        Unit {
                            symbol: "°F",
                            factor: 5.0 / 9.0,
                            offset: 273.15 - 32.0 * 5.0 / 9.0,
                        },
                    ]
                }
            }
            Quantity::Power => const { &[u("mW", 1.0), u("W", 1e3), u("kW", 1e6)] },
            Quantity::HeatFlux => {
                const {
                    &[
                        u("mW/mm²", 1.0),
                        u("W/m²", 1e-3),
                        u("kW/m²", 1.0),
                        u("W/mm²", 1e3),
                    ]
                }
            }
            Quantity::HeatSource => const { &[u("mW/mm³", 1.0), u("W/m³", 1e-6), u("W/mm³", 1e3)] },
            Quantity::HeatTransfer => const { &[u("mW/(mm²·K)", 1.0), u("W/(m²·K)", 1e-3)] },
        }
    }

    /// The unit the solvers use.
    pub fn base_unit(self) -> &'static Unit {
        &self.units()[0]
    }

    /// The unit a dialog proposes and a default is shown in.
    pub fn usual_unit(self) -> &'static Unit {
        let symbol = match self {
            Quantity::Angle => "deg",
            Quantity::Density => "kg/m³",
            Quantity::AngularVelocity => "rpm",
            Quantity::Temperature => "°C",
            Quantity::Power => "W",
            Quantity::HeatFlux => "W/m²",
            Quantity::HeatSource => "W/m³",
            Quantity::HeatTransfer => "W/(m²·K)",
            _ => return self.base_unit(),
        };
        self.unit(symbol).unwrap_or(self.base_unit())
    }

    /// The unit of a symbol, if this quantity has it. Plain spellings are
    /// taken too: "N/mm2", "N.mm", "N*m", "C".
    pub fn unit(self, symbol: &str) -> Option<&'static Unit> {
        let wanted = plain(symbol);
        self.units().iter().find(|u| plain(u.symbol) == wanted)
    }
}

/// A symbol without the characters people write in different ways.
fn plain(symbol: &str) -> String {
    symbol
        .trim()
        .chars()
        .filter_map(|c| match c {
            '²' => Some('2'),
            '³' => Some('3'),
            '·' | '*' => Some('.'),
            'µ' | 'μ' => Some('u'),
            '°' | '^' | ' ' | '(' | ')' => None,
            c => Some(c),
        })
        .collect()
}
