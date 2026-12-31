// SPDX-License-Identifier: AGPL-3.0-or-later
//! From what a wheel has to do to its dimensions: the sizing engine
//! ([`crate::sizing`]) in the units of a dialog, filling a [`WheelSpec`].
//!
//! The designer's own choices are read from the wheel as it stands: the
//! blade number and splitters, the lean of the blades at a rim, the
//! clearance. Thicknesses, fillet, disc, bore grow with the wheel.

use crate::sizing::{
    axial_turbine, compressor, fan, jet, pump, radial_turbine, Gas, SizingError, Total, Triangle,
    Warning,
};
use crate::spec::{WheelKind, WheelSpec};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// The work of a wheel in everyday units; 0 for a speed or a diameter that
/// is left to the sizing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Duty {
    /// kg/s; m³/h for a fan and a pump.
    pub flow: f64,
    /// Pressure ratio of a compressor, shaft power of a turbine in kW,
    /// total pressure of a fan in Pa, head of a pump in m.
    pub rise: f64,
    /// Revolutions per minute.
    pub speed: f64,
    /// Outer diameter, mm.
    pub diameter: f64,
    /// Total temperature and pressure at the inlet, K and bar.
    pub temperature: f64,
    pub pressure: f64,
    /// Density of the fluid of a fan or a pump, kg/m³.
    pub density: f64,
    /// Head above vapour pressure at the inlet of a pump, m; 0 when it is
    /// not known.
    pub suction: f64,
}

impl Duty {
    /// A duty the preset wheel of this kind suits.
    pub fn preset(kind: WheelKind) -> Duty {
        let air = Duty {
            flow: 0.23,
            rise: 2.2,
            speed: 0.0,
            diameter: 66.0,
            temperature: 288.15,
            pressure: 1.01325,
            density: 1.2,
            suction: 0.0,
        };
        match kind {
            WheelKind::RadialCompressor | WheelKind::Diffuser => air,
            WheelKind::RadialTurbine => Duty {
                flow: 0.12,
                rise: 12.5,
                temperature: 1000.0,
                pressure: 2.1,
                ..air
            },
            WheelKind::AxialTurbine | WheelKind::GuideVanes => Duty {
                rise: 24.0,
                speed: 105_000.0,
                temperature: 1000.0,
                pressure: 2.1,
                ..air
            },
            WheelKind::AxialFan => Duty {
                flow: 1200.0,
                rise: 140.0,
                speed: 3000.0,
                diameter: 200.0,
                ..air
            },
            WheelKind::Pump => Duty {
                flow: 100.0,
                rise: 50.0,
                speed: 2950.0,
                diameter: 0.0,
                density: 998.0,
                ..air
            },
        }
    }
}

/// A result shown beside the dimensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Figure {
    /// Estimated efficiency.
    Efficiency,
    /// kW.
    Power,
    /// Revolutions per minute.
    Speed,
    /// m/s.
    TipSpeed,
    /// K.
    OutletTemperature,
    SlipFactor,
    /// Work over the square of the blade speed.
    Loading,
    /// At the mean radius.
    Reaction,
    /// `n √Q / H^¾`.
    SpecificSpeed,
    /// Head above vapour pressure the pump needs, m.
    SuctionNeed,
    /// Diameters in mm, number and angle (radians, from the radial
    /// direction) of the vanes behind a compressor wheel.
    DiffuserInlet,
    DiffuserOutlet,
    DiffuserVanes,
    DiffuserAngle,
    /// Vanes that suit a turbine rotor, or blades that suit its vanes.
    Partners,
}

/// The outcome of the sizing.
#[derive(Clone, Debug, PartialEq)]
pub struct Sized {
    pub spec: WheelSpec,
    pub figures: Vec<(Figure, f64)>,
    pub warnings: Vec<Warning>,
}

const RPM: f64 = PI / 30.0;
const MM: f64 = 1000.0;
/// Efficiency of a turbine not sized yet; its work does not depend on it.
const TURBINE_GUESS: f64 = 0.8;

/// Sizes a wheel of the kind of `now` for `duty`.
pub fn size(duty: &Duty, now: &WheelSpec) -> Result<Sized, SizingError> {
    match now.kind {
        WheelKind::RadialCompressor => radial_compressor(duty, now),
        WheelKind::RadialTurbine => inflow_turbine(duty, now),
        WheelKind::AxialTurbine | WheelKind::GuideVanes => turbine_stage(duty, now),
        WheelKind::AxialFan => axial_fan(duty, now),
        WheelKind::Pump => pump_wheel(duty, now),
        WheelKind::Diffuser => behind(duty, &WheelSpec::preset(WheelKind::RadialCompressor), now),
    }
}

