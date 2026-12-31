// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curve of a pump or fan: typed, from the point it is meant for, or
//! computed from the dimensions of a wheel (docs/design/machine-maps.md).

use super::asked::{per_second, Component, MPA};
use super::machines::{why_no_map, why_no_size, Wheels};
use kangal_analysis::AnalysisError;
use kangal_network::map::PumpCurve;
use kangal_network::Substance;
use kangal_turbo::offdesign::{AxialFan, CentrifugalPump, CurvePoint, Rubs};
use kangal_turbo::sizing::{fan, pump};

/// m/s².
const GRAVITY: f64 = 9.806_65;
/// Seconds in an hour.
const HOUR: f64 = 3600.0;
/// Points of a computed curve, up to this times the flow of its duty.
const POINTS: u32 = 40;
const FAR: f64 = 2.0;
/// A computed curve is one of the fluid in this state, Pa and K.
const STATE: (f64, f64) = (1e5, 293.15);

/// Between which gains a computed curve lies at one flow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Banded {
    /// rad/s.
    pub speed: f64,
    /// m³/s.
    pub flow: f64,
    /// J/kg.
    pub between: [f64; 2],
}

/// J/kg of a head or pressure as `c` has it.
fn gained(c: &Component, v: f64) -> f64 {
    let s = c.settings;
    match s.chosen("gives") {
        "pressure" => v * MPA / s.get("density"),
        _ => v * GRAVITY,
    }
}

/// Flow, m³/s, and gain, J/kg, of the point typed.
fn point(c: &Component) -> [f64; 2] {
    let s = c.settings;
    let id = match s.chosen("gives") {
        "pressure" => "gain",
        _ => "head",
    };
    [s.get("volume_flow") / HOUR, gained(c, s.get(id))]
}

/// The curve of `c`, and its band when it was computed.
pub(super) fn curve(
    c: &Component,
    fluid: &Substance,
    wheels: &Wheels,
    notes: &mut Vec<String>,
) -> Result<(PumpCurve, Vec<Banded>), AnalysisError> {
    let s = c.settings;
    let speed = per_second(s.get("speed"));
    let typed = |made: Result<PumpCurve, _>| {
        let curve = made.map_err(|e| why_no_map(c, e))?;
        Ok((curve, Vec::new()))
    };
    match s.chosen("known") {
        "curve" => {
            let rows = c.rows.iter().filter(|r| r.len() == 3);
            let row = |r: &Vec<f64>| [r[0] / HOUR, gained(c, r[1]), r[2]];
            typed(PumpCurve::new(&rows.map(row).collect::<Vec<_>>(), speed))
        }
        "sized" if s.chosen("through") == "axial" => {
            let (made, duty) = sized_fan(c, speed)?;
            notes.push(format!(
                "{}: its curve is that of an axial fan of {:.0} mm sized for its point; below \
                 {:.0} m³/h it stalls",
                c.name,
                2000.0 * made.tip,
                HOUR * made.stalls(speed)
            ));
            computed(c, speed, duty, |flow| made.at(flow, speed))
        }
        "sized" => {
            let (made, duty) = sized_pump(c, speed)?;
            notes.push(format!(
                "{}: its curve is that of a centrifugal pump with a wheel of {:.0} mm sized for its \
                 point",
                c.name,
                2000.0 * made.tip
            ));
            let rubs = rubs(c, fluid);
            computed(c, speed, duty, |flow| made.at(flow, speed, &rubs))
        }
        "wheel" => {
            let found = wheels.get(c, "wheel")?;
            let (name, spec) = found.ok_or_else(|| c.refuse("it needs a wheel"))?;
            let gap = s.get("clearance") / 1000.0;
            let made = CentrifugalPump::of_wheel(spec, gap, speed)
                .ok_or_else(|| c.refuse(format!("{name} is no wheel of a centrifugal pump")))?;
            let duty = made.meets(speed);
            notes.push(format!(
                "{}: its curve is computed from {name}, with a volute made for {:.4} m³/h",
                c.name,
                HOUR * duty
            ));
            let rubs = rubs(c, fluid);
            computed(c, speed, duty, |flow| made.at(flow, speed, &rubs))
        }
        _ => {
            let [flow, gain] = point(c);
            typed(PumpCurve::rated(flow, gain, s.get("efficiency"), speed))
        }
    }
}

fn rubs(c: &Component, fluid: &Substance) -> Rubs {
    let (p, t) = STATE;
    Rubs::Walls {
        viscosity: fluid.viscosity(t) / fluid.density(p, t),
        roughness: c.settings.get("roughness") / 1000.0,
    }
}

fn sized_pump(c: &Component, speed: f64) -> Result<(CentrifugalPump, f64), AnalysisError> {
    let [flow, gain] = point(c);
    // Its dimensions do not hang on the density, only its power.
    let duty = pump::Duty {
        density: 1000.0,
        volume_flow: flow,
        head: gain / GRAVITY,
        speed,
        suction_head: None,
    };
    let choice = pump::Choice::default();
    let sized = pump::design(&duty, &choice).map_err(|e| why_no_size(c, e))?;
    let gap = c.settings.get("clearance") / 1000.0;
    let made = CentrifugalPump::of_sized(&sized, choice.blades, flow, gap);
    Ok((made, flow))
}

fn sized_fan(c: &Component, speed: f64) -> Result<(AxialFan, f64), AnalysisError> {
    let [flow, gain] = point(c);
    let duty = fan::Duty {
        density: 1.0,
        volume_flow: flow,
        pressure: gain,
        speed: Some(speed),
        diameter: None,
    };
    let choice = fan::Choice {
        clearance: c.settings.get("clearance") / 1000.0,
        ..fan::Choice::default()
    };
    let sized = fan::design(&duty, &choice).map_err(|e| why_no_size(c, e))?;
    let made = AxialFan::of_sized(&sized, choice.blades, choice.clearance);
    Ok((made, flow))
}

/// The curve as far as it gains anything.
fn computed(
    c: &Component,
    speed: f64,
    duty: f64,
    at: impl Fn(f64) -> CurvePoint,
) -> Result<(PumpCurve, Vec<Banded>), AnalysisError> {
    let step = FAR * duty / f64::from(POINTS);
    let points: Vec<CurvePoint> = (0..=POINTS)
        .map(|k| at(step * f64::from(k)))
        .take_while(|p| p.gained > 0.0 && (p.flow == 0.0 || p.efficiency > 0.0))
        .collect();
    if points.len() < 4 {
        return Err(c.refuse("a wheel of these dimensions gives nothing at this speed"));
    }
    let rows: Vec<[f64; 3]> = (points.iter())
        .map(|p| [p.flow, p.gained, p.efficiency])
        .collect();
    let curve = PumpCurve::new(&rows, speed).map_err(|e| why_no_map(c, e))?;
    let band = points.iter().map(|p| Banded {
        speed,
        flow: p.flow,
        between: [p.least, p.most],
    });
    Ok((curve, band.collect()))
}
