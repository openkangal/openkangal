// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which values a load can have, and which do nothing
//! (docs/design/analysis-options.md, "Loads").

use super::Load;

/// Is it a temperature there can be, °C?
fn is_temperature(celsius: f64) -> bool {
    celsius.is_finite() && celsius > -273.15
}

impl Load {
    /// Does it load nothing?
    pub fn is_zero(&self) -> bool {
        let none = |v: &[f64; 3]| v.iter().all(|x| *x == 0.0);
        match self {
            Load::Pressure(p) | Load::NormalForce(p) | Load::Temperature(p) => *p == 0.0,
            Load::DistributedForce(f) | Load::Bearing(f) | Load::Acceleration(f) => none(f),
            Load::Remote { force, moment, .. } => none(force) && none(moment),
            Load::Liquid { density, .. } => *density == 0.0,
            Load::Rotation { speed, spin_up, .. } => *speed == 0.0 && *spin_up == 0.0,
            // Zero is a temperature as any other.
            Load::FixedTemperature(_) => false,
            Load::HeatFlow(q)
            | Load::HeatFlux(q)
            | Load::HeatSource(q)
            | Load::FrictionHeat(q)
            | Load::Current { amps: q, .. } => *q == 0.0,
            Load::MovingHeat(m) => m.power == 0.0,
            // Zero volts are where the current goes.
            Load::StillAir { .. } | Load::Voltage(_) | Load::HeatSymmetry => false,
            Load::Inlet { amount, .. } => amount.value() == 0.0,
            Load::Zone(z) => z.is_zero(),
            // The pressure around is one as any other.
            Load::OpenEnd { .. } => false,
            Load::MovingWall {
                slides,
                turns,
                roughness,
                slips,
            } => none(slides) && *turns == 0.0 && *roughness == 0.0 && !slips,
            Load::Form(f) => f.is_idle(),
            Load::Convection { film: much, .. }
            | Load::Radiation {
                emissivity: much, ..
            } => *much == 0.0,
        }
    }

    pub(in crate::analysis) fn is_usable(&self) -> bool {
        let good = |v: &[f64]| v.iter().all(|x| x.is_finite());
        let points = |v: &[f64; 3]| good(v) && v.iter().any(|x| *x != 0.0);
        match self {
            Load::Pressure(p) | Load::NormalForce(p) | Load::Temperature(p) => p.is_finite(),
            Load::DistributedForce(f) | Load::Bearing(f) | Load::Acceleration(f) => good(f),
            Load::Remote {
                force,
                moment,
                at,
                axes,
                ..
            } => {
                axes.is_usable()
                    && good(force)
                    && good(moment)
                    && at.as_ref().is_none_or(|p| good(p))
            }
            Load::Liquid { density, level, up } => {
                good(&[*density, *level]) && *density >= 0.0 && points(up)
            }
            Load::Rotation {
                speed,
                spin_up,
                point,
                direction,
            } => good(&[*speed, *spin_up]) && good(point) && points(direction),
            Load::FixedTemperature(t) => is_temperature(*t),
            Load::HeatFlow(q)
            | Load::HeatFlux(q)
            | Load::HeatSource(q)
            | Load::Voltage(q)
            | Load::Current { amps: q, .. } => q.is_finite(),
            Load::FrictionHeat(q) => q.is_finite() && *q >= 0.0,
            Load::HeatSymmetry => true,
            Load::MovingHeat(m) => m.is_usable(),
            Load::StillAir { around, up } => is_temperature(*around) && points(up),
            Load::Inlet {
                amount,
                temperature,
                share,
                stir,
                swirl,
            } => {
                amount.value().is_finite()
                    && is_temperature(*temperature)
                    && (0.0..=1.0).contains(share)
                    && stir.is_none_or(|s| s > 0.0 && s <= Load::MOST_STIR)
                    && swirl.abs() <= Load::MOST_SWIRL
            }
            Load::Zone(z) => z.is_usable(),
            Load::OpenEnd {
                pressure,
                temperature,
                share,
                loss,
                ..
            } => {
                pressure.is_finite()
                    && is_temperature(*temperature)
                    && (0.0..=1.0).contains(share)
                    && *loss >= 0.0
                    && loss.is_finite()
            }
            Load::MovingWall {
                slides,
                turns,
                roughness,
                ..
            } => good(slides) && good(&[*turns, *roughness]) && *roughness >= 0.0,
            Load::Form(f) => f.settings.is_usable(),
            Load::Convection { film, around, .. } => {
                film.is_finite() && *film >= 0.0 && is_temperature(*around)
            }
            Load::Radiation {
                emissivity, around, ..
            } => (0.0..=1.0).contains(emissivity) && is_temperature(*around),
        }
    }
}
