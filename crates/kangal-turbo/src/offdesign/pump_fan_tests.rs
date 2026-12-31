// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves of pumps and fans against what must hold and what was measured.

use super::{AxialFan, CentrifugalPump, Rubs};
use crate::sizing::{fan, pump, slip_factor};
use crate::spec::{WheelKind, WheelSpec};
use std::f64::consts::PI;

const WATER: Rubs = Rubs::Walls {
    viscosity: 1e-6,
    roughness: 1e-5,
};

fn sized(flow: f64, head: f64, rpm: f64) -> (CentrifugalPump, f64, pump::Pump) {
    let speed = rpm * PI / 30.0;
    let duty = pump::Duty {
        density: 1000.0,
        volume_flow: flow,
        head,
        speed,
        suction_head: None,
    };
    let choice = pump::Choice::default();
    let own = pump::design(&duty, &choice).unwrap();
    let seal = 1.5e-4 + 5e-4 * own.eye_diameter;
    let made = CentrifugalPump::of_sized(&own, choice.blades, flow, seal);
    (made, speed, own)
}

/// Friction that does not know the size: flow with the speed, head with its
/// square, the same efficiency. With real walls the slow one is worse.
#[test]
fn a_pump_follows_the_affinity_laws() {
    let (p, speed, _) = sized(0.02, 30.0, 2900.0);
    let even = Rubs::Even(0.005);
    for part in [0.4, 1.0, 1.3] {
        let full = p.at(part * 0.02, speed, &even);
        let half = p.at(part * 0.01, 0.5 * speed, &even);
        assert!((half.gained / full.gained - 0.25).abs() < 1e-12);
        assert!((half.efficiency - full.efficiency).abs() < 1e-12);
    }
    let full = p.at(0.02, speed, &WATER);
    let slow = p.at(0.002, 0.1 * speed, &WATER);
    assert!(slow.efficiency < full.efficiency - 0.01);
    let rough = Rubs::Walls {
        viscosity: 1e-6,
        roughness: 5e-4,
    };
    assert!(p.at(0.02, speed, &rough).efficiency < full.efficiency - 0.02);
}

/// Without losses the head falls from `slip u²` in a line: Euler.
#[test]
fn the_work_is_the_line_of_euler() {
    let (p, speed, own) = sized(0.02, 30.0, 2900.0);
    let tip = speed * p.tip;
    assert!((p.work(0.0, speed) - p.slip * tip * tip).abs() < 1e-9);
    let [a, b, c] = [0.0, 0.01, 0.02].map(|q| p.work(q, speed));
    assert!((a - 2.0 * b + c).abs() < 1e-9 * a);
    let made_for = p.work(0.02 / 0.97, speed);
    assert!((made_for / (tip * own.outlet.swirl) - 1.0).abs() < 1e-9);
}

/// At the point a pump was sized for its curve comes back to that point.
#[test]
fn a_sized_pump_gives_its_head() {
    for (flow, head, rpm) in [
        (0.02, 30.0, 2900.0),
        (0.05, 20.0, 1450.0),
        (0.0111, 40.0, 2900.0),
        (0.3, 30.0, 1450.0),
    ] {
        let (p, speed, own) = sized(flow, head, rpm);
        let at = p.at(flow, speed, &WATER);
        let gives = at.gained / 9.80665;
        assert!((gives / head - 1.0).abs() < 0.08, "{gives} of {head} m");
        assert!((at.efficiency - own.efficiency).abs() < 0.09, "{at:?}");
        assert!(!at.rough && p.at(0.3 * flow, speed, &WATER).rough);
        let falls = p.at(1.4 * flow, speed, &WATER);
        assert!(falls.gained < at.gained && falls.efficiency < at.efficiency);
    }
}

/// The shrouded wheel of NASA TN D-4613 (M. J. Miller, R. F. Soltis, 1968)
/// in water: 14 blades at half the height counted as whole ones at the rim.
/// Head over the square of the rim speed, read by eye from figure 7.
#[test]
fn a_tested_wheel() {
    let speed = 3000.0 * PI / 30.0;
    let (hub, eye, tip): (f64, f64, f64) = (0.0348, 0.0535, 0.0944);
    let wheel = CentrifugalPump {
        hub,
        eye,
        tip,
        width: 0.00485,
        inlet_blade: 64.7f64.to_radians(),
        inlet_free: 0.95,
        backsweep: 0.0,
        outlet_free: 0.926,
        blades: [7.0, 28.0],
        slip: slip_factor(28.0, 0.0),
        seal: 0.0,
        volute: None,
    };
    let area = PI * (eye * eye - hub * hub);
    let at = |phi: f64| {
        let p = wheel.at(phi * speed * eye * area, speed, &WATER);
        let square = (speed * tip).powi(2);
        [p.least, p.gained, p.most].map(|v| v / square)
    };
    // Made for 0.363.
    for (phi, measured) in [(0.29, 0.835), (0.336, 0.84), (0.38, 0.83), (0.5, 0.795)] {
        let [least, found, most] = at(phi);
        assert!((found / measured - 1.0).abs() < 0.10, "{phi}: {found}");
        assert!(least < measured && measured < most, "{phi}: {least} {most}");
    }
    // Below half of it the measured head lies in the wider band.
    for (phi, measured) in [(0.09, 0.707), (0.155, 0.775)] {
        let [least, _, most] = at(phi);
        assert!(least < measured && measured < most, "{phi}: {least} {most}");
    }
}

#[test]
fn a_drawn_pump_has_a_curve() {
    let spec = WheelSpec::preset(WheelKind::Pump);
    let p = CentrifugalPump::of_wheel(&spec, 2e-4, 150.0).unwrap();
    let [suits, _] = p.volute.unwrap();
    let at = p.at(suits, 150.0, &WATER);
    assert!(at.gained > 0.0 && at.efficiency > 0.5, "{at:?}");
    let fan = WheelSpec::preset(WheelKind::AxialFan);
    assert!(CentrifugalPump::of_wheel(&fan, 2e-4, 150.0).is_none());
}

#[test]
fn a_sized_fan_gives_its_pressure_and_stalls() {
    for (flow, pressure, rpm) in [(1.0, 150.0, 1450.0), (5.0, 300.0, 960.0)] {
        let duty = fan::Duty {
            density: 1.2,
            volume_flow: flow,
            pressure,
            speed: Some(rpm * PI / 30.0),
            diameter: None,
        };
        let choice = fan::Choice::default();
        let own = fan::design(&duty, &choice).unwrap();
        let f = AxialFan::of_sized(&own, choice.blades, choice.clearance);
        let at = f.at(flow, own.speed);
        assert!((1.2 * at.gained / pressure - 1.0).abs() < 0.03, "{at:?}");
        assert!((at.efficiency - own.efficiency).abs() < 0.03, "{at:?}");
        // Similar flows are similar.
        let half = f.at(0.5 * flow, 0.5 * own.speed);
        assert!((half.gained / at.gained - 0.25).abs() < 1e-9);
        let stalls = f.stalls(own.speed);
        assert!((0.6..0.95).contains(&(stalls / flow)), "{stalls} of {flow}");
        let less = f.at(0.5 * stalls, own.speed);
        assert!(less.rough && !at.rough);
        assert!(less.least < 0.7 * less.gained);
        assert!(f.at(1.2 * flow, own.speed).gained < at.gained);
    }
}
