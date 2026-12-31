// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several wheels on one shaft, sized for each other in one step
//! (docs/design/bladed-wheel.md, "Stages on one shaft"): the stages of a
//! pump, a fan with its vanes, a turbocharger, a small gas turbine. The flow
//! runs towards smaller places on the axis; the back of the first wheel
//! stands at 0.

use crate::duty::{size, Duty, Figure, Sized};
use crate::engine::{self, read, EngineDuty};
use crate::sizing::{Gas, SizingError};
use crate::spec::{WheelKind, WheelSpec};
use crate::straighten::straighten;
use crate::wheel::Outer;

/// A wheel with what it was sized for and its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    pub duty: Duty,
    pub sized: Sized,
    /// Where its back stands on the axis, mm.
    pub at: f64,
}

/// What a wheel of the row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// A wheel of a pump, by its number from 0.
    PumpWheel(u32),
    Fan,
    OutletVanes,
    Compressor,
    Diffuser,
    GuideVanes,
    Turbine,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub part: Part,
    pub stage: Stage,
    /// Its front looks the other way.
    pub reversed: bool,
}

/// A figure of the whole row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Whole {
    /// N, at rest.
    Thrust,
    /// Revolutions per minute.
    Speed,
    /// g/s.
    Fuel,
    /// Total temperature behind the turbine, K.
    Exhaust,
    CompressorEfficiency,
    TurbineEfficiency,
    /// m/s.
    JetSpeed,
    /// Diameter of the nozzle without a cone in it, mm.
    Nozzle,
    /// Of the shaft, kW.
    Power,
    /// Of a wheel, m.
    StageHead,
    Efficiency,
    SpecificSpeed,
    /// Total temperature behind the compressor, K.
    Delivery,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Train {
    pub wheels: Vec<Placed>,
    pub figures: Vec<(Whole, f64)>,
}

/// A pump with equal wheels one behind the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PumpDuty {
    /// m³/h, m of all wheels together, rpm.
    pub flow: f64,
    pub head: f64,
    pub speed: f64,
    pub stages: u32,
    /// Between a wheel's back and the next one's front, mm: the way of the
    /// flow back to the axis.
    pub room: f64,
    pub density: f64,
    /// Head above vapour pressure before the first wheel, m; 0: not known.
    pub suction: f64,
}

/// A fan with standing vanes behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanDuty {
    /// m³/h and Pa.
    pub flow: f64,
    pub pressure: f64,
    /// rpm and mm; 0: left to the sizing.
    pub speed: f64,
    pub diameter: f64,
    pub density: f64,
}

/// A radial compressor and the radial turbine that drives it, back to back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChargerDuty {
    /// Air, kg/s.
    pub flow: f64,
    pub pressure_ratio: f64,
    /// Of the compressor wheel, mm; the turbine's follows from the speed.
    pub compressor: f64,
    /// Gas before the turbine: K, bar, and its flow over that of the air.
    pub hot: f64,
    pub gas_pressure: f64,
    pub gas: f64,
    /// Part of the turbine's power the bearings leave.
    pub mechanical: f64,
    /// The air around, K and bar.
    pub temperature: f64,
    pub pressure: f64,
    /// Between the backs of the wheels, mm.
    pub room: f64,
}

/// What the row has to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Plan {
    Pump(PumpDuty),
    Fan(FanDuty),
    Charger(ChargerDuty),
    Engine(EngineDuty),
}

impl Default for PumpDuty {
    fn default() -> Self {
        PumpDuty {
            flow: 60.0,
            head: 120.0,
            speed: 2950.0,
            stages: 3,
            room: 45.0,
            density: 998.0,
            suction: 0.0,
        }
    }
}

impl Default for FanDuty {
    fn default() -> Self {
        let d = Duty::preset(WheelKind::AxialFan);
        FanDuty {
            flow: d.flow,
            pressure: d.rise,
            speed: d.speed,
            diameter: d.diameter,
            density: d.density,
        }
    }
}