/// Sizes the diffuser vanes `now` for the flow that leaves the compressor
/// `wheel` at its `duty`.
pub fn behind(duty: &Duty, wheel: &WheelSpec, now: &WheelSpec) -> Result<Sized, SizingError> {
    let c = compressor_stage(duty, wheel)?;
    let d = &c.diffuser;
    let (rim, inlet) = (c.diameter * MM, d.inlet_diameter * MM);
    let grown = grown(now, d.outlet_diameter * MM);
    Ok(Sized {
        spec: WheelSpec {
            // Clear of the wheel, half of the way to the vanes at most.
            front_hub: (rim + 2.0 * wheel.clearance.max(0.005 * rim)).min(0.5 * (rim + inlet)),
            front_tip: inlet,
            width: d.width * MM,
            // The floor of the vanes goes on from that of the wheel.
            disc: wheel.disc * rim / wheel.back_tip,
            blades: d.vanes,
            front_angles: [d.vane_angle; 3],
            back_angles: [d.exit_angle; 3],
            clockwise: wheel.clockwise,
            ..grown
        },
        figures: vec![
            (Figure::Efficiency, c.efficiency),
            (Figure::Power, c.power / 1e3),
            (Figure::Speed, c.speed / RPM),
            (Figure::OutletTemperature, c.outlet_total.t),
        ],
        warnings: c.warnings,
    })
}

/// The angle of the flow that leaves a radial compressor or pump wheel at its
/// `duty`, from the radial direction, for what stands around it. `None` for
/// other kinds.
pub fn leaving(duty: &Duty, wheel: &WheelSpec) -> Option<f64> {
    let outlet = match wheel.kind {
        WheelKind::RadialCompressor => compressor_stage(duty, wheel).ok()?.outlet,
        WheelKind::Pump => pump_stage(duty, wheel).ok()?.outlet,
        _ => return None,
    };
    Some(outlet.flow_angle())
}

fn given(v: f64, scale: f64) -> Option<f64> {
    (v > 0.0).then_some(v * scale)
}

impl Duty {
    /// The duty of a turbine that drives the compressor `wheel` sized for
    /// `compressor` in a gas turbine: its speed and power, the gas behind the
    /// combustor at this duty's inlet temperature. The diameter stays.
    pub fn driving(&self, compressor: &Duty, wheel: &WheelSpec) -> Result<Duty, SizingError> {
        let sized = size(compressor, wheel)?;
        let read = |f: Figure| sized.figures.iter().find(|x| x.0 == f).map(|x| x.1);
        let (Some(efficiency), Some(speed)) = (read(Figure::Efficiency), read(Figure::Speed))
        else {
            return Err(SizingError::BadInput("compressor"));
        };
        let engine = jet::Duty {
            ambient: compressor.inlet(),
            mass_flow: compressor.flow,
            pressure_ratio: compressor.rise,
            turbine_inlet: self.temperature,
            diameter: compressor.diameter / MM,
            turbine_diameter: self.diameter / MM,
        };
        let c = jet::cycle(&engine, &jet::Parts::default(), efficiency, TURBINE_GUESS)?;
        let flow = compressor.flow * (1.0 + c.fuel_ratio);
        Ok(Duty {
            flow,
            rise: flow * c.turbine_work / 1e3,
            speed,
            pressure: c.turbine_inlet.p / 1e5,
            ..*self
        })
    }

    fn inlet(&self) -> Total {
        Total {
            t: self.temperature,
            p: self.pressure * 1e5,
        }
    }
}

/// The wheel with everything the sizing does not set grown to `tip` (mm).
pub(crate) fn grown(now: &WheelSpec, tip: f64) -> WheelSpec {
    let k = tip / now.back_tip;
    WheelSpec {
        front_hub: now.front_hub * k,
        front_tip: now.front_tip * k,
        back_hub: now.back_hub * k,
        back_tip: tip,
        width: now.width * k,
        length: now.length * k,
        chords: now.chords.map(|c| c * k),
        thickness: now.thickness.map(|t| t * k),
        fillet: now.fillet * k,
        ring: now.ring * k,
        bore: now.bore * k,
        disc: now.disc * k,
        boss: now.boss * k,
        ..now.clone()
    }
}

fn relative(t: [Triangle; 3]) -> [f64; 3] {
    t.map(|t| t.relative_angle())
}

