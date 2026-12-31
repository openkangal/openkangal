// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a number can measure and the units it can be shown in
//! (docs/design/parameters.md §6). One table for the dialogs, the measures,
//! the formulas and the analysis. Values are held in one unit per quantity,
//! whatever is shown; [`UnitDef::factor`] leads there.

use super::LengthUnit;
use crate::params::expr::Dim;

/// What a number is, with the unit it is held in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantity {
    /// mm.
    Length,
    /// Radians.
    Angle,
    /// mm².
    Area,
    /// mm³.
    Volume,
    /// No unit.
    Real,
    /// kg.
    Mass,
    /// kg/m³.
    Density,
    /// A moment or product of inertia, kg·mm² (mm, so that a small part's
    /// inertia does not round to zero).
    Inertia,
    /// N.
    Force,
    /// N·m.
    Moment,
    /// MPa: also stress and an elastic modulus.
    Pressure,
    /// J.
    Energy,
    /// K, on the absolute scale.
    Temperature,
    /// s.
    Time,
    /// Hz.
    Frequency,
    /// mm/s.
    Velocity,
    /// m/s².
    Acceleration,
    /// Turns in a minute.
    AngularVelocity,
    /// rad/s².
    AngularAcceleration,
    /// N/mm³: the push of an elastic support on a face by how far it gives.
    Stiffness,
    /// K: by how much something is warmer, not how warm it is.
    TemperatureDifference,
    /// W: heat in a second.
    Power,
    /// W/m².
    HeatFlux,
    /// W/(m²·K).
    HeatTransfer,
    /// lx: light on a square metre.
    Illuminance,
    /// lm: light in a second, as the eye takes it.
    LuminousFlux,
    /// cd: lm in a unit of solid angle.
    LuminousIntensity,
    /// MPa·√m: how much a crack is loaded, and what a material bears of it.
    StressIntensity,
    /// Pa: how far the pressure of a sound swings.
    SoundPressure,
    /// dB: a sound by the logarithm of its size.
    Level,
    /// V.
    Voltage,
    /// kV/mm, the same as MV/m.
    ElectricField,
    /// nC.
    Charge,
    /// pF.
    Capacitance,
    /// A.
    Current,
    /// A/mm².
    CurrentDensity,
    /// T.
    FluxDensity,
    /// kA/m, the same as A/mm.
    MagneticField,
    /// mWb: also the flux through all turns of a winding.
    MagneticFlux,
    /// mH.
    Inductance,
    /// Ohm.
    Resistance,
    /// W/cm³: heat made in each part of a body.
    HeatDensity,
    /// GHz: of an electromagnetic wave.
    WaveFrequency,
    /// mm⁴: a second moment of area.
    SecondMoment,
}

/// A unit values are shown in: held value = shown value · factor + offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnitDef {
    /// Its sign, also its name in the preferences.
    pub name: &'static str,
    /// The sign as written after a number, with its space.
    pub suffix: &'static str,
    pub factor: f64,
    pub offset: f64,
}

macro_rules! units {
    ($($name:literal => $factor:expr),+ $(,)?) => {
        const { &[$(UnitDef {
            name: $name,
            suffix: concat!(" ", $name),
            factor: $factor,
            offset: 0.0,
        }),+] }
    };
}

const PI: f64 = std::f64::consts::PI;
const IN: f64 = 25.4;
const FT: f64 = 304.8;
const LB: f64 = 0.453_592_37;
const LBF: f64 = 4.448_221_615_260_5;
/// The roots of a millimetre and of an inch in metres.
const ROOT_OF_MM: f64 = 0.031_622_776_601_683_79;
const ROOT_OF_IN: f64 = 0.159_373_774_505_092_3;

const TEMPERATURES: &[UnitDef] = &[
    UnitDef {
        name: "\u{b0}C",
        suffix: " \u{b0}C",
        factor: 1.0,
        offset: 273.15,
    },
    UnitDef {
        name: "K",
        suffix: " K",
        factor: 1.0,
        offset: 0.0,
    },
    UnitDef {
        name: "\u{b0}F",
        suffix: " \u{b0}F",
        factor: 5.0 / 9.0,
        offset: 459.67 * 5.0 / 9.0,
    },
];

impl Quantity {
    /// How many there are ([`Quantity::index`] is below it).
    pub const COUNT: usize = Quantity::SecondMoment as usize + 1;

    pub fn index(self) -> usize {
        self as usize
    }

