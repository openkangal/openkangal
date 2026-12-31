// SPDX-License-Identifier: AGPL-3.0-or-later
//! Units of material values and of temperatures, and their conversion
//! (docs/design/material-data.md).

use crate::error::DataError;
use serde::{Deserialize, Serialize};

/// What a value measures. The comment names the unit of the interfaces, the
/// one every evaluation answers in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dimension {
    /// kg/mm³.
    Density,
    /// MPa = N/mm².
    Stress,
    /// A plain number.
    Ratio,
    /// 1/K.
    PerTemperature,
    /// mW/(mm·K) = N/(s·K); the same number as in W/(m·K).
    Conductivity,
    /// N·mm/(kg·K) = mJ/(kg·K); 1000 times the number in J/(kg·K).
    HeatCapacity,
    /// 1/s.
    Rate,
    /// s.
    Time,
    /// K.
    Temperature,
    /// N·s/mm² = MPa·s.
    Viscosity,
    /// MPa·√mm.
    Toughness,
    /// mm.
    Length,
    /// N·mm/mol = mJ/mol.
    MolarEnergy,
    /// N·mm/kg = mJ/kg.
    SpecificEnergy,
    /// Ω·mm.
    Resistivity,
    /// V/mm.
    ElectricField,
    /// V·s/mm²; one is a million tesla.
    FluxDensity,
    /// A/mm.
    MagneticField,
    /// mm³/kg.
    SpecificVolume,
    /// mm³/(kg·K).
    VolumePerTemperature,
    /// K/MPa.
    TemperaturePerStress,
    /// 1/MPa.
    PerStress,
    /// Heat a volume takes up, N·mm/(mm³·K) = MPa/K.
    VolumeHeat,
}

/// One row per unit: variant, text in files, dimension, factor to the unit
/// of the interfaces.
macro_rules! units {
    ($($variant:ident $text:literal $dim:ident $factor:expr;)*) => {
        /// The units a value can be given in.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum Unit { $(#[serde(rename = $text)] $variant,)* }

        impl Unit {
            pub const ALL: &'static [Unit] = &[$(Unit::$variant,)*];

            /// The text of the unit, as files and dialogs write it.
            pub fn text(self) -> &'static str {
                match self { $(Unit::$variant => $text,)* }
            }

            pub fn dimension(self) -> Dimension {
                match self { $(Unit::$variant => Dimension::$dim,)* }
            }

            /// The number of interface units in one of this unit.
            pub fn factor(self) -> f64 {
                match self { $(Unit::$variant => $factor,)* }
            }
        }
    };
}

/// One pound-force per square inch in MPa: 4.448 221 615 260 5 N / 645.16 mm².
const PSI: f64 = 4.448_221_615_260_5 / 645.16;
/// One pound per cubic inch in kg/mm³.
const LB_PER_IN3: f64 = 0.453_592_37 / 16_387.064;
/// One Btu/(h·ft·°F) in W/(m·K): 1055.055 852 62 J, 3600 s, 0.3048 m, 1.8.
const BTU_PER_H_FT_F: f64 = 1_055.055_852_62 * 1.8 / (3_600.0 * 0.304_8);