pub(crate) fn compressor_stage(
    duty: &Duty,
    now: &WheelSpec,
) -> Result<compressor::Compressor, SizingError> {
    compressor::design(
        &compressor::Duty {
            gas: Gas::AIR,
            inlet: duty.inlet(),
            mass_flow: duty.flow,
            pressure_ratio: duty.rise,
            speed: given(duty.speed, RPM),
            diameter: given(duty.diameter, 1.0 / MM),
        },
        &compressor::Choice {
            blades: now.blades,
            splitters: (now.splitters > 0.0).then_some(now.splitters),
            backsweep: now.back_angles[1],
            clearance: now.clearance / MM,
            front_thickness: 0.5 * (now.thickness[0] + now.thickness[1]) * now.edges[0]
                / now.back_tip,
            ..Default::default()
        },
    )
}

fn radial_compressor(duty: &Duty, now: &WheelSpec) -> Result<Sized, SizingError> {
    let c = compressor_stage(duty, now)?;
    let spec = WheelSpec {
        front_hub: c.hub_diameter * MM,
        front_tip: c.eye_diameter * MM,
        width: c.width * MM,
        length: c.length * MM,
        front_angles: relative(c.inlet),
        ..grown(now, c.diameter * MM)
    };
    Ok(Sized {
        spec,
        figures: vec![
            (Figure::Efficiency, c.efficiency),
            (Figure::Power, c.power / 1e3),
            (Figure::Speed, c.speed / RPM),
            (Figure::TipSpeed, c.tip_speed),
            (Figure::OutletTemperature, c.outlet_total.t),
            (Figure::SlipFactor, c.slip),
            (Figure::DiffuserInlet, c.diffuser.inlet_diameter * MM),
            (Figure::DiffuserOutlet, c.diffuser.outlet_diameter * MM),
            (Figure::DiffuserVanes, f64::from(c.diffuser.vanes)),
            (Figure::DiffuserAngle, c.diffuser.vane_angle),
        ],
        warnings: c.warnings,
    })
}

fn inflow_turbine(duty: &Duty, now: &WheelSpec) -> Result<Sized, SizingError> {
    let t = radial_turbine::design(
        &radial_turbine::Duty {
            gas: Gas::COMBUSTION,
            inlet: duty.inlet(),
            mass_flow: duty.flow,
            work: duty.rise * 1e3 / duty.flow,
            speed: given(duty.speed, RPM),
            diameter: given(duty.diameter, 1.0 / MM),
        },
        &radial_turbine::Choice {
            blades: now.blades,
            ..Default::default()
        },
    )?;
    let tip = t.diameter * MM;
    let spec = WheelSpec {
        front_hub: t.hub_diameter * MM,
        front_tip: t.outlet_diameter * MM,
        width: t.width * MM,
        length: (0.36 * tip).max(1.3 * t.width * MM),
        front_angles: relative(t.outlet),
        back_angles: [0.0; 3],
        ..grown(now, tip)
    };
    Ok(Sized {
        spec,
        figures: vec![
            (Figure::Efficiency, t.efficiency),
            (Figure::Power, t.power / 1e3),
            (Figure::Speed, t.speed / RPM),
            (Figure::TipSpeed, t.inlet.blade_speed),
            (Figure::OutletTemperature, t.outlet_total.t),
        ],
        warnings: t.warnings,
    })
}

fn turbine_stage(duty: &Duty, now: &WheelSpec) -> Result<Sized, SizingError> {
    // Vanes and rotor are one stage: the vanes, without a gap of their own,
    // are sized for a rotor with the usual one.
    let gap = match now.kind {
        WheelKind::GuideVanes => WheelSpec::preset(WheelKind::AxialTurbine).clearance,
        _ => now.clearance,
    };
    let choice = axial_turbine::Choice {
        clearance: gap / MM,
        ..Default::default()
    };
    let t = axial_turbine::design(
        &axial_turbine::Duty {
            gas: Gas::COMBUSTION,
            inlet: duty.inlet(),
            mass_flow: duty.flow,
            work: duty.rise * 1e3 / duty.flow,
            speed: duty.speed * RPM,
            tip_diameter: given(duty.diameter, 1.0 / MM),
        },
        &choice,
    )?;
    let rotor = now.kind == WheelKind::AxialTurbine;
    let (row, other) = if rotor {
        (t.rotor, t.vanes)
    } else {
        (t.vanes, t.rotor)
    };
    let (front_angles, back_angles) = if rotor {
        (
            t.sections.map(|s| -s.inlet.relative_angle()),
            t.sections.map(|s| s.outlet.relative_angle()),
        )
    } else {
        ([0.0; 3], t.sections.map(|s| s.inlet.flow_angle()))
    };
    let (hub, tip, chord) = (row.hub_diameter * MM, row.tip_diameter * MM, row.chord * MM);
    let grown = grown(now, tip);
    let spec = WheelSpec {
        front_hub: hub,
        back_hub: hub,
        front_tip: tip,
        blades: row.blades,
        front_angles,
        back_angles,
        // Thick at the root for the pull of the blade, which the check takes
        // with this taper; nothing pulls on the vanes.
        thickness: [
            0.2 * chord,
            0.2 * chord * if rotor { choice.taper } else { 0.65 },
        ],
        length: hub_length(chord, 0.2 * chord, grown.fillet),
        chords: [chord; 2],
        bore: grown.bore.min(0.9 * hub),
        ..grown
    };
    let [_, mean, top] = t.sections;
    Ok(Sized {
        spec,
        figures: vec![
            (Figure::Efficiency, t.efficiency),
            (Figure::Power, t.power / 1e3),
            (Figure::Speed, duty.speed),
            (Figure::TipSpeed, top.inlet.blade_speed),
            (Figure::OutletTemperature, t.outlet_total.t),
            (Figure::Loading, t.loading),
            (Figure::Reaction, mean.reaction),
            (Figure::Partners, f64::from(other.blades)),
        ],
        warnings: t.warnings,
    })
}

