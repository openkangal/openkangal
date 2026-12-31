// SPDX-License-Identifier: AGPL-3.0-or-later
//! The names of quantities in files: rows and results of plugins, and what a
//! part keeps of them. A name never changes.

use super::Quantity as Q;

const KEYS: &[(Q, &str)] = &[
    (Q::Length, "length"),
    (Q::Angle, "angle"),
    (Q::Area, "area"),
    (Q::Volume, "volume"),
    (Q::Real, "number"),
    (Q::Mass, "mass"),
    (Q::Density, "density"),
    (Q::Inertia, "inertia"),
    (Q::Force, "force"),
    (Q::Moment, "moment"),
    (Q::Pressure, "pressure"),
    (Q::Energy, "energy"),
    (Q::Temperature, "temperature"),
    (Q::Time, "time"),
    (Q::Frequency, "frequency"),
    (Q::Velocity, "speed"),
    (Q::Acceleration, "acceleration"),
    (Q::AngularVelocity, "turning_speed"),
    (Q::AngularAcceleration, "angular_acceleration"),
    (Q::Stiffness, "stiffness"),
    (Q::TemperatureDifference, "temperature_difference"),
    (Q::Power, "power"),
    (Q::HeatFlux, "heat_flux"),
    (Q::HeatTransfer, "heat_transfer"),
    (Q::Illuminance, "illuminance"),
    (Q::LuminousFlux, "luminous_flux"),
    (Q::LuminousIntensity, "luminous_intensity"),
    (Q::StressIntensity, "stress_intensity"),
    (Q::SoundPressure, "sound_pressure"),
    (Q::Level, "level"),
    (Q::Voltage, "voltage"),
    (Q::ElectricField, "electric_field"),
    (Q::Charge, "charge"),
    (Q::Capacitance, "capacitance"),
    (Q::Current, "current"),
    (Q::CurrentDensity, "current_density"),
    (Q::FluxDensity, "flux_density"),
    (Q::MagneticField, "magnetic_field"),
    (Q::MagneticFlux, "magnetic_flux"),
    (Q::Inductance, "inductance"),
    (Q::Resistance, "resistance"),
    (Q::HeatDensity, "heat_density"),
    (Q::WaveFrequency, "wave_frequency"),
    (Q::SecondMoment, "second_moment"),
];

impl Q {
    /// Its name in files.
    pub fn key(self) -> &'static str {
        let own = KEYS.iter().find(|(q, _)| *q == self);
        own.map_or("number", |(_, key)| key)
    }

    pub fn from_key(key: &str) -> Option<Q> {
        KEYS.iter().find(|(_, k)| *k == key).map(|(q, _)| *q)
    }

    /// Every name, for a message.
    pub fn keys() -> impl Iterator<Item = &'static str> {
        KEYS.iter().map(|(_, key)| *key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_quantity_has_a_name_of_its_own() {
        assert_eq!(KEYS.len(), Q::COUNT);
        for (i, (q, key)) in KEYS.iter().enumerate() {
            assert_eq!(q.index(), i, "{key}");
            assert_eq!(Q::from_key(key), Some(*q));
            assert_eq!(q.key(), *key);
        }
        assert_eq!(Q::from_key("furlong"), None);
    }
}