impl Default for ChargerDuty {
    fn default() -> Self {
        ChargerDuty {
            flow: 0.15,
            pressure_ratio: 2.0,
            compressor: 60.0,
            hot: 900.0,
            gas_pressure: 2.0,
            gas: 1.04,
            mechanical: 0.95,
            temperature: 298.15,
            pressure: 1.0,
            room: 45.0,
        }
    }
}

/// The room a wheel takes along the axis from its back on, mm.
///
/// The cover of a closed radial wheel ends higher than its boss: its lip leans
/// outwards.
fn depth(spec: &WheelSpec) -> Result<f64, SizingError> {
    if !spec.kind.radial() {
        return Ok(spec.length);
    }
    let bad = |_| SizingError::BadInput("wheel");
    let wheel = spec.wheel().map_err(bad)?;
    let boss = wheel.hub.outline.iter().map(|p| p.y);
    let cover = match &wheel.outer {
        Outer::Ring(ring) => ring.cover.as_ref().map(|c| c.0.point(0.0).y),
        Outer::Tip(_) => None,
    };
    let ends = boss.chain(cover).chain([wheel.casing.point(0.0).y]);
    Ok(ends.fold(0.0, f64::max))
}

/// The gap behind a fan over the length of its blades: enough for their
/// wakes to calm down.
const BEHIND_FAN: f64 = 0.6;
/// The most wheels of a pump.
pub const MOST: u32 = 12;

impl Plan {
    pub fn design(&self) -> Result<Train, SizingError> {
        match self {
            Plan::Pump(d) => pump(d),
            Plan::Fan(d) => fan(d),
            Plan::Charger(d) => charger(d),
            Plan::Engine(d) => gas_turbine(d),
        }
    }
}

fn room(v: f64) -> Result<f64, SizingError> {
    match v.is_finite() && v > 0.0 {
        true => Ok(v),
        false => Err(SizingError::BadInput("room")),
    }
}

/// Equal wheels that share the head. The first one has to take the suction,
/// so all are sized for it.
fn pump(d: &PumpDuty) -> Result<Train, SizingError> {
    if !(1..=MOST).contains(&d.stages) {
        return Err(SizingError::BadInput("stages"));
    }
    let count = f64::from(d.stages);
    let duty = Duty {
        flow: d.flow,
        rise: d.head / count,
        speed: d.speed,
        density: d.density,
        suction: d.suction,
        ..Duty::preset(WheelKind::Pump)
    };
    let sized = size(&duty, &WheelSpec::preset(WheelKind::Pump))?;
    let pitch = depth(&sized.spec)? + room(d.room)?;
    let wheel = |k: u32| Placed {
        part: Part::PumpWheel(k),
        stage: Stage {
            duty,
            sized: sized.clone(),
            at: -pitch * f64::from(k),
        },
        reversed: false,
    };
    Ok(Train {
        figures: vec![
            (Whole::Efficiency, read(&sized, Figure::Efficiency)?),
            (Whole::Power, count * read(&sized, Figure::Power)?),
            (Whole::StageHead, duty.rise),
            (Whole::SpecificSpeed, read(&sized, Figure::SpecificSpeed)?),
        ],
        wheels: (0..d.stages).map(wheel).collect(),
    })
}

fn fan(d: &FanDuty) -> Result<Train, SizingError> {
    let duty = Duty {
        flow: d.flow,
        rise: d.pressure,
        speed: d.speed,
        diameter: d.diameter,
        density: d.density,
        ..Duty::preset(WheelKind::AxialFan)
    };
    let rotor = size(&duty, &WheelSpec::preset(WheelKind::AxialFan))?;
    let preset = WheelSpec::preset(WheelKind::GuideVanes);
    let vanes = straighten(&duty, &rotor.spec, &preset)?;
    let gap = BEHIND_FAN * rotor.spec.chords[0];
    let at = -gap - vanes.spec.length;
    let placed = |part, sized, at| Placed {
        part,
        stage: Stage { duty, sized, at },
        reversed: false,
    };
    Ok(Train {
        figures: vec![
            (Whole::Efficiency, read(&rotor, Figure::Efficiency)?),
            (Whole::Power, read(&rotor, Figure::Power)?),
            (Whole::Speed, read(&rotor, Figure::Speed)?),
        ],
        wheels: vec![
            placed(Part::Fan, rotor, 0.0),
            placed(Part::OutletVanes, vanes, at),
        ],
    })
}