units! {
    KgPerM3 "kg/m3" Density 1e-9;
    GPerCm3 "g/cm3" Density 1e-6;
    KgPerMm3 "kg/mm3" Density 1.0;
    TonnePerMm3 "t/mm3" Density 1e3;
    LbPerIn3 "lb/in3" Density LB_PER_IN3;
    Pa "Pa" Stress 1e-6;
    KPa "kPa" Stress 1e-3;
    MPa "MPa" Stress 1.0;
    GPa "GPa" Stress 1e3;
    Psi "psi" Stress PSI;
    Ksi "ksi" Stress PSI * 1e3;
    One "1" Ratio 1.0;
    Percent "%" Ratio 1e-2;
    PerK "1/K" PerTemperature 1.0;
    MicroPerK "1e-6/K" PerTemperature 1e-6;
    PerF "1/F" PerTemperature 1.8;
    MicroPerF "1e-6/F" PerTemperature 1.8e-6;
    WPerMK "W/(m.K)" Conductivity 1.0;
    BtuPerHFtF "Btu/(h.ft.F)" Conductivity BTU_PER_H_FT_F;
    BtuInPerHFt2F "Btu.in/(h.ft2.F)" Conductivity BTU_PER_H_FT_F / 12.0;
    JPerKgK "J/(kg.K)" HeatCapacity 1e3;
    KJPerKgK "kJ/(kg.K)" HeatCapacity 1e6;
    BtuPerLbF "Btu/(lb.F)" HeatCapacity 4.186_8e6;
    PerSecond "1/s" Rate 1.0;
    Second "s" Time 1.0;
    Minute "min" Time 60.0;
    Hour "h" Time 3600.0;
    Kelvin "K" Temperature 1.0;
    DegreeC "C" Temperature 1.0;
    DegreeF "F" Temperature 1.0 / 1.8;
    PaS "Pa.s" Viscosity 1e-6;
    MilliPaS "mPa.s" Viscosity 1e-9;
    MicroPaS "uPa.s" Viscosity 1e-12;
    MPaSqrtM "MPa.m^0.5" Toughness 1_000_f64.sqrt();
    MPaSqrtMm "MPa.mm^0.5" Toughness 1.0;
    KsiSqrtIn "ksi.in^0.5" Toughness PSI * 1e3 * 25.4_f64.sqrt();
    Mm "mm" Length 1.0;
    Inch "in" Length 25.4;
    JPerMol "J/mol" MolarEnergy 1e3;
    KJPerMol "kJ/mol" MolarEnergy 1e6;
    JPerKg "J/kg" SpecificEnergy 1e3;
    KJPerKg "kJ/kg" SpecificEnergy 1e6;
    BtuPerLb "Btu/lb" SpecificEnergy 2.326e6;
    OhmM "ohm.m" Resistivity 1e3;
    OhmMm2PerM "ohm.mm2/m" Resistivity 1e-3;
    MicroOhmM "uohm.m" Resistivity 1e-3;
    NanoOhmM "nohm.m" Resistivity 1e-6;
    VPerMm "V/mm" ElectricField 1.0;
    KVPerMm "kV/mm" ElectricField 1e3;
    MVPerM "MV/m" ElectricField 1e3;
    VPerMil "V/mil" ElectricField 1.0 / 0.0254;
    Tesla "T" FluxDensity 1e-6;
    MilliTesla "mT" FluxDensity 1e-9;
    Gauss "G" FluxDensity 1e-10;
    APerM "A/m" MagneticField 1e-3;
    KAPerM "kA/m" MagneticField 1.0;
    Oersted "Oe" MagneticField 0.25 / std::f64::consts::PI;
    Cm3PerG "cm3/g" SpecificVolume 1e6;
    M3PerKg "m3/kg" SpecificVolume 1e9;
    Cm3PerGK "cm3/(g.K)" VolumePerTemperature 1e6;
    M3PerKgK "m3/(kg.K)" VolumePerTemperature 1e9;
    KPerMPa "K/MPa" TemperaturePerStress 1.0;
    KPerPa "K/Pa" TemperaturePerStress 1e6;
    PerMPa "1/MPa" PerStress 1.0;
    PerPa "1/Pa" PerStress 1e6;
    JPerCm3K "J/(cm3.K)" VolumeHeat 1.0;
    JPerM3K "J/(m3.K)" VolumeHeat 1e-6;
}

