// SPDX-License-Identifier: AGPL-3.0-or-later
//! Axial vanes that take the swirl out of the flow behind another wheel
//! (docs/design/bladed-wheel.md, "Vanes behind a wheel"): behind a fan in the
//! same ring, or behind a pump, a compressor or its diffuser in the ring the
//! flow is bent into. On the way there it keeps its angular momentum.

use crate::duty::{compressor_stage, fan_stage, grown, hub_length, pump_stage, Duty, Sized};
use crate::sizing::{vanes, Gas, SizingError, Total, Triangle};
use crate::spec::{WheelKind, WheelSpec};
use std::f64::consts::PI;

const MM: f64 = 1000.0;
const ROUNDS: usize = 60;

/// Sizes the vanes `now` (of kind [`WheelKind::GuideVanes`]) for what leaves
/// `before` at its `duty`. Behind a radial wheel or diffuser the diameters of
/// `now` are the designer's.
pub fn straighten(duty: &Duty, before: &WheelSpec, now: &WheelSpec) -> Result<Sized, SizingError> {
    match before.kind {
        WheelKind::AxialFan => behind_fan(duty, before, now),
        WheelKind::Pump => {
            let p = pump_stage(duty, before)?;
            let moment = p.outlet.swirl * p.diameter / 2.0;
            let flow = duty.flow / 3600.0;
            in_ring(moment, before, now, |area, _| Ok(flow / area))
        }
        WheelKind::RadialCompressor | WheelKind::Diffuser => {
            let of = match before.kind {
                WheelKind::Diffuser => &WheelSpec::preset(WheelKind::RadialCompressor),
                _ => before,
            };
            let c = compressor_stage(duty, of)?;
            let through =
                |area: f64, swirl: f64| Gas::AIR.velocity(c.outlet_total, duty.flow, area, swirl);
            let moment = match before.kind {
                WheelKind::Diffuser => leaving_vanes(c.outlet_total, duty.flow, before)?,
                _ => c.outlet.swirl * c.diameter / 2.0,
            };
            in_ring(moment, before, now, through)
        }
        _ => Err(SizingError::BadInput("wheel before")),
    }
}

/// `r c_u` behind the vanes of a radial diffuser, which leave the flow at
/// their own angle, m²/s.
fn leaving_vanes(total: Total, flow: f64, vanes: &WheelSpec) -> Result<f64, SizingError> {
    let r = vanes.back_tip / 2.0 / MM;
    let area = 2.0 * PI * r * vanes.width / MM;
    let slope = vanes.back_angles[1].tan();
    let mut through = 0.0;
    for _ in 0..ROUNDS {
        let now = Gas::AIR.velocity(total, flow, area, through * slope)?;
        through += 0.5 * (now - through);
    }
    Ok(r * through * slope)
}

/// Vanes in the ring of a fan, a little longer than its blades.
fn behind_fan(duty: &Duty, fan: &WheelSpec, now: &WheelSpec) -> Result<Sized, SizingError> {
    let f = fan_stage(duty, fan)?;
    let [hub, _, tip] = f.sections;
    // A drawn vane has its middle angle half way up.
    let sections = [hub, f.half_way, tip];
    let chord = 1.1 * f.half_way.axial_chord;
    let v = vanes::design(
        sections.map(|s| s.radius),
        sections.map(|s| s.outlet),
        chord,
        fan.blades,
    )?;
    let ring = [f.hub_diameter, f.diameter].map(|d| d * MM);
    Ok(drawn(&v, ring, chord, fan.clockwise, now))
}

/// Vanes in the ring `now` has, for a flow of this `r c_u`; `through` is its
/// axial velocity for an area and a swirl.
fn in_ring(
    moment: f64,
    before: &WheelSpec,
    now: &WheelSpec,
    through: impl Fn(f64, f64) -> Result<f64, SizingError>,
) -> Result<Sized, SizingError> {
    let [hub, tip] = [now.front_hub, now.front_tip].map(|d| d / 2.0 / MM);
    if !(hub > 0.0 && tip > hub) {
        return Err(SizingError::BadInput("diameters"));
    }
    let mean = ((hub * hub + tip * tip) / 2.0).sqrt();
    // A drawn vane has its middle angle half way up.
    let radii = [hub, 0.5 * (hub + tip), tip];
    let axial = through(PI * (tip * tip - hub * hub), moment / mean)?;
    let flow = radii.map(|r| Triangle {
        blade_speed: 0.0,
        through: axial,
        swirl: moment / r,
    });
    let chord = 0.5 * (now.chords[0] + now.chords[1]) / MM;
    let v = vanes::design(radii, flow, chord, before.blades)?;
    let ring = [now.front_hub, now.front_tip];
    Ok(drawn(&v, ring, chord, before.clockwise, now))
}