/// The turbine has the speed of the compressor and gives its power and what
/// the bearings take.
fn charger(d: &ChargerDuty) -> Result<Train, SizingError> {
    if !(0.5..=1.0).contains(&d.mechanical) {
        return Err(SizingError::BadInput("bearings"));
    }
    let air = Duty {
        flow: d.flow,
        rise: d.pressure_ratio,
        speed: 0.0,
        diameter: d.compressor,
        temperature: d.temperature,
        pressure: d.pressure,
        ..Duty::preset(WheelKind::RadialCompressor)
    };
    let compressor = size(&air, &WheelSpec::preset(WheelKind::RadialCompressor))?;
    let gas = Duty {
        flow: d.flow * d.gas,
        rise: read(&compressor, Figure::Power)? / d.mechanical,
        speed: read(&compressor, Figure::Speed)?,
        diameter: 0.0,
        temperature: d.hot,
        pressure: d.gas_pressure,
        ..Duty::preset(WheelKind::RadialTurbine)
    };
    let mut turbine = size(&gas, &WheelSpec::preset(WheelKind::RadialTurbine))?;
    let behind = left_behind(&gas, &turbine)?;
    if behind < d.pressure {
        return Err(SizingError::NoWork);
    }
    // Seen from its own front the shaft turns the other way.
    turbine.spec.clockwise = !compressor.spec.clockwise;
    let at = -room(d.room)?;
    Ok(Train {
        figures: vec![
            (Whole::Speed, gas.speed),
            (Whole::Power, read(&turbine, Figure::Power)?),
            (
                Whole::CompressorEfficiency,
                read(&compressor, Figure::Efficiency)?,
            ),
            (
                Whole::TurbineEfficiency,
                read(&turbine, Figure::Efficiency)?,
            ),
            (
                Whole::Delivery,
                read(&compressor, Figure::OutletTemperature)?,
            ),
            (Whole::Exhaust, read(&turbine, Figure::OutletTemperature)?),
        ],
        wheels: vec![
            Placed {
                part: Part::Compressor,
                stage: Stage {
                    duty: air,
                    sized: compressor,
                    at: 0.0,
                },
                reversed: false,
            },
            Placed {
                part: Part::Turbine,
                stage: Stage {
                    duty: gas,
                    sized: turbine,
                    at,
                },
                reversed: true,
            },
        ],
    })
}

/// Total pressure behind a turbine, bar.
fn left_behind(duty: &Duty, turbine: &Sized) -> Result<f64, SizingError> {
    let gas = Gas::COMBUSTION;
    let cooled = 1.0 - read(turbine, Figure::OutletTemperature)? / duty.temperature;
    let left = 1.0 - cooled / read(turbine, Figure::Efficiency)?;
    Ok(duty.pressure * left.max(0.0).powf(1.0 / gas.exponent()))
}