impl Dimension {
    /// The unit of the interfaces for this dimension, in words.
    pub fn interface_unit(self) -> &'static str {
        match self {
            Dimension::Density => "kg/mm3",
            Dimension::Stress => "MPa",
            Dimension::Ratio => "1",
            Dimension::PerTemperature => "1/K",
            Dimension::Conductivity => "mW/(mm.K)",
            Dimension::HeatCapacity => "mJ/(kg.K)",
            Dimension::Rate => "1/s",
            Dimension::Time => "s",
            Dimension::Temperature => "K",
            Dimension::Viscosity => "MPa.s",
            Dimension::Toughness => "MPa.mm^0.5",
            Dimension::Length => "mm",
            Dimension::MolarEnergy => "mJ/mol",
            Dimension::SpecificEnergy => "mJ/kg",
            Dimension::Resistivity => "ohm.mm",
            Dimension::ElectricField => "V/mm",
            Dimension::FluxDensity => "V.s/mm2",
            Dimension::MagneticField => "A/mm",
            Dimension::SpecificVolume => "mm3/kg",
            Dimension::VolumePerTemperature => "mm3/(kg.K)",
            Dimension::TemperaturePerStress => "K/MPa",
            Dimension::PerStress => "1/MPa",
            Dimension::VolumeHeat => "MPa/K",
        }
    }

    /// The units a dialog offers for this dimension.
    pub fn units(self) -> impl Iterator<Item = Unit> {
        Unit::ALL
            .iter()
            .copied()
            .filter(move |u| u.dimension() == self)
    }
}

impl Unit {
    /// Reads a unit as a user writes it: superscripts, a middle dot, a degree
    /// sign and spaces are accepted.
    pub fn parse(text: &str) -> Option<Unit> {
        let plain: String = text
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '°')
            .map(|c| match c {
                '³' => '3',
                '²' => '2',
                '·' | '*' => '.',
                'µ' | 'μ' => 'u',
                c => c,
            })
            .collect();
        Unit::ALL.iter().copied().find(|u| u.text() == plain)
    }

    /// What is zero in this unit, in interface units: only scales of
    /// temperature do not start at nothing.
    fn offset(self) -> f64 {
        match self {
            Unit::DegreeC => TemperatureUnit::Celsius.to_kelvin(0.0),
            Unit::DegreeF => TemperatureUnit::Fahrenheit.to_kelvin(0.0),
            _ => 0.0,
        }
    }

    /// `value` of this unit in interface units.
    pub fn to_interface(self, value: f64) -> f64 {
        value * self.factor() + self.offset()
    }

    /// `value` of this unit in the unit `to` of the same dimension.
    pub fn convert(self, value: f64, to: Unit) -> Result<f64, DataError> {
        if self.dimension() != to.dimension() {
            return Err(DataError::WrongUnit {
                unit: self,
                needed: to.dimension(),
            });
        }
        if self == to {
            return Ok(value);
        }
        if self.dimension() == Dimension::Temperature {
            return Ok((self.to_interface(value) - to.offset()) / to.factor());
        }
        Ok(value * self.factor() / to.factor())
    }

    /// The same for showing: without the last digits only the conversion
    /// made, so 2.71 g/cm3 is 2710 kg/m3.
    pub fn convert_to_show(self, value: f64, to: Unit) -> Result<f64, DataError> {
        let v = self.convert(value, to)?;
        Ok(format!("{v:.12e}").parse().unwrap_or(v))
    }
}

/// The scale temperatures are given on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TemperatureUnit {
    #[default]
    #[serde(rename = "K")]
    Kelvin,
    #[serde(rename = "C")]
    Celsius,
    #[serde(rename = "F")]
    Fahrenheit,
}

impl TemperatureUnit {
    pub fn to_kelvin(self, t: f64) -> f64 {
        match self {
            TemperatureUnit::Kelvin => t,
            TemperatureUnit::Celsius => t + 273.15,
            TemperatureUnit::Fahrenheit => (t - 32.0) / 1.8 + 273.15,
        }
    }

    pub fn of_kelvin(self, t: f64) -> f64 {
        match self {
            TemperatureUnit::Kelvin => t,
            TemperatureUnit::Celsius => t - 273.15,
            TemperatureUnit::Fahrenheit => (t - 273.15) * 1.8 + 32.0,
        }
    }
}
