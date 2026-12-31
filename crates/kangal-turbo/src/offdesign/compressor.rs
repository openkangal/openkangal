// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dimensions of a radial compressor its map is computed from: of a
//! wheel that is drawn, or of one that was just sized.

use super::choked;
use crate::sizing::compressor as sized;
use crate::sizing::{Gas, Total};
use crate::spec::{WheelKind, WheelSpec};
use std::f64::consts::{PI, TAU};

/// Radii and widths in m, angles in rad from the meridional direction,
/// positive against the rotation at the inlet and leaning back at the
/// outlet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Compressor {
    pub hub: f64,
    pub eye: f64,
    /// Blade angle at the inlet where half the flow passes on either side.
    pub inlet_blade: f64,
    /// The part of the inlet the blades leave free.
    pub inlet_free: f64,
    pub tip: f64,
    pub width: f64,
    pub backsweep: f64,
    /// The part of the outlet the blades and slow layers leave free.
    pub outlet_free: f64,
    pub blades: f64,
    /// Full blades and the splitters by the part of the length they have.
    pub acting: f64,
    /// Along the axis.
    pub length: f64,
    pub clearance: f64,
    pub diffuser: DiffuserShape,
}

/// What stands around the wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffuserShape {
    /// Radius at which the vanes, or without them the plates alone, begin.
    pub inlet: f64,
    pub width: f64,
    /// Smallest area between the vanes, m²; none without vanes.
    pub throat: Option<f64>,
    /// Angle of the vanes at their front edge.
    pub vane_angle: f64,
    /// Area square to the flow behind it, m²; without vanes the radius it
    /// ends at says it.
    pub outlet: Outlet,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outlet {
    Area(f64),
    Radius(f64),
}

/// The outlet a wheel without a diffuser of its own is given: a gap between
/// two plates, as the sizing has it.
const PLATES: [f64; 2] = [1.02, 1.7];

/// Slow layers on the walls of the inlet and the outlet.
const LAYERS: [f64; 2] = [0.98, 0.95];

/// What the throat of a sized wheel passes at least, over its own flow: with
/// less a wheel for much flow at a high speed would choke at its own point.
const THROAT_SPARE: f64 = 1.05;

/// The throat between two of `vanes` straight vanes that begin at `radius`
/// under `angle`, m: from the front edge of one square to its neighbour.
fn opening(vanes: f64, radius: f64, angle: f64) -> f64 {
    let apart = TAU / vanes;
    radius * (apart.sin() * angle.cos() + (1.0 - apart.cos()) * angle.sin())
}

impl Compressor {
    /// Of a drawn wheel, with the diffuser drawn around it or two plain
    /// plates. `None` when `wheel` is no radial compressor.
    pub fn of_wheel(wheel: &WheelSpec, around: Option<&WheelSpec>) -> Option<Compressor> {
        if wheel.kind != WheelKind::RadialCompressor {
            return None;
        }
        // Diameters in mm to radii in m.
        let radius = |d: f64| d / 2000.0;
        let (hub, eye) = (radius(wheel.front_hub), radius(wheel.front_tip));
        let (tip, width) = (radius(wheel.back_tip), wheel.width / 1000.0);
        let blades = f64::from(wheel.blades);
        let full = wheel.splitters <= 0.0;
        let mean = ((hub * hub + eye * eye) / 2.0).sqrt();
        let angle = |all: [f64; 3]| {
            // The tangent of a blade angle grows with the radius, as the
            // speed of the blade does.
            let part = (mean - hub) / (eye - hub);
            let ([a, _, b], part) = (all.map(f64::tan), part.clamp(0.0, 1.0));
            (a + (b - a) * part).atan()
        };
        let inlet_blade = angle(wheel.front_angles);
        let backsweep = wheel.back_angles[1];
        let thick = (wheel.thickness[0] + wheel.thickness[1]) / 2000.0;
        let taken = |count: f64, r: f64, edge: f64, angle: f64| {
            (count * thick * edge / (TAU * r * angle.cos())).clamp(0.0, 0.6)
        };
        let at_rim = if full { blades } else { 2.0 * blades };
        let diffuser = around
            .filter(|d| d.kind == WheelKind::Diffuser)
            .map_or_else(|| DiffuserShape::plates(tip, width), DiffuserShape::of);
        Some(Compressor {
            hub,
            eye,
            inlet_blade,
            inlet_free: LAYERS[0] * (1.0 - taken(blades, mean, wheel.edges[0], inlet_blade)),
            tip,
            width,
            backsweep,
            outlet_free: LAYERS[1] * (1.0 - taken(at_rim, tip, wheel.edges[1], backsweep)),
            blades,
            acting: if full {
                blades
            } else {
                blades * (2.0 - wheel.splitters)
            },
            length: wheel.length / 1000.0,
            clearance: wheel.clearance / 1000.0,
            diffuser,
        })
    }