/// A hub long enough for the blades and the fillets around their edges.
pub(crate) fn hub_length(chord: f64, thickness: f64, fillet: f64) -> f64 {
    chord + 0.5 * thickness + 3.0 * fillet
}

pub(crate) fn fan_stage(duty: &Duty, now: &WheelSpec) -> Result<fan::Fan, SizingError> {
    fan::design(
        &fan::Duty {
            density: duty.density,
            volume_flow: duty.flow / 3600.0,
            pressure: duty.rise,
            speed: given(duty.speed, RPM),
            diameter: given(duty.diameter, 1.0 / MM),
        },
        &fan::Choice {
            blades: now.blades,
            hub_ratio: now.back_hub / now.back_tip,
            clearance: now.clearance / MM,
            ..Default::default()
        },
    )
}

fn axial_fan(duty: &Duty, now: &WheelSpec) -> Result<Sized, SizingError> {
    let f = fan_stage(duty, now)?;
    let grown = grown(now, f.diameter * MM);
    let [hub, _, tip] = f.sections;
    let drawn = [hub, f.half_way, tip];
    let chords = [hub.axial_chord * MM, tip.axial_chord * MM];
    let thickness = [0.10 * hub.chord * MM, 0.07 * tip.chord * MM];
    let spec = WheelSpec {
        chords,
        thickness,
        length: hub_length(chords[0], thickness[0], grown.fillet).max(chords[1] + thickness[1]),
        front_angles: drawn.map(|s| s.blade_inlet),
        back_angles: drawn.map(|s| s.blade_outlet),
        ..grown
    };
    Ok(Sized {
        spec,
        figures: vec![
            (Figure::Efficiency, f.efficiency),
            (Figure::Power, f.power / 1e3),
            (Figure::Speed, f.speed / RPM),
            (Figure::TipSpeed, tip.inlet.blade_speed),
        ],
        warnings: f.warnings,
    })
}

pub(crate) fn pump_stage(duty: &Duty, now: &WheelSpec) -> Result<pump::Pump, SizingError> {
    pump::design(
        &pump::Duty {
            density: duty.density,
            volume_flow: duty.flow / 3600.0,
            head: duty.rise,
            speed: duty.speed * RPM,
            suction_head: given(duty.suction, 1.0),
        },
        &pump::Choice {
            blades: now.blades,
            backsweep: now.back_angles[1],
            ..Default::default()
        },
    )
}

fn pump_wheel(duty: &Duty, now: &WheelSpec) -> Result<Sized, SizingError> {
    let p = pump_stage(duty, now)?;
    let spec = WheelSpec {
        front_hub: p.hub_diameter * MM,
        front_tip: p.eye_diameter * MM,
        width: p.width * MM,
        length: p.length * MM,
        front_angles: p.blade_inlet,
        ..grown(now, p.diameter * MM)
    };
    Ok(Sized {
        spec: WheelSpec {
            bore: spec.bore.min(0.8 * spec.front_hub),
            ..spec
        },
        figures: vec![
            (Figure::Efficiency, p.efficiency),
            (Figure::Power, p.power / 1e3),
            (Figure::Speed, duty.speed),
            (Figure::TipSpeed, p.outlet.blade_speed),
            (Figure::SlipFactor, p.slip),
            (Figure::SpecificSpeed, p.specific_speed),
            (Figure::SuctionNeed, p.suction_need),
        ],
        warnings: p.warnings,
    })
}
