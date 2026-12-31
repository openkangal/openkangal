// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wheels of a small turbojet sized for each other in one step
//! (docs/design/bladed-wheel.md, "Stages on one shaft"): a radial
//! compressor with its diffuser, guide vanes and an axial turbine on one
//! shaft. Every wheel is that of [`crate::duty`] for the duty the others
//! give it, so each can be changed by itself later. One of the rows of
//! [`crate::stages`].

use crate::duty::{behind, size, Duty, Figure, Sized};
use crate::sizing::{jet, SizingError, Total};
use crate::spec::{WheelKind, WheelSpec};
use crate::stages::{Stage, Whole};
use std::f64::consts::PI;

/// What the engine has to do, in the units of a dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineDuty {
    /// Air, kg/s.
    pub flow: f64,
    pub pressure_ratio: f64,
    /// Outer diameters of the compressor and of the turbine wheel, mm.
    pub compressor: f64,
    pub turbine: f64,
    /// Total temperature before the turbine, K.
    pub hot: f64,
    /// The air around, K and bar.
    pub temperature: f64,
    pub pressure: f64,
    /// From the back of the compressor wheel to the guide vanes, mm: the
    /// room of the combustor.
    pub room: f64,
}

impl Default for EngineDuty {
    fn default() -> EngineDuty {
        EngineDuty {
            flow: 0.23,
            pressure_ratio: 2.2,
            compressor: 66.0,
            turbine: 66.0,
            hot: 1000.0,
            temperature: 288.15,
            pressure: 1.01325,
            room: 70.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Engine {
    pub figures: Vec<(Whole, f64)>,
    /// Compressor, diffuser, guide vanes, turbine.
    pub stages: [Stage; 4],
}

/// The gap between the guide vanes and the turbine over the length of its
/// blades: enough for their wakes to calm down a little.
const BETWEEN: f64 = 0.35;

pub fn design(duty: &EngineDuty) -> Result<Engine, SizingError> {
    if !(duty.room.is_finite() && duty.room > 0.0) {
        return Err(SizingError::BadInput("room"));
    }
    let air = Duty {
        flow: duty.flow,
        rise: duty.pressure_ratio,
        speed: 0.0,
        diameter: duty.compressor,
        temperature: duty.temperature,
        pressure: duty.pressure,
        ..Duty::preset(WheelKind::RadialCompressor)
    };
    let compressor = size(&air, &WheelSpec::preset(WheelKind::RadialCompressor))?;
    let vanes = WheelSpec::preset(WheelKind::Diffuser);
    let diffuser = behind(&air, &compressor.spec, &vanes)?;
    let gas = Duty {
        temperature: duty.hot,
        diameter: duty.turbine,
        ..Duty::preset(WheelKind::AxialTurbine)
    };
    let gas = gas.driving(&air, &compressor.spec)?;
    let guide = size(&gas, &WheelSpec::preset(WheelKind::GuideVanes))?;
    let turbine = size(&gas, &WheelSpec::preset(WheelKind::AxialTurbine))?;
    let figures = figures(duty, &compressor, &turbine)?;
    let before = -duty.room - guide.spec.length;
    let after = before - BETWEEN * turbine.spec.chords[0] - turbine.spec.length;
    let stage = |duty, sized, at| Stage { duty, sized, at };
    Ok(Engine {
        figures,
        stages: [
            stage(air, compressor, 0.0),
            stage(air, diffuser, 0.0),
            stage(gas, guide, before),
            stage(gas, turbine, after),
        ],
    })
}

pub(crate) fn read(sized: &Sized, figure: Figure) -> Result<f64, SizingError> {
    let found = sized.figures.iter().find(|f| f.0 == figure);
    found.map(|f| f.1).ok_or(SizingError::NoWork)
}

/// The cycle with the efficiencies the two stages have.
fn figures(
    duty: &EngineDuty,
    compressor: &Sized,
    turbine: &Sized,
) -> Result<Vec<(Whole, f64)>, SizingError> {
    let first = read(compressor, Figure::Efficiency)?;
    let second = read(turbine, Figure::Efficiency)?;
    let whole = jet::Duty {
        ambient: Total {
            t: duty.temperature,
            p: duty.pressure * 1e5,
        },
        mass_flow: duty.flow,
        pressure_ratio: duty.pressure_ratio,
        turbine_inlet: duty.hot,
        diameter: duty.compressor / 1000.0,
        turbine_diameter: duty.turbine / 1000.0,
    };
    let c = jet::cycle(&whole, &jet::Parts::default(), first, second)?;
    Ok(vec![
        (Whole::Thrust, c.thrust),
        (Whole::Speed, read(compressor, Figure::Speed)?),
        (Whole::Fuel, 1000.0 * c.fuel_ratio * duty.flow),
        (Whole::Exhaust, c.turbine_outlet.t),
        (Whole::CompressorEfficiency, first),
        (Whole::TurbineEfficiency, second),
        (Whole::JetSpeed, c.jet_speed),
        (Whole::Nozzle, 1000.0 * (4.0 * c.nozzle_area / PI).sqrt()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sizing::{axial_turbine, compressor};

    fn of(e: &Engine, figure: Whole) -> f64 {
        e.figures.iter().find(|f| f.0 == figure).unwrap().1
    }

    /// The stages together are the engine designed as a whole.
    #[test]
    fn the_stages_fit_each_other() {
        let duty = EngineDuty::default();
        let e = design(&duty).unwrap();
        println!("{:#?}", e.figures);
        let [compressor, diffuser, guide, turbine] = &e.stages;
        let rpm = |s: &Stage| read(&s.sized, Figure::Speed).unwrap();
        assert!((rpm(compressor) - rpm(turbine)).abs() < 1e-6 * rpm(compressor));
        assert!((rpm(guide) - rpm(turbine)).abs() < 1e-9);
        // The turbine gives what the compressor takes and the bearings lose.
        let power = |s: &Stage| read(&s.sized, Figure::Power).unwrap();
        println!("{} kW of {} kW", power(compressor), power(turbine));
        assert!((power(turbine) * 0.97 - power(compressor)).abs() < 1e-6 * power(turbine));
        // One flow path between vanes and rotor
        // (metres to millimetres leaves the last digit open).
        let same = |a: f64, b: f64| assert!((a - b).abs() < 1e-12 * a, "{a} {b}");
        same(guide.sized.spec.back_tip, turbine.sized.spec.front_tip);
        same(guide.sized.spec.back_hub, turbine.sized.spec.front_hub);
        // None stands in another.
        assert!(diffuser.sized.spec.front_hub > compressor.sized.spec.back_tip);
        assert!(guide.at + guide.sized.spec.length < 0.0);
        assert!(turbine.at + turbine.sized.spec.length < guide.at);
        // Without its own duty the whole design gives the same thrust.
        let choice = compressor::Choice {
            splitters: Some(0.38),
            ..Default::default()
        };
        let whole = jet::design(
            &jet::Duty {
                ambient: Total {
                    t: 288.15,
                    p: 101_325.0,
                },
                mass_flow: 0.23,
                pressure_ratio: 2.2,
                turbine_inlet: 1000.0,
                diameter: 0.066,
                turbine_diameter: 0.066,
            },
            &jet::Parts::default(),
            &choice,
            &axial_turbine::Choice::default(),
        )
        .unwrap();
        let thrust = of(&e, Whole::Thrust);
        println!("thrust {thrust:.1} N, whole {:.1} N", whole.cycle.thrust);
        assert!((thrust - whole.cycle.thrust).abs() < 0.02 * thrust);
        assert!((50.0..140.0).contains(&thrust));
    }

    /// The work is the one the efficiency found asks for: the search for it
    /// settles, whatever the size of the wheel.
    #[test]
    fn the_compressor_settles_on_one_efficiency() {
        for diameter in [0.0, 60.0, 66.0, 75.0, 90.0] {
            for rise in [1.6, 2.2, 3.0] {
                let duty = Duty {
                    diameter,
                    rise,
                    ..Duty::preset(WheelKind::RadialCompressor)
                };
                let preset = WheelSpec::preset(WheelKind::RadialCompressor);
                let Ok(sized) = size(&duty, &preset) else {
                    continue;
                };
                let air = crate::sizing::Gas::AIR;
                let ideal = air.cp * duty.temperature * (rise.powf(air.exponent()) - 1.0);
                let power = read(&sized, Figure::Power).unwrap() * 1e3;
                let efficiency = read(&sized, Figure::Efficiency).unwrap();
                let found = ideal * duty.flow / power;
                println!("{diameter} mm, {rise}: {efficiency:.6}, from the work {found:.6}");
                assert!((found - efficiency).abs() < 1e-8, "{found} {efficiency}");
            }
        }
    }

    #[test]
    fn what_cannot_run_is_refused() {
        let cold = EngineDuty {
            hot: 400.0,
            ..Default::default()
        };
        assert!(design(&cold).is_err());
        let none = EngineDuty {
            flow: 0.0,
            ..Default::default()
        };
        assert!(design(&none).is_err());
    }
}
