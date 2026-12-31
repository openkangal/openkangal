// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dimensions of a turbine stage its map is computed from: of drawn
//! vanes and wheel, or of a stage that was just sized.

use super::turbine::{expand, lost, Turbine};
use crate::sizing::axial_turbine::{self as axial, soderberg};
use crate::sizing::radial_turbine as radial;
use crate::sizing::{Gas, Total};
use crate::spec::{WheelKind, WheelSpec};
use std::f64::consts::{PI, TAU};

/// Slow layers on the walls.
const FREE: f64 = 0.96;
/// Loss coefficients of the nozzles and the wheel of a radial turbine, as
/// the sizing has them (Dixon, Hall, chapter 8).
const RADIAL: [f64; 2] = [0.10, 0.5];
/// The nozzles of a drawn radial wheel turn the gas between these angles,
/// from the radius: 50° and 72°, as the sizing has them.
const NOZZLE_ANGLES: [f64; 2] = [0.87, 1.2566];
/// Density at the rim over that behind a radial wheel at its best point.
const THINNER: f64 = 1.25;

/// The radius with half of the area inside it.
fn middle(hub: f64, tip: f64) -> f64 {
    ((hub * hub + tip * tip) / 2.0).sqrt()
}

/// Soderberg's loss at the Reynolds number he gives his curves for.
fn usual(turning: f64, aspect: f64, wheel: bool) -> f64 {
    soderberg(turning, aspect.max(0.3), 1e5, wheel)
}

impl Turbine {
    /// Of a drawn wheel, axial or radial, with the vanes drawn before it.
    /// Without vanes an axial wheel gets those that let the flow meet its
    /// blades well at the mean radius when a hub without reaction is
    /// wanted; a radial one those that feed its rim with what its outlet
    /// passes without swirl.
    /// `None` when `wheel` is no turbine.
    pub fn of_wheel(wheel: &WheelSpec, vanes: Option<&WheelSpec>) -> Option<Turbine> {
        let radius = |d: f64| d / 2000.0;
        let vanes = vanes.filter(|v| v.kind == WheelKind::GuideVanes);
        let thick = |w: &WheelSpec| (w.thickness[0] + w.thickness[1]) / 2000.0;
        let taken = |w: &WheelSpec, r: f64, angle: f64| {
            let edge = f64::from(w.blades) * thick(w) * w.edges[1];
            (1.0 - edge / (TAU * r * angle.cos())).max(0.3)
        };
        match wheel.kind {
            WheelKind::AxialTurbine => {
                let (hub, tip) = (radius(wheel.back_hub), radius(wheel.back_tip));
                let (hub_in, tip_in) = (radius(wheel.front_hub), radius(wheel.front_tip));
                let area = |h: f64, t: f64| PI * (t * t - h * h) * FREE;
                let (blade_in, blade_out) = (wheel.front_angles[1], wheel.back_angles[1]);
                let height = tip - hub;
                let chord = 0.0005 * (wheel.chords[0] + wheel.chords[1]);
                let (swirl, passed) = match vanes {
                    Some(v) => {
                        let angle = v.back_angles[1];
                        let r = middle(radius(v.back_hub), radius(v.back_tip));
                        (angle, taken(v, r, angle))
                    }
                    // tan of the flow angle = that of the blade + U / c; the
                    // outlet without swirl says U / c.
                    None => ((blade_in.tan() + blade_out.tan()).atan(), 0.95),
                };
                let mean_in = middle(hub_in, tip_in);
                Some(Turbine {
                    inlet: mean_in,
                    outlet: middle(hub, tip),
                    vane_throat: area(hub_in, tip_in) * swirl.cos() * passed,
                    inlet_area: area(hub_in, tip_in),
                    blade_in,
                    throat: area(hub, tip)
                        * blade_out.cos()
                        * taken(wheel, middle(hub, tip), blade_out),
                    outlet_area: area(hub, tip),
                    vane_loss: usual(swirl, height / chord, false),
                    loss: usual(blade_in + blade_out, height / chord, true),
                    chord: Some(chord),
                    kept: (1.0 - 1.5 * wheel.clearance / 1000.0 / height).max(0.5),
                })
            }
            WheelKind::RadialTurbine => {
                let (hub, tip) = (radius(wheel.front_hub), radius(wheel.front_tip));
                let (rim, width) = (radius(wheel.back_tip), wheel.width / 1000.0);
                let rim_area = TAU * rim * width * FREE;
                let mean = middle(hub, tip);
                let angle = wheel.front_angles[1];
                let out = PI * (tip * tip - hub * hub) * FREE;
                // Both velocities over the turning speed.
                let swirl = best_swirl(f64::from(wheel.blades)) * rim;
                let behind = mean / angle.tan().abs().max(1e-3);
                let turn = THINNER * swirl * rim_area / (behind * out);
                let nozzles = turn.atan().clamp(NOZZLE_ANGLES[0], NOZZLE_ANGLES[1]);
                Some(Turbine {
                    inlet: rim,
                    outlet: mean,
                    vane_throat: rim_area * nozzles.cos(),
                    inlet_area: rim_area,
                    blade_in: best_at_rim(f64::from(wheel.blades), nozzles),
                    throat: out * angle.cos() * taken(wheel, mean, angle),
                    outlet_area: out,
                    vane_loss: RADIAL[0],
                    loss: RADIAL[1],
                    chord: None,
                    kept: (1.0 - 0.1 * wheel.clearance / wheel.width).max(0.5),
                })
            }
            _ => None,
        }
    }