fn gas_turbine(d: &EngineDuty) -> Result<Train, SizingError> {
    let e = engine::design(d)?;
    let parts = [
        Part::Compressor,
        Part::Diffuser,
        Part::GuideVanes,
        Part::Turbine,
    ];
    let placed = |(part, stage)| Placed {
        part,
        stage,
        reversed: false,
    };
    Ok(Train {
        wheels: parts.into_iter().zip(e.stages).map(placed).collect(),
        figures: e.figures,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(t: &Train, figure: Whole) -> f64 {
        t.figures.iter().find(|f| f.0 == figure).unwrap().1
    }

    /// `ρ g Q H / η` whatever the number of wheels, and none in another.
    #[test]
    fn the_wheels_of_a_pump_share_the_head() {
        let mut last = f64::MAX;
        for stages in [2, 3, 5] {
            let duty = PumpDuty {
                stages,
                ..Default::default()
            };
            let t = Plan::Pump(duty).design().unwrap();
            assert_eq!(t.wheels.len(), stages as usize);
            let useful = duty.density * 9.80665 * duty.flow / 3600.0 * duty.head / 1e3;
            let (power, efficiency) = (of(&t, Whole::Power), of(&t, Whole::Efficiency));
            println!("{stages}: {power:.2} kW, {efficiency:.3}");
            assert!((power * efficiency / useful - 1.0).abs() < 1e-6);
            let first = &t.wheels[0].stage.sized.spec;
            // Less head a wheel: a smaller wheel.
            assert!(first.back_tip < last);
            last = first.back_tip;
            let pitch = t.wheels[0].stage.at - t.wheels[1].stage.at;
            let deep = depth(first).unwrap();
            assert!((pitch - deep - duty.room).abs() < 1e-9);
            // The lip of the cover stands above the boss.
            assert!(deep > first.disc + first.length + first.boss + 0.1);
        }
    }

    #[test]
    fn a_fan_and_its_vanes_have_one_ring() {
        let t = Plan::Fan(FanDuty::default()).design().unwrap();
        let [fan, vanes] = &t.wheels[..] else {
            panic!("two rows")
        };
        let (a, b) = (&fan.stage.sized.spec, &vanes.stage.sized.spec);
        assert!((a.back_tip - b.front_tip).abs() < 1e-9 * a.back_tip);
        assert!((a.back_hub - b.front_hub).abs() < 1e-9 * a.back_hub);
        assert!(vanes.stage.at + b.length < 0.0);
    }

    /// The balance of the shaft of a turbocharger.
    #[test]
    fn the_turbine_drives_the_compressor() {
        let duty = ChargerDuty::default();
        let t = Plan::Charger(duty).design().unwrap();
        let [c, g] = &t.wheels[..] else {
            panic!("two wheels")
        };
        let power = |p: &Placed| read(&p.stage.sized, Figure::Power).unwrap();
        let speed = |p: &Placed| read(&p.stage.sized, Figure::Speed).unwrap();
        println!("{:?}", t.figures);
        assert!((power(g) * 0.95 / power(c) - 1.0).abs() < 1e-6);
        assert!((speed(g) / speed(c) - 1.0).abs() < 1e-9);
        // Air heated by its work.
        let heated = duty.temperature + power(c) * 1e3 / (duty.flow * 1005.0);
        assert!((of(&t, Whole::Delivery) - heated).abs() < 0.01);
        assert!(g.reversed && g.stage.sized.spec.clockwise != c.stage.sized.spec.clockwise);
    }

    #[test]
    fn the_first_rows_keep_every_limit() {
        for plan in [
            Plan::Pump(PumpDuty::default()),
            Plan::Fan(FanDuty::default()),
            Plan::Charger(ChargerDuty::default()),
            Plan::Engine(EngineDuty::default()),
        ] {
            for w in plan.design().unwrap().wheels {
                assert_eq!(w.stage.sized.warnings, [], "{:?}", w.part);
            }
        }
    }

    #[test]
    fn what_makes_no_row_is_refused() {
        let none = PumpDuty {
            stages: 0,
            ..Default::default()
        };
        assert!(Plan::Pump(none).design().is_err());
        let cold = ChargerDuty {
            hot: 250.0,
            ..Default::default()
        };
        assert!(Plan::Charger(cold).design().is_err());
        // Gas that leaves the turbine below the air around drives nothing.
        let thin = ChargerDuty {
            gas_pressure: 1.2,
            ..Default::default()
        };
        assert!(Plan::Charger(thin).design().is_err());
    }
}