fn drawn(v: &vanes::Vanes, ring: [f64; 2], chord: f64, clockwise: bool, now: &WheelSpec) -> Sized {
    let [hub, tip] = ring;
    let chord = chord * MM;
    let grown = grown(now, tip);
    let thickness = 0.1 * chord;
    Sized {
        spec: WheelSpec {
            kind: WheelKind::GuideVanes,
            clockwise,
            front_hub: hub,
            back_hub: hub,
            front_tip: tip,
            back_tip: tip,
            blades: v.count,
            front_angles: v.front,
            back_angles: v.back,
            chords: [chord; 2],
            thickness: [thickness; 2],
            length: hub_length(chord, thickness, grown.fillet),
            bore: grown.bore.min(0.9 * hub),
            ..grown
        },
        figures: Vec::new(),
        warnings: v.warnings.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duty::{behind, size};
    use crate::spec::draft;

    #[test]
    fn a_fan_gets_its_vanes() {
        let duty = Duty::preset(WheelKind::AxialFan);
        let fan = size(&duty, &WheelSpec::preset(WheelKind::AxialFan)).unwrap();
        let now = WheelSpec::preset(WheelKind::GuideVanes);
        let s = straighten(&duty, &fan.spec, &now).unwrap().spec;
        println!("{:?} {:?} {}", s.front_angles, s.back_angles, s.blades);
        assert!((s.back_tip - fan.spec.back_tip).abs() < 1e-9 * s.back_tip);
        // Euler: the swirl is the work over the blade speed.
        let u = duty.speed * PI / 30.0 * s.back_tip / 2000.0;
        let free = PI / 4.0 * (s.back_tip.powi(2) - s.back_hub.powi(2)) * 1e-6;
        let axial = duty.flow / 3600.0 / free;
        let efficiency = fan.figures[0].1;
        let swirl = duty.rise / (duty.density * efficiency) / u;
        assert!((s.front_angles[2].tan() - swirl / axial).abs() < 1e-3);
        draft(&s).unwrap();
    }

    /// Behind the bend: the swirl of the diffuser, faster on the smaller
    /// radius.
    #[test]
    fn vanes_behind_a_radial_diffuser_and_a_pump() {
        let duty = Duty::preset(WheelKind::RadialCompressor);
        let wheel = WheelSpec::preset(WheelKind::RadialCompressor);
        let wheel = size(&duty, &wheel).unwrap().spec;
        let vanes = WheelSpec::preset(WheelKind::Diffuser);
        let diffuser = behind(&duty, &wheel, &vanes).unwrap().spec;
        let ring = WheelSpec {
            front_hub: 96.0,
            front_tip: 108.0,
            ..WheelSpec::preset(WheelKind::GuideVanes)
        };
        let s = straighten(&duty, &diffuser, &ring).unwrap().spec;
        println!("{:?} {}", s.front_angles.map(f64::to_degrees), s.blades);
        let [hub, _, tip] = s.front_angles.map(f64::tan);
        assert!((hub * 96.0 - tip * 108.0).abs() < 1e-6);
        assert!(tip > 0.0);
        draft(&s).unwrap();

        let duty = Duty::preset(WheelKind::Pump);
        let pump = size(&duty, &WheelSpec::preset(WheelKind::Pump))
            .unwrap()
            .spec;
        let ring = WheelSpec {
            front_hub: 220.0,
            front_tip: 270.0,
            chords: [35.0; 2],
            ..WheelSpec::preset(WheelKind::GuideVanes)
        };
        let s = straighten(&duty, &pump, &ring).unwrap().spec;
        // The work of the wheel is its speed times the angular momentum.
        let p = pump_stage(&duty, &pump).unwrap();
        let moment = p.outlet.swirl * p.diameter / 2.0;
        let axial = duty.flow / 3600.0 / (PI / 4.0 * (0.27f64.powi(2) - 0.22f64.powi(2)));
        assert!((s.front_angles[2].tan() - moment / 0.135 / axial).abs() < 1e-9);
        assert!(straighten(&duty, &s, &ring).is_err());
    }
}