    /// The units it can be shown in, the default first. Lengths and angles
    /// have their own types ([`LengthUnit`], `AngleUnit`).
    pub fn units(self) -> &'static [UnitDef] {
        match self {
            Quantity::Length | Quantity::Angle | Quantity::Real => &[],
            Quantity::Area => units! {
                "mm\u{b2}" => 1.0, "cm\u{b2}" => 100.0, "m\u{b2}" => 1e6,
                "in\u{b2}" => IN * IN, "ft\u{b2}" => FT * FT,
            },
            Quantity::Volume => units! {
                "mm\u{b3}" => 1.0, "cm\u{b3}" => 1e3, "m\u{b3}" => 1e9, "L" => 1e6,
                "in\u{b3}" => IN * IN * IN, "ft\u{b3}" => FT * FT * FT,
            },
            Quantity::Mass => units! {
                "kg" => 1.0, "g" => 1e-3, "t" => 1e3, "lb" => LB, "oz" => LB / 16.0,
            },
            Quantity::Density => units! {
                "kg/m\u{b3}" => 1.0, "g/cm\u{b3}" => 1e3, "kg/mm\u{b3}" => 1e9,
                "lb/in\u{b3}" => LB / (IN * IN * IN) * 1e9,
                "lb/ft\u{b3}" => LB / (FT * FT * FT) * 1e9,
            },
            Quantity::Inertia => units! {
                "kg\u{b7}mm\u{b2}" => 1.0, "kg\u{b7}m\u{b2}" => 1e6, "g\u{b7}mm\u{b2}" => 1e-3,
                "lb\u{b7}in\u{b2}" => LB * IN * IN, "lb\u{b7}ft\u{b2}" => LB * FT * FT,
            },
            Quantity::Force => units! {
                "N" => 1.0, "kN" => 1e3, "MN" => 1e6, "kgf" => 9.806_65,
                "lbf" => LBF, "kip" => 1e3 * LBF,
            },
            Quantity::Moment => units! {
                "N\u{b7}m" => 1.0, "N\u{b7}mm" => 1e-3, "kN\u{b7}m" => 1e3,
                "lbf\u{b7}in" => LBF * IN * 1e-3, "lbf\u{b7}ft" => LBF * FT * 1e-3,
            },
            Quantity::Pressure => units! {
                "MPa" => 1.0, "Pa" => 1e-6, "kPa" => 1e-3, "GPa" => 1e3, "bar" => 0.1,
                "psi" => LBF / (IN * IN), "ksi" => 1e3 * LBF / (IN * IN),
            },
            Quantity::Energy => units! {
                "J" => 1.0, "mJ" => 1e-3, "kJ" => 1e3, "lbf\u{b7}in" => LBF * IN * 1e-3,
                "lbf\u{b7}ft" => LBF * FT * 1e-3,
            },
            Quantity::Temperature => TEMPERATURES,
            Quantity::Time => units! {
                "s" => 1.0, "ms" => 1e-3, "min" => 60.0, "h" => 3600.0,
            },
            Quantity::Frequency => units! { "Hz" => 1.0, "kHz" => 1e3, "MHz" => 1e6 },
            Quantity::Velocity => units! {
                "mm/s" => 1.0, "m/s" => 1e3, "in/s" => IN, "ft/s" => FT,
            },
            Quantity::Acceleration => units! {
                "m/s\u{b2}" => 1.0, "mm/s\u{b2}" => 1e-3, "in/s\u{b2}" => IN * 1e-3,
                "ft/s\u{b2}" => FT * 1e-3,
            },
            Quantity::AngularVelocity => units! {
                "rpm" => 1.0, "rad/s" => 30.0 / PI, "deg/s" => 1.0 / 6.0,
            },
            Quantity::AngularAcceleration => units! {
                "rad/s\u{b2}" => 1.0, "deg/s\u{b2}" => PI / 180.0,
            },
            Quantity::Stiffness => units! {
                "N/mm\u{b3}" => 1.0, "N/m\u{b3}" => 1e-9, "lbf/in\u{b3}" => LBF / (IN * IN * IN),
            },
            Quantity::TemperatureDifference => units! {
                "K" => 1.0, "\u{b0}C" => 1.0, "\u{b0}F" => 5.0 / 9.0,
            },
            Quantity::Power => units! {
                "W" => 1.0, "mW" => 1e-3, "kW" => 1e3, "hp" => 550.0 * 12.0 * IN * LBF * 1e-3,
            },
            Quantity::HeatFlux => units! {
                "W/m\u{b2}" => 1.0, "kW/m\u{b2}" => 1e3, "W/cm\u{b2}" => 1e4,
                "W/mm\u{b2}" => 1e6,
            },
            Quantity::HeatTransfer => units! {
                "W/m\u{b2}/K" => 1.0, "kW/m\u{b2}/K" => 1e3, "W/mm\u{b2}/K" => 1e6,
            },
            Quantity::Illuminance => units! {
                "lx" => 1.0, "klx" => 1e3, "fc" => 1.0 / (FT * FT * 1e-6),
            },
            Quantity::LuminousFlux => units! { "lm" => 1.0, "klm" => 1e3 },
            Quantity::LuminousIntensity => units! { "cd" => 1.0, "kcd" => 1e3 },
            Quantity::StressIntensity => units! {
                "MPa\u{221a}m" => 1.0, "MPa\u{221a}mm" => ROOT_OF_MM,
                "ksi\u{221a}in" => 1e3 * LBF / (IN * IN) * ROOT_OF_IN,
            },
            Quantity::SoundPressure => units! {
                "Pa" => 1.0, "mPa" => 1e-3, "kPa" => 1e3, "psi" => LBF / (IN * IN) * 1e6,
            },
            Quantity::Level => units! { "dB" => 1.0 },
            Quantity::Voltage => units! { "V" => 1.0, "mV" => 1e-3, "kV" => 1e3 },
            Quantity::ElectricField => units! {
                "kV/mm" => 1.0, "V/mm" => 1e-3, "V/m" => 1e-6, "MV/m" => 1.0,
                "kV/cm" => 0.1, "V/mil" => 1e-3 / 0.0254,
            },
            Quantity::Charge => units! { "nC" => 1.0, "pC" => 1e-3, "uC" => 1e3 },
            Quantity::Capacitance => units! { "pF" => 1.0, "nF" => 1e3, "uF" => 1e6 },
            Quantity::Current => units! { "A" => 1.0, "mA" => 1e-3, "kA" => 1e3 },
            Quantity::CurrentDensity => units! {
                "A/mm\u{b2}" => 1.0, "A/cm\u{b2}" => 0.01, "A/m\u{b2}" => 1e-6,
            },
            Quantity::FluxDensity => units! { "T" => 1.0, "mT" => 1e-3, "uT" => 1e-6 },
            Quantity::MagneticField => units! { "kA/m" => 1.0, "A/m" => 1e-3 },
            Quantity::MagneticFlux => units! { "mWb" => 1.0, "Wb" => 1e3, "uWb" => 1e-3 },
            Quantity::Inductance => units! {
                "mH" => 1.0, "uH" => 1e-3, "nH" => 1e-6, "H" => 1e3,
            },
            Quantity::Resistance => units! {
                "ohm" => 1.0, "mohm" => 1e-3, "uohm" => 1e-6, "kohm" => 1e3,
            },
            Quantity::HeatDensity => units! {
                "W/cm\u{b3}" => 1.0, "W/mm\u{b3}" => 1e3, "kW/m\u{b3}" => 1e-3,
                "W/m\u{b3}" => 1e-6,
            },
            Quantity::WaveFrequency => units! {
                "GHz" => 1.0, "MHz" => 1e-3, "kHz" => 1e-6, "Hz" => 1e-9, "THz" => 1e3,
            },
            Quantity::SecondMoment => units! {
                "mm\u{2074}" => 1.0, "cm\u{2074}" => 1e4, "m\u{2074}" => 1e12,
                "in\u{2074}" => IN * IN * IN * IN, "ft\u{2074}" => FT * FT * FT * FT,
            },
        }
    }

    /// The unit an area, a volume or a second moment has when it follows the length.
    pub(super) fn of_length(self, length: LengthUnit) -> Option<&'static UnitDef> {
        let base = match length {
            LengthUnit::Mm | LengthUnit::Um | LengthUnit::Nm => "mm",
            LengthUnit::Cm | LengthUnit::Dm => "cm",
            LengthUnit::M | LengthUnit::Km => "m",
            LengthUnit::Inch | LengthUnit::Thou => "in",
            LengthUnit::Foot | LengthUnit::FootInch | LengthUnit::Yard => "ft",
        };
        let power = match self {
            Quantity::Area => '\u{b2}',
            Quantity::Volume => '\u{b3}',
            Quantity::SecondMoment => '\u{2074}',
            _ => return None,
        };
        self.units()
            .iter()
            .find(|u| u.name.strip_suffix(power) == Some(base))
    }

    /// The name of the unit its values are held in, in plain letters: what
    /// agents read beside a number.
    pub fn held_in(self) -> &'static str {
        match self {
            Quantity::Length => "mm",
            Quantity::Angle => "rad",
            Quantity::Area => "mm2",
            Quantity::Volume => "mm3",
            Quantity::Real => "",
            Quantity::Mass => "kg",
            Quantity::Density => "kg/m3",
            Quantity::Inertia => "kg*mm2",
            Quantity::Force => "N",
            Quantity::Moment => "N*m",
            Quantity::Pressure => "MPa",
            Quantity::Energy => "J",
            Quantity::Temperature => "K",
            Quantity::Time => "s",
            Quantity::Frequency => "Hz",
            Quantity::Velocity => "mm/s",
            Quantity::Acceleration => "m/s2",
            Quantity::AngularVelocity => "rpm",
            Quantity::AngularAcceleration => "rad/s2",
            Quantity::Stiffness => "N/mm3",
            Quantity::TemperatureDifference => "K",
            Quantity::Power => "W",
            Quantity::HeatFlux => "W/m2",
            Quantity::HeatTransfer => "W/(m2*K)",
            Quantity::Illuminance => "lx",
            Quantity::LuminousFlux => "lm",
            Quantity::LuminousIntensity => "cd",
            Quantity::StressIntensity => "MPa*m^0.5",
            Quantity::SoundPressure => "Pa",
            Quantity::Level => "dB",
            Quantity::Voltage => "V",
            Quantity::ElectricField => "kV/mm",
            Quantity::Charge => "nC",
            Quantity::Capacitance => "pF",
            Quantity::Current => "A",
            Quantity::CurrentDensity => "A/mm2",
            Quantity::FluxDensity => "T",
            Quantity::MagneticField => "kA/m",
            Quantity::MagneticFlux => "mWb",
            Quantity::Inductance => "mH",
            Quantity::Resistance => "ohm",
            Quantity::HeatDensity => "W/cm3",
            Quantity::WaveFrequency => "GHz",
            Quantity::SecondMoment => "mm4",
        }
    }

    /// Its dimension in the formula language, and the factor from the unit
    /// it is held in to the language's own (mm, rad, kg, s, K).
    pub fn dim(self) -> (Dim, f64) {
        match self {
            Quantity::Length => (Dim::LENGTH, 1.0),
            Quantity::Angle => (Dim::ANGLE, 1.0),
            Quantity::Area => (Dim::AREA, 1.0),
            Quantity::Volume => (Dim::VOLUME, 1.0),
            Quantity::Real => (Dim::REAL, 1.0),
            Quantity::Mass => (Dim::MASS, 1.0),
            Quantity::Density => (Dim::DENSITY, 1e-9),
            Quantity::Inertia => (Dim::INERTIA, 1.0),
            Quantity::Force => (Dim::FORCE, 1e3),
            Quantity::Moment => (Dim::MOMENT, 1e6),
            Quantity::Pressure => (Dim::PRESSURE, 1e3),
            Quantity::Energy => (Dim::MOMENT, 1e6),
            Quantity::Temperature => (Dim::TEMPERATURE, 1.0),
            Quantity::Time => (Dim::TIME, 1.0),
            Quantity::Frequency => (Dim::FREQUENCY, 1.0),
            Quantity::Velocity => (Dim::VELOCITY, 1.0),
            Quantity::Acceleration => (Dim::ACCELERATION, 1e3),
            Quantity::AngularVelocity => (Dim::ANGULAR_VELOCITY, PI / 30.0),
            Quantity::AngularAcceleration => (Dim::ANGULAR_ACCELERATION, 1.0),
            Quantity::Stiffness => (Dim::STIFFNESS, 1e3),
            Quantity::TemperatureDifference => (Dim::TEMPERATURE, 1.0),
            Quantity::Power => (Dim::POWER, 1e6),
            Quantity::HeatFlux => (Dim::HEAT_FLUX, 1.0),
            Quantity::HeatTransfer => (Dim::HEAT_TRANSFER, 1.0),
            // The language has no light among its powers: plain numbers there.
            Quantity::Illuminance | Quantity::LuminousFlux | Quantity::LuminousIntensity => {
                (Dim::REAL, 1.0)
            }
            // The language has whole powers of a length only; the units are
            // read by `NumberFormat::parse_quantity`.
            Quantity::StressIntensity => (Dim::REAL, 1.0),
            Quantity::SoundPressure => (Dim::PRESSURE, 1e-3),
            Quantity::Level => (Dim::REAL, 1.0),
            Quantity::Voltage => (Dim::VOLTAGE, 1e6),
            Quantity::ElectricField => (Dim::ELECTRIC_FIELD, 1e9),
            Quantity::Charge => (Dim::CHARGE, 1e-9),
            Quantity::Capacitance => (Dim::CAPACITANCE, 1e-18),
            Quantity::Current => (Dim::CURRENT, 1.0),
            Quantity::CurrentDensity => (Dim::CURRENT_DENSITY, 1.0),
            Quantity::FluxDensity => (Dim::FLUX_DENSITY, 1.0),
            Quantity::MagneticField => (Dim::MAGNETIC_FIELD, 1.0),
            Quantity::MagneticFlux => (Dim::MAGNETIC_FLUX, 1e3),
            Quantity::Inductance => (Dim::INDUCTANCE, 1e3),
            Quantity::Resistance => (Dim::RESISTANCE, 1e6),
            Quantity::HeatDensity => (Dim::HEAT_DENSITY, 1e3),
            Quantity::WaveFrequency => (Dim::FREQUENCY, 1e9),
            Quantity::SecondMoment => (Dim::SECOND_MOMENT, 1.0),
        }
    }
}
