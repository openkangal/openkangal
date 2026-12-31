// SPDX-License-Identifier: AGPL-3.0-or-later
//! What travels on a wire of a chain, in words, and the units of a graph: it
//! has what the documents hold, but degrees and kelvins.

use crate::units::Quantity;

/// The name of a quantity on a wire; none for a plain number, which goes
/// anywhere.
pub(crate) fn travels(q: Quantity) -> Option<&'static str> {
    use Quantity as Q;
    Some(match q {
        Q::Length => "a length",
        Q::Angle => "an angle",
        Q::Area => "an area",
        Q::Volume => "a volume",
        Q::Mass => "a mass",
        Q::Density => "a density",
        Q::Inertia => "an inertia",
        Q::Force => "a force",
        Q::Moment => "a moment",
        Q::Pressure => "a pressure",
        Q::Energy => "an energy",
        Q::Temperature => "a temperature",
        Q::Time => "a time",
        Q::Frequency => "a frequency",
        Q::Velocity => "a speed",
        Q::Acceleration => "an acceleration",
        Q::AngularVelocity => "a speed of rotation",
        Q::AngularAcceleration => "a rotational acceleration",
        Q::Stiffness => "a stiffness of a support",
        Q::TemperatureDifference => "a temperature difference",
        Q::Power => "a power",
        Q::HeatFlux => "a heat flux",
        Q::HeatTransfer => "a heat transfer coefficient",
        Q::Illuminance => "an illuminance",
        Q::LuminousFlux => "a luminous flux",
        Q::LuminousIntensity => "a luminous intensity",
        Q::StressIntensity => "a stress intensity",
        Q::SoundPressure => "a sound pressure",
        Q::Level => "a level",
        Q::Voltage => "a voltage",
        Q::ElectricField => "an electric field",
        Q::Charge => "a charge",
        Q::Capacitance => "a capacitance",
        Q::Current => "a current",
        Q::CurrentDensity => "a current density",
        Q::FluxDensity => "a flux density",
        Q::MagneticField => "a magnetic field",
        Q::MagneticFlux => "a magnetic flux",
        Q::Inductance => "an inductance",
        Q::Resistance => "a resistance",
        Q::HeatDensity => "a heat density",
        Q::WaveFrequency => "a frequency of a wave",
        Q::SecondMoment => "a second moment of area",
        Q::Real => return None,
    })
}

/// `v` as the documents hold it, on a wire.
pub(crate) fn on_wire(q: Quantity, v: f64) -> f64 {
    match q {
        Quantity::Angle => v.to_degrees(),
        _ => v,
    }
}

/// The other way.
pub(crate) fn in_document(q: Quantity, v: f64) -> f64 {
    match q {
        Quantity::Angle => v.to_radians(),
        _ => v,
    }
}
