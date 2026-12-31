// SPDX-License-Identifier: AGPL-3.0-or-later
//! The relative speeds along a blade half way up, on its two sides and
//! between them.
//!
//! Between the blades the flow has the area of the passage and the rothalpy
//! of the inlet, at the radius whose square is the mean over that area (S. L.
//! Dixon, C. A. Hall, *Fluid Mechanics and Thermodynamics of Turbomachinery*,
//! chapter 7). The difference between the two sides is that of a flow without
//! rotation of its own (J. D. Stanitz, V. D. Prian, NACA TN 2421, 1951):
//! `2π/Z cos β d(r c_u)/dl`. Close to an edge the real flow leaves the
//! direction of the blade, by the slip at a rim; there the numbers are too
//! large.

use super::{area_and_middle, blades_at, local, STATIONS};
use crate::duty::{size, Duty, Figure};
use crate::sizing::{Gas, SizingError, Total};
use crate::spec::{WheelKind, WheelSpec};
use crate::wheel::Wheel;
use std::f64::consts::{PI, TAU};

const MM: f64 = 1000.0;
/// Rounds to find a density or a swirl that depends on the result.
const ROUNDS: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fluid {
    /// kg/m³.
    Liquid(f64),
    /// With its total state before the wheel.
    Gas(Gas, Total),
}

/// What passes the wheel, in SI units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stream {
    fluid: Fluid,
    /// kg/s.
    flow: f64,
    /// rad/s, 0 for standing vanes.
    speed: f64,
    /// It enters without swirl of its own; else as the blades ask.
    straight: bool,
    /// It runs from the back to the front.
    inwards: bool,
}

impl Stream {
    /// The stream of a wheel at its duty, in the units of a dialog.
    pub fn of(duty: &Duty, spec: &WheelSpec) -> Result<Stream, SizingError> {
        let kind = spec.kind;
        let stands = matches!(kind, WheelKind::GuideVanes | WheelKind::Diffuser);
        let sized = || {
            let of = match kind {
                // Its stream is the one behind the compressor.
                WheelKind::Diffuser => size(duty, &WheelSpec::preset(WheelKind::RadialCompressor)),
                _ => size(duty, spec),
            }?;
            let read = move |f: Figure| of.figures.iter().find(|x| x.0 == f).map(|x| x.1);
            Ok::<_, SizingError>(read)
        };
        let speed = match (stands, duty.speed > 0.0) {
            (true, _) => 0.0,
            (_, true) => duty.speed,
            _ => sized()?(Figure::Speed).ok_or(SizingError::BadInput("speed"))?,
        };
        let inlet = Total {
            t: duty.temperature,
            p: duty.pressure * 1e5,
        };
        let (fluid, flow) = match kind {
            WheelKind::AxialFan | WheelKind::Pump => (
                Fluid::Liquid(duty.density),
                duty.flow / 3600.0 * duty.density,
            ),
            WheelKind::RadialCompressor => (Fluid::Gas(Gas::AIR, inlet), duty.flow),
            WheelKind::Diffuser => {
                let t = sized()?(Figure::OutletTemperature);
                let behind = Total {
                    t: t.ok_or(SizingError::NoWork)?,
                    p: inlet.p * duty.rise,
                };
                (Fluid::Gas(Gas::AIR, behind), duty.flow)
            }
            _ => (Fluid::Gas(Gas::COMBUSTION, inlet), duty.flow),
        };
        let usable = flow.is_finite() && flow > 0.0 && speed.is_finite();
        if !usable {
            return Err(SizingError::BadInput("flow"));
        }
        Ok(Stream {
            fluid,
            flow,
            speed: speed * PI / 30.0,
            straight: !matches!(
                kind,
                WheelKind::AxialTurbine | WheelKind::RadialTurbine | WheelKind::Diffuser
            ),
            inwards: kind == WheelKind::RadialTurbine,
        })
    }

    /// The density before the wheel at the speed `c`; `None`: no such flow.
    fn density(&self, c: f64) -> Option<f64> {
        match self.fluid {
            Fluid::Liquid(rho) => Some(rho),
            Fluid::Gas(gas, total) => gas.state(total, c).map(|s| s.2),
        }
    }

    /// The speed that carries the flow through `area` (m²).
    fn through(&self, area: f64, u: f64, brought: f64) -> Result<f64, SizingError> {
        match self.fluid {
            Fluid::Liquid(rho) => Ok(self.flow / (rho * area)),
            Fluid::Gas(gas, total) => {
                let relative = relative_total(gas, total, u, brought).ok_or(SizingError::NoWork)?;
                gas.velocity(relative, self.flow, area, 0.0)
            }
        }
    }

    /// The flow over the largest one that passes the throat; `None` for a
    /// liquid.
    fn choking(&self, area: f64, u: f64, brought: f64) -> Option<f64> {
        let Fluid::Gas(gas, total) = self.fluid else {
            return None;
        };
        let relative = relative_total(gas, total, u, brought)?;
        let sonic = gas.sonic(relative);
        let (_, _, rho) = gas.state(relative, sonic)?;
        Some(self.flow / (rho * sonic * area))
    }
}

