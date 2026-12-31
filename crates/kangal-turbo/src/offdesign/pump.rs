// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curve of a centrifugal pump from its dimensions
//! (docs/design/machine-maps.md, "Pumps").
//!
//! Euler's work with Wiesner's slip, less what is lost after J. F. Gülich,
//! *Centrifugal Pumps* (2014), chapter 3: friction, a flow that hits the
//! blades askew, a volute that suits one flow only; the leak through the
//! seal of the eye and the drag of the discs (J. W. Daily, R. E. Nece 1960)
//! take power on top. Bearings and shaft seals are not counted.

use super::curve::{CurvePoint, Rubs};
use crate::sizing::pump::Pump;
use crate::sizing::{slip_behind, work_slows};
use crate::spec::{WheelKind, WheelSpec};
use std::f64::consts::{PI, TAU};

/// Of the area at the rim, what the layers at the walls leave free.
const RIM_FREE: f64 = 0.92;
/// Of the velocity square to the best way, what is lost of its energy.
const ASKEW: f64 = 0.7;
/// The seal stands on this times the radius of the eye and is this times
/// that radius long.
const SEAL: [f64; 2] = [1.15, 0.2];
/// The swirl behind the wheel over that in the throat of the volute, whose
/// middle lies further out.
const OUTWARD: f64 = 0.8;
/// How uncertain a head is, below and above, from half the flow it is made
/// for on, and at no flow at all.
const KNOWN: [f64; 2] = [0.10, 0.05];
const UNKNOWN: [f64; 2] = [0.20, 0.15];

/// Lengths in m, angles from the meridional direction in rad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CentrifugalPump {
    pub hub: f64,
    pub eye: f64,
    pub tip: f64,
    pub width: f64,
    /// Of the blades at the mean radius of the inlet.
    pub inlet_blade: f64,
    pub inlet_free: f64,
    pub backsweep: f64,
    pub outlet_free: f64,
    /// At the inlet and at the rim.
    pub blades: [f64; 2],
    pub slip: f64,
    /// Radial gap of the seal around the eye; 0: nothing leaks.
    pub seal: f64,
    /// The flow the volute behind it suits, m³/s, and at which speed, rad/s; none: the wheel
    /// alone. Its throat stays as it is: at another speed it suits a flow that much larger or
    /// smaller.
    pub volute: Option<[f64; 2]>,
}

impl CentrifugalPump {
    pub fn of_sized(sized: &Pump, blades: u32, flow: f64, seal: f64) -> CentrifugalPump {
        let u2 = sized.outlet.blade_speed;
        // As the sizing counts: a leak of 3 % at the eye and the rim.
        let area = PI * sized.diameter * sized.width;
        CentrifugalPump {
            hub: 0.5 * sized.hub_diameter,
            eye: 0.5 * sized.eye_diameter,
            tip: 0.5 * sized.diameter,
            width: sized.width,
            inlet_blade: sized.blade_inlet[1],
            inlet_free: 1.0,
            backsweep: ((sized.slip * u2 - sized.outlet.swirl) / sized.outlet.through).atan(),
            outlet_free: (flow / 0.97 / (area * sized.outlet.through)).min(1.0),
            blades: [f64::from(blades); 2],
            slip: sized.slip,
            seal,
            volute: Some([flow, u2 / (0.5 * sized.diameter)]),
        }
    }

    /// Of a drawn wheel, which turns at `speed`; the volute suits the flow
    /// that meets the blades best. None: the wheel is no pump.
    pub fn of_wheel(wheel: &WheelSpec, seal: f64, speed: f64) -> Option<CentrifugalPump> {
        if wheel.kind != WheelKind::Pump {
            return None;
        }
        // Diameters in mm to radii in m.
        let radius = |d: f64| d / 2000.0;
        let (hub, eye, tip) = (
            radius(wheel.front_hub),
            radius(wheel.front_tip),
            radius(wheel.back_tip),
        );
        let first = f64::from(wheel.blades);
        let split = wheel.splitters > 0.0;
        let at_rim = if split { 2.0 * first } else { first };
        let acting = if split {
            first * (2.0 - wheel.splitters)
        } else {
            first
        };
        let thick = (wheel.thickness[0] + wheel.thickness[1]) / 2000.0;
        let backsweep = wheel.back_angles[1];
        let taken = |count: f64, r: f64, edge: f64, angle: f64| {
            (count * thick * edge / (TAU * r * angle.cos())).clamp(0.0, 0.6)
        };
        let mean = ((hub * hub + eye * eye) / 2.0).sqrt();
        let inlet_blade = wheel.front_angles[1];
        let mut out = CentrifugalPump {
            hub,
            eye,
            tip,
            width: wheel.width / 1000.0,
            inlet_blade,
            inlet_free: 1.0 - taken(first, mean, wheel.edges[0], inlet_blade),
            backsweep,
            outlet_free: RIM_FREE * (1.0 - taken(at_rim, tip, wheel.edges[1], backsweep)),
            blades: [first, at_rim],
            // With the factor of Gülich, as the sizing.
            slip: 0.98 * slip_behind(acting, backsweep, mean / tip),
            seal,
            volute: None,
        };
        let suits = out.meets(speed);
        out.volute = Some([suits, speed]);
        (suits.is_finite() && suits > 0.0 && hub < eye && eye < tip).then_some(out)
    }

    fn mean(&self) -> f64 {
        ((self.hub.powi(2) + self.eye.powi(2)) / 2.0).sqrt()
    }

    fn inlet_area(&self) -> f64 {
        PI * (self.eye.powi(2) - self.hub.powi(2)) * self.inlet_free
    }