    /// Of an axial stage just sized. Its throats are cut so that it passes
    /// `flow`, kg/s, in the state it was sized for.
    pub fn of_axial(
        stage: &axial::AxialTurbine,
        clearance: f64,
        gas: &Gas,
        inlet: Total,
        flow: f64,
    ) -> Option<Turbine> {
        let middle = &stage.sections[1];
        let (before, behind) = (&middle.inlet, &middle.outlet);
        let height = 0.5 * (stage.rotor.tip_diameter - stage.rotor.hub_diameter);
        let chord = stage.rotor.chord;
        let turned = behind.relative_angle() - before.relative_angle();
        let start = Turbine {
            inlet: middle.radius,
            outlet: middle.radius,
            vane_throat: 0.0,
            inlet_area: 0.0,
            blade_in: -before.relative_angle(),
            throat: 0.0,
            outlet_area: 0.0,
            vane_loss: usual(before.flow_angle(), height / chord, false),
            loss: usual(turned, height / chord, true),
            chord: Some(chord),
            kept: (1.0 - 1.5 * clearance / height).max(0.5),
        };
        let speed = before.blade_speed / middle.radius;
        start.cut(
            gas,
            inlet,
            flow,
            speed,
            [before.absolute(), before.through],
            stage.outlet_total,
            [behind.relative(), behind.through, behind.absolute()],
        )
    }

    /// Of a radial stage just sized, cut the same way.
    pub fn of_radial(
        stage: &radial::RadialTurbine,
        gas: &Gas,
        inlet: Total,
        flow: f64,
    ) -> Option<Turbine> {
        let (before, behind) = (&stage.inlet, &stage.outlet[1]);
        let mean = behind.blade_speed / stage.speed;
        let start = Turbine {
            inlet: stage.diameter / 2.0,
            outlet: mean,
            vane_throat: 0.0,
            inlet_area: 0.0,
            blade_in: -before.relative_angle(),
            throat: 0.0,
            outlet_area: 0.0,
            vane_loss: RADIAL[0],
            loss: RADIAL[1],
            chord: None,
            kept: 1.0,
        };
        start.cut(
            gas,
            inlet,
            flow,
            stage.speed,
            [before.absolute(), before.through],
            stage.outlet_total,
            [behind.relative(), behind.through, behind.absolute()],
        )
    }

    /// The areas that carry `flow` with the velocities `vanes` (all of it,
    /// that through the annulus) and `wheel` (relative, through, absolute).
    #[allow(clippy::too_many_arguments)]
    fn cut(
        mut self,
        gas: &Gas,
        inlet: Total,
        flow: f64,
        speed: f64,
        vanes: [f64; 2],
        outlet: Total,
        wheel: [f64; 3],
    ) -> Option<Turbine> {
        // The pressure at which the vanes give their velocity, with loss.
        let mut own = self.vane_loss;
        let mut between = inlet.p;
        for _ in 0..30 {
            let ideal = vanes[0].powi(2) * (1.0 + own) / (2.0 * gas.cp * inlet.t);
            if ideal >= 0.95 {
                return None;
            }
            between = inlet.p * (1.0 - ideal).powf(1.0 / gas.exponent());
            own = lost(gas, inlet, between, self.vane_loss, self.chord);
        }
        let dense = expand(gas, inlet, between, own).density;
        self.vane_throat = flow / (dense * vanes[0]);
        self.inlet_area = flow / (dense * vanes[1]);
        let (_, behind, dense) = gas.state(outlet, wheel[2])?;
        self.outlet_area = flow / (dense * wheel[1]);
        // The throat of the wheel: the losses here and those of the sizing
        // are not summed the same way, so it is found by trying.
        let start = flow / (dense * wheel[0]);
        let (mut small, mut large) = (0.5 * start, 2.0 * start);
        for _ in 0..60 {
            self.throat = 0.5 * (small + large);
            if self.expansion(gas, inlet, speed, behind).flow < flow {
                small = self.throat;
            } else {
                large = self.throat;
            }
        }
        Some(self)
    }
}

/// The swirl at the rim over its speed that suits so many straight blades.
fn best_swirl(blades: f64) -> f64 {
    1.0 - 0.63 * PI / blades
}

/// The angle of the relative flow, in the direction of the rotation, a
/// radial wheel of so many straight blades is met best at when the vanes
/// turn the flow to `angle` (the slip of Dixon, Hall, chapter 8).
fn best_at_rim(blades: f64, angle: f64) -> f64 {
    let slip = best_swirl(blades);
    let through = slip / angle.tan();
    (slip - 1.0).atan2(through)
}