/// The total state seen from the wheel, without losses: the rothalpy
/// `cp T0 - u1 c1` stays.
fn relative_total(gas: Gas, total: Total, u: f64, brought: f64) -> Option<Total> {
    let t = total.t + (0.5 * u * u - brought) / gas.cp;
    (t > 0.0).then(|| Total {
        t,
        p: total.p * (t / total.t).powf(1.0 / gas.exponent()),
    })
}

/// The speeds along the blade, m/s.
#[derive(Clone, Debug, PartialEq)]
pub struct Speeds {
    /// `[way, speed]` from the front to the back edge of the blade.
    pub mean: Vec<[f64; 2]>,
    /// On the side that sucks and on the one that presses.
    pub suction: Vec<[f64; 2]>,
    pub pressure: Vec<[f64; 2]>,
    /// Speed out of the passage over the one into it.
    pub slowing: f64,
    /// Largest speed on the blade over the one that leaves it.
    pub peak: f64,
    /// The flow over the largest one the throat lets pass, for a gas.
    pub choking: Option<f64>,
    /// Angle of the flow less that of the blade at the front edge: at the
    /// hub, half way and at the tip; where the flow comes without swirl.
    pub incidence: Option<[f64; 3]>,
}

/// One place along the blade.
struct Place {
    way: f64,
    /// Length of the meridional path to here, m.
    path: f64,
    angle: f64,
    mean: f64,
    /// `r c_u`, m²/s.
    moment: f64,
}

/// The speeds of `stream` in the wheel; `clockwise` as it turns.
pub fn speeds(wheel: &Wheel, stream: &Stream, clockwise: bool) -> Result<Speeds, SizingError> {
    let rotation = if clockwise { -1.0 } else { 1.0 };
    let direction = if stream.inwards { -1.0 } else { 1.0 };
    let entry = if stream.inwards { 1.0 } else { 0.0 };
    // Swirl with the rotation of a relative flow `w` along the blade.
    let swirl = |u: f64, angle: f64, w: f64| u + rotation * direction * w * angle.sin();
    let place = |way: f64, path: f64, brought: f64| -> Result<Place, SizingError> {
        let l = local(wheel, way, 0.5);
        let (r, u) = (l.r / MM, stream.speed * l.r / MM);
        let [area, middle] = area_and_middle(wheel, way);
        let mean = stream.through(area / MM.powi(2), stream.speed * middle / MM, brought)?;
        Ok(Place {
            way,
            path,
            angle: l.angle,
            mean,
            moment: r * swirl(u, l.angle, mean),
        })
    };
    // The swirl a turbine wheel meets is the one its blades ask for.
    let mut brought = 0.0;
    if !stream.straight && stream.speed > 0.0 {
        for _ in 0..ROUNDS {
            let p = place(entry, 0.0, brought)?;
            brought += 0.5 * (stream.speed * p.moment - brought);
        }
    }
    let step = 1.0 / STATIONS as f64;
    let mut places = Vec::new();
    let mut path = 0.0;
    for k in 0..=STATIONS {
        let way = k as f64 * step;
        if k > 0 {
            path += local(wheel, way - 0.5 * step, 0.5).along * step / MM;
        }
        places.push(place(way, path, brought)?);
    }
    let half = |k: usize| {
        let (a, b) = (&places[k.saturating_sub(1)], &places[(k + 1).min(STATIONS)]);
        let turning = ((b.moment - a.moment) / (b.path - a.path)).abs();
        let p = &places[k];
        0.5 * TAU / blades_at(wheel, p.way) as f64 * p.angle.cos() * turning
    };
    let curve = |of: &dyn Fn(usize) -> f64| -> Vec<[f64; 2]> {
        (0..=STATIONS).map(|k| [places[k].way, of(k)]).collect()
    };
    let suction = curve(&|k| places[k].mean + half(k));
    let (first, last) = (&places[0], &places[STATIONS]);
    let (into, out) = if stream.inwards {
        (last.mean, first.mean)
    } else {
        (first.mean, last.mean)
    };
    let peak = suction.iter().map(|p| p[1]).fold(0.0, f64::max);
    let choking = super::throat(wheel).and_then(|t| {
        let u = stream.speed * t.radius / MM;
        stream.choking(t.area / MM.powi(2), u, brought)
    });
    Ok(Speeds {
        mean: curve(&|k| places[k].mean),
        pressure: curve(&|k| places[k].mean - half(k)),
        suction,
        slowing: out / into,
        peak: peak / out,
        choking,
        incidence: incidence(wheel, stream, rotation),
    })
}

/// Of a flow without swirl, even over the height, on the front edge.
fn incidence(wheel: &Wheel, stream: &Stream, rotation: f64) -> Option<[f64; 3]> {
    if !stream.straight || stream.speed <= 0.0 {
        return None;
    }
    let free = super::over_span(|s| {
        let l = local(wheel, 0.0, s);
        TAU * l.r * l.height
    });
    let area = free / MM.powi(2);
    let mut through = stream.flow / (stream.density(0.0)? * area);
    for _ in 0..ROUNDS {
        let density = stream.density(through)?;
        through += 0.5 * (stream.flow / (density * area) - through);
    }
    Some([0.0, 0.5, 1.0].map(|s| {
        let l = local(wheel, 0.0, s);
        let flow = (stream.speed * l.r / MM).atan2(through);
        flow + rotation * l.angle
    }))
}