    /// Of a wheel just sized for `duty`. Its blades meet the flow the way they
    /// lose least at the flow it was sized for, or stand as much further open
    /// as their throat needs to pass it.
    pub fn of_sized(
        wheel: &sized::Compressor,
        choice: &sized::Choice,
        duty: &sized::Duty,
    ) -> Compressor {
        let blades = f64::from(choice.blades);
        let part = choice.splitters.map_or(0.0, |s| 1.0 - s);
        let flow = wheel.inlet[1].relative_angle();
        let d = &wheel.diffuser;
        let (inlet, width) = (d.inlet_diameter / 2.0, d.width);
        let vaned = d.vanes > 0;
        let end = d.outlet_diameter / 2.0;
        let mut made = Compressor {
            hub: wheel.hub_diameter / 2.0,
            eye: wheel.eye_diameter / 2.0,
            inlet_blade: blade_for(flow, wheel.eye_free),
            inlet_free: wheel.eye_free,
            tip: wheel.diameter / 2.0,
            width: wheel.width,
            backsweep: choice.backsweep,
            outlet_free: choice.free_area,
            blades,
            acting: blades * (1.0 + part),
            length: wheel.length,
            clearance: choice.clearance,
            diffuser: DiffuserShape {
                inlet,
                width,
                throat: vaned.then(|| {
                    let vanes = f64::from(d.vanes);
                    vanes * width * opening(vanes, inlet, d.vane_angle)
                }),
                vane_angle: d.vane_angle,
                outlet: match vaned {
                    true => Outlet::Area(TAU * end * width * d.exit_angle.cos()),
                    false => Outlet::Radius(end),
                },
            },
        };
        let passes = made.inducer_choke(&duty.gas, duty.inlet, wheel.speed);
        let open = passes / made.inlet_blade.cos();
        let needed = (THROAT_SPARE * duty.mass_flow / open).min(1.0);
        made.inlet_blade = made.inlet_blade.min(needed.acos());
        made
    }

    /// The radius with half of the inlet inside it.
    pub(super) fn mean(&self) -> f64 {
        ((self.eye * self.eye + self.hub * self.hub) / 2.0).sqrt()
    }

    pub(super) fn inlet_area(&self) -> f64 {
        PI * (self.eye * self.eye - self.hub * self.hub) * self.inlet_free
    }

    /// The most the passages between the blades can carry at `speed`: the
    /// speed of sound relative to them in their throat (Dixon, Hall,
    /// chapter 7, "Choking of the stage").
    pub(super) fn inducer_choke(&self, gas: &Gas, inlet: Total, speed: f64) -> f64 {
        let blade = (speed * self.mean()).powi(2);
        // The total temperature the turning blades see.
        let warmer = 1.0 + blade / (2.0 * gas.cp * inlet.t);
        let seen = Total {
            t: inlet.t * warmer,
            p: inlet.p * warmer.powf(1.0 / gas.exponent()),
        };
        choked(gas, seen) * self.inlet_area() * self.inlet_blade.cos()
    }
}

/// The flow angle blades of angle `blade` lose least at, when they leave the
/// part `free` of the inlet (Stanitz 1953, as NASA TN D-7487 uses it).
pub(super) fn best_angle(blade: f64, free: f64) -> f64 {
    let t = blade.tan();
    blade - ((1.0 - free) * t / (1.0 + free * t * t)).atan()
}

/// The blade angle that is best for the flow angle `flow`.
fn blade_for(flow: f64, free: f64) -> f64 {
    let mut blade = flow;
    for _ in 0..40 {
        blade = flow + (blade - best_angle(blade, free));
    }
    blade
}

impl DiffuserShape {
    fn plates(tip: f64, width: f64) -> DiffuserShape {
        DiffuserShape {
            inlet: PLATES[0] * tip,
            width,
            throat: None,
            vane_angle: 0.0,
            outlet: Outlet::Radius(PLATES[1] * tip),
        }
    }

    /// Of drawn vanes.
    fn of(d: &WheelSpec) -> DiffuserShape {
        let (inlet, width) = (d.front_tip / 2000.0, d.width / 1000.0);
        let (vanes, end) = (f64::from(d.blades), d.back_tip / 2000.0);
        let thick = (d.thickness[0] + d.thickness[1]) / 2000.0;
        let [angle, leaves] = [d.front_angles[1], d.back_angles[1]];
        // Half of either vane stands in the opening.
        let opening = (opening(vanes, inlet, angle) - thick * d.edges[0]).max(0.1 * thick);
        let between = (TAU * end * leaves.cos() - vanes * thick * d.edges[1]).max(0.1 * end);
        DiffuserShape {
            inlet,
            width,
            throat: Some(vanes * width * opening),
            vane_angle: angle,
            outlet: Outlet::Area(between * width),
        }
    }
}