    fn rim_area(&self) -> f64 {
        TAU * self.tip * self.width * self.outlet_free
    }

    /// The flow that comes along the blades of the inlet, m³/s.
    pub fn meets(&self, speed: f64) -> f64 {
        self.inlet_area() * speed * self.mean() / self.inlet_blade.tan()
    }

    /// Swirl behind the wheel when `through` m³/s go through it, m/s.
    fn swirl(&self, through: f64, speed: f64) -> f64 {
        self.slip * speed * self.tip - through / self.rim_area() * self.backsweep.tan()
    }

    /// Euler's work, J/kg: the whole head of a pump that loses nothing.
    pub fn work(&self, through: f64, speed: f64) -> f64 {
        speed * self.tip * self.swirl(through, speed)
    }

    /// Through the seal and back into the eye, m³/s: the pressure behind the
    /// wheel less what the turning water beside it holds back.
    fn leak(&self, flow: f64, speed: f64) -> f64 {
        if self.seal <= 0.0 {
            return 0.0;
        }
        let (around, long) = (SEAL[0] * self.eye, SEAL[1] * self.eye);
        let (u2, swirl) = (speed * self.tip, self.swirl(flow, speed));
        let held = (u2 * u2 - (speed * around).powi(2)) / 8.0;
        let behind = (u2 * swirl - swirl * swirl / 2.0 - held).max(0.0);
        let resists = 1.5 + 0.04 * long / (2.0 * self.seal);
        TAU * around * self.seal * (2.0 * behind / resists).sqrt()
    }

    /// At `flow` m³/s delivered and `speed` rad/s.
    pub fn at(&self, flow: f64, speed: f64, rubs: &Rubs) -> CurvePoint {
        let leak = self.leak(flow, speed);
        let through = flow + leak;
        let work = self.work(through, speed);
        let wheel = work - self.lost_in_wheel(through, speed, rubs);
        let gained = match self.volute {
            Some(suits) => wheel - self.lost_in_volute(flow, self.throat(suits), leak, speed),
            None => wheel,
        };
        let discs = rubs.discs(speed, self.tip);
        let efficiency = flow * gained / (through * work + discs);
        // Below half the flow it is made for, water runs back out of the
        // eye and into the rim, which no such sum follows.
        let made_for = match self.volute {
            Some([suits, at]) => suits * speed / at,
            None => self.meets(speed),
        };
        let short = (1.0 - 2.0 * flow / made_for).clamp(0.0, 1.0);
        let off = |i: usize| KNOWN[i] + (UNKNOWN[i] - KNOWN[i]) * short;
        CurvePoint {
            flow,
            gained,
            least: gained - off(0) * gained.abs(),
            most: gained + off(1) * gained.abs(),
            efficiency: efficiency.clamp(0.0, 1.0),
            rough: short > 0.0,
        }
    }

    fn lost_in_wheel(&self, through: f64, speed: f64, rubs: &Rubs) -> f64 {
        let (u1, u2) = (speed * self.mean(), speed * self.tip);
        let c1 = through / self.inlet_area();
        let c2 = through / self.rim_area();
        let swirl = self.swirl(through, speed);
        let askew = 0.5 * ASKEW * (u1 - c1 * self.inlet_blade.tan()).powi(2);
        let (w1, w2) = (c1.hypot(u1), c2.hypot(u2 - swirl));
        let mean = 0.5 * (w1 + w2);
        let path = (self.tip - self.mean()) / (0.5 * (self.inlet_blade + self.backsweep)).cos();
        let wide = |a: f64, b: f64| 2.0 * a * b / (a + b);
        let first = TAU * self.mean() * self.inlet_blade.cos() / self.blades[0];
        let last = TAU * self.tip * self.backsweep.cos() / self.blades[1];
        let hydraulic = 0.5 * (wide(first, self.eye - self.hub) + wide(last, self.width));
        // Gülich adds what the flow loses by not being that of a pipe.
        let drag = (rubs.friction(mean, hydraulic) + 0.0015) * (1.1 + 2.0 * self.width / self.tip);
        let friction = 4.0 * drag * path / hydraulic * mean * mean / 2.0;
        // Slowed down along the blades (Coppage 1956, as the compressors).
        let fast = c1.hypot(speed * self.eye);
        let ratio = self.eye / self.tip;
        let turned = self.blades[1] / PI * (1.0 - ratio) + 2.0 * ratio;
        let shared = work_slows(self.blades[1] > self.blades[0]);
        let slowed = 1.0 - w2 / fast + shared * swirl / u2 * w2 / (fast * turned);
        askew + friction + 0.05 * (slowed.max(0.0) * u2).powi(2)
    }

    /// The area of the throat that takes the swirl as it comes at this flow and speed, m².
    fn throat(&self, [suits, speed]: [f64; 2]) -> f64 {
        let through = suits + self.leak(suits, speed);
        suits / (OUTWARD * self.swirl(through, speed).max(1e-3 * speed * self.tip))
    }

    fn lost_in_volute(&self, flow: f64, throat: f64, leak: f64, speed: f64) -> f64 {
        let swirl = self.swirl(flow + leak, speed);
        let fast = flow / throat;
        let radial = (flow + leak) / self.rim_area();
        let mixes = 0.5 * ASKEW * (OUTWARD * swirl - fast).powi(2);
        // The flow outwards is lost, along the walls some of the swirl, and
        // the cone behind the throat gives back all but this part.
        mixes + 0.25 * radial * radial + 0.03 * swirl * swirl + 0.075 * fast * fast
    }
}
