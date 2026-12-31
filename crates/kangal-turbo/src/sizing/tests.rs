// SPDX-License-Identifier: AGPL-3.0-or-later
//! The formulas against worked examples of the textbooks they come from.

use super::*;
use std::f64::consts::PI;

fn near(found: f64, printed: f64, part: f64) {
    assert!(
        (found - printed).abs() <= part * printed.abs(),
        "{found} instead of {printed}"
    );
}

const INLET: Total = Total {
    t: 288.15,
    p: 101_325.0,
};

/// Saravanamuttoo, Rogers, Cohen, Gas Turbine Theory, example 4.1: a
/// compressor of 0.5 m at 290 rev/s, 9 kg/s of air at 295 K and 1.1 bar,
/// eye 0.15 to 0.3 m, power input factor 1.04, slip 0.9, efficiency 0.78.
#[test]
fn radial_compressor_of_the_gas_turbine_book() {
    let gas = Gas::AIR;
    let inlet = Total { t: 295.0, p: 1.1e5 };
    let u = PI * 0.5 * 290.0;
    near(u, 455.5, 1e-3);
    let work = 1.04
        * compressor::euler_work(
            &Triangle::default(),
            &Triangle {
                blade_speed: u,
                through: 0.0,
                swirl: 0.9 * u,
            },
        );
    near(work / gas.cp, 193.0, 3e-3);
    near(
        compressor::pressure_ratio(&gas, inlet, work, 0.78),
        4.23,
        5e-3,
    );
    near(9.0 * work, 1.746e6, 3e-3);
    let area = PI * (0.3f64.powi(2) - 0.15f64.powi(2)) / 4.0;
    let c = gas.velocity(inlet, 9.0, area, 0.0).unwrap();
    near(c, 143.0, 5e-3);
    let tip = Triangle {
        blade_speed: PI * 0.3 * 290.0,
        through: c,
        swirl: 0.0,
    };
    // The book measures from the direction of rotation: 27.65 degrees.
    near(90.0 - tip.relative_angle().to_degrees(), 27.65, 6e-3);
}

/// The same book, section 7.2: a turbine stage of 20 kg/s at 1100 K and
/// 4 bar, 145 K drop at 340 m/s, flow coefficient 0.8, 10 degrees of swirl
/// left behind it.
#[test]
fn axial_turbine_of_the_gas_turbine_book() {
    let gas = Gas {
        cp: 1148.0,
        gamma: 1.333,
    };
    let (u, through) = (340.0, 0.8 * 340.0);
    let work = gas.cp * 145.0;
    let out = -through * 10f64.to_radians().tan();
    let inlet = Triangle {
        blade_speed: u,
        through,
        swirl: work / u + out,
    };
    let outlet = Triangle {
        swirl: out,
        ..inlet
    };
    // The book's loading is twice the work over the square of the speed.
    near(2.0 * work / (u * u), 2.88, 2e-3);
    near(axial_turbine::reaction(&inlet, &outlet), 0.421, 3e-3);
    near(inlet.flow_angle().to_degrees(), 58.38, 2e-3);
    near(-inlet.relative_angle().to_degrees(), 20.49, 6e-3);
    near(outlet.relative_angle().to_degrees(), 54.96, 2e-3);
    near(inlet.absolute(), 519.0, 2e-3);
}

/// Dixon, Hall, chapter 8, first example: a radial turbine wheel of
/// 237.6 mm at 38 140 rpm, 72 degrees of flow angle at the rim, the work
/// of radial blades without swirl at the outlet.
#[test]
fn radial_turbine_of_the_turbomachinery_book() {
    let u = PI * 0.2376 * 38_140.0 / 60.0;
    near(u, 474.5, 1e-3);
    let rim = Triangle {
        blade_speed: u,
        through: u / 72f64.to_radians().tan(),
        swirl: u,
    };
    near(rim.relative(), 154.17, 2e-3);
    near(rim.absolute(), 498.9, 2e-3);
}

/// The turbine of a small turbocharger passes more than an outlet of 0.7 of
/// its rim lets through: the outlet grows, the nozzles turn the gas less, and
/// the wheel grows until neither is too wide. With still more flow the
/// outlet grows further; three times the flow chokes even then.
#[test]
fn a_small_turbine_makes_room() {
    let gas = Gas::COMBUSTION;
    let wheel = |mass_flow: f64| {
        let duty = radial_turbine::Duty {
            gas,
            inlet: Total { t: 900.0, p: 2e5 },
            mass_flow,
            work: 89_700.0,
            speed: Some(116_450.0 * PI / 30.0),
            diameter: None,
        };
        radial_turbine::design(&duty, &Default::default())
    };
    let t = wheel(0.156).unwrap();
    println!("{t:#?}");
    let share = |t: &radial_turbine::RadialTurbine| t.outlet_diameter / t.diameter;
    assert!((0.74..=0.75).contains(&share(&t)), "{}", share(&t));
    assert!((0.13..0.16).contains(&(t.width / t.diameter)));
    assert_eq!(t.warnings, []);
    // The gas meets the blades within the range they take without loss, and
    // does the work asked for.
    let met = t.inlet.relative_angle().to_degrees();
    assert!((15.0..36.0).contains(&met), "{met}");
    near(t.inlet.blade_speed * t.inlet.swirl, 89_700.0, 1e-9);
    let more = wheel(0.21).unwrap();
    println!("{more:#?}");
    assert!((0.75..0.85).contains(&share(&more)), "{}", share(&more));
    assert!(more.warnings.iter().all(|w| w.limit == Limit::Eye));
    // The outlet carries the flow.
    let through = t.outlet[1].through;
    let (_, _, rho) = gas.state(t.outlet_total, through).unwrap();
    let area = PI / 4.0 * (t.outlet_diameter.powi(2) - t.hub_diameter.powi(2)) * 0.92;
    near(rho * through * area, 0.156, 1e-6);
    // Less flow keeps the outlet of the best efficiency.
    let small = wheel(0.08).unwrap();
    assert!(small.outlet_diameter / small.diameter < 0.7 + 1e-9);
    assert_eq!(wheel(0.468).unwrap_err(), SizingError::Choked);
}

/// Slip of 20 radial blades after Wiesner, and that of leaning ones.
#[test]
fn slip_after_wiesner() {
    near(slip_factor(20.0, 0.0), 1.0 - 20f64.powf(-0.7), 1e-12);
    assert!(slip_factor(20.0, 0.7) > slip_factor(20.0, 0.0));
    // Six blades 65° back: limit 0.562839.
    let back = 65f64.to_radians();
    near(slip_behind(6.0, back, 0.5), 0.814_532, 1e-6);
    near(slip_behind(6.0, back, 0.6), 0.814_032, 1e-6);
}

/// The wheel of a micro turbojet: 0.23 kg/s, ratio 2.2, 66 mm.
#[test]
fn compressor_of_a_micro_turbojet() {
    let c = compressor::design(
        &compressor::Duty {
            gas: Gas::AIR,
            inlet: INLET,
            mass_flow: 0.23,
            pressure_ratio: 2.2,
            speed: None,
            diameter: Some(0.066),
        },
        &compressor::Choice {
            hub_diameter: Some(0.013),
            ..Default::default()
        },
    )
    .unwrap();
    println!("{c:#?}");
    // What small engines of this size have.
    assert!((0.68..0.84).contains(&c.efficiency), "{}", c.efficiency);
    let rpm = c.speed * 30.0 / PI;
    assert!((95_000.0..125_000.0).contains(&rpm), "{rpm}");
    assert!((0.040..0.052).contains(&c.eye_diameter));
    assert!((0.0030..0.009).contains(&c.width), "{}", c.width);
    // The sizes carry the flow asked for.
    let (_, _, rho) = Gas::AIR.state(INLET, c.inlet[1].through).unwrap();
    let area = PI / 4.0 * (c.eye_diameter.powi(2) - c.hub_diameter.powi(2)) * 0.92;
    near(rho * c.inlet[1].through * area, 0.23, 1e-6);
    // And the ideal work over the real one is the efficiency.
    near(
        compressor::pressure_ratio(&Gas::AIR, INLET, c.work, c.efficiency),
        2.2,
        1e-6,
    );
}

#[test]
fn the_engine_joins_its_stages() {
    let duty = jet::Duty {
        ambient: INLET,
        mass_flow: 0.23,
        pressure_ratio: 2.2,
        turbine_inlet: 1000.0,
        diameter: 0.066,
        turbine_diameter: 0.066,
    };
    let e = jet::design(
        &duty,
        &jet::Parts::default(),
        &compressor::Choice::default(),
        &axial_turbine::Choice::default(),
    )
    .unwrap();
    println!("{:#?} {:#?}", e.cycle, e.turbine);
    // The turbine drives the compressor and its bearings.
    let flow = 0.23 * (1.0 + e.cycle.fuel_ratio);
    near(e.turbine.power * 0.97, e.compressor.power, 0.01);
    near(e.cycle.turbine_work * flow, e.turbine.power, 1e-9);
    assert!((60.0..110.0).contains(&e.cycle.thrust));
    assert!((0.03..0.055).contains(&e.nozzle_diameter));
    // Every radius does the same work.
    for s in &e.turbine.sections {
        near(
            s.inlet.blade_speed * (s.inlet.swirl - s.outlet.swirl),
            e.cycle.turbine_work,
            1e-9,
        );
    }
}

/// An ideal cycle has a closed form: without losses the jet carries what
/// the temperatures leave.
#[test]
fn an_ideal_cycle() {
    let duty = jet::Duty {
        ambient: INLET,
        mass_flow: 1.0,
        pressure_ratio: 1.8,
        turbine_inlet: 900.0,
        diameter: 0.1,
        turbine_diameter: 0.1,
    };
    let parts = jet::Parts {
        mechanical: 1.0,
        combustion: 1.0,
        combustor_pressure: 0.0,
        nozzle: 1.0,
        fuel: 1e15,
    };
    let c = jet::cycle(&duty, &parts, 1.0, 1.0).unwrap();
    // Ideal expansion from the turbine inlet to the ambient pressure.
    let hot = Gas::COMBUSTION;
    let all = hot.cp * 900.0 * (1.0 - 1.8f64.powf(-hot.exponent()));
    near(0.5 * c.jet_speed.powi(2), all - c.compressor_work, 1e-6);
    near(c.thrust, c.jet_speed, 1e-6);
}

#[test]
fn a_fan_of_nine_blades() {
    let f = fan::design(
        &fan::Duty {
            density: 1.2,
            volume_flow: 0.35,
            pressure: 180.0,
            speed: Some(3000.0 * PI / 30.0),
            diameter: Some(0.2),
        },
        &fan::Choice::default(),
    )
    .unwrap();
    println!("{f:#?}");
    assert!((0.6..0.93).contains(&f.efficiency));
    // Free vortex: twisted more at the hub, the same work everywhere.
    let work = |s: &fan::Section| s.inlet.blade_speed * s.outlet.swirl;
    near(work(&f.sections[0]), work(&f.sections[2]), 1e-9);
    near(work(&f.sections[1]) * 1.2 * f.efficiency, 180.0, 1e-6);
    assert!(f.sections[2].blade_outlet > f.sections[0].blade_outlet);
}

/// Gülich's coefficients for a pump of 50 l/s, 32 m, 1450 rpm: an impeller
/// of about 330 mm (his chart: head coefficient near 1 at nq 24).
#[test]
fn a_pump_wheel() {
    let duty = pump::Duty {
        density: 998.0,
        volume_flow: 0.05,
        head: 32.0,
        speed: 1450.0 * PI / 30.0,
        suction_head: None,
    };
    let p = pump::design(&duty, &pump::Choice::default()).unwrap();
    println!("{p:#?}");
    near(p.specific_speed, 24.1, 5e-3);
    let head = 2.0 * GRAVITY * 32.0 / p.outlet.blade_speed.powi(2);
    assert!((0.85..1.15).contains(&head), "{head}");
    near(
        pump::euler_head(&p.outlet) * p.efficiency.sqrt(),
        32.0,
        1e-6,
    );
    assert!((0.72..0.88).contains(&p.efficiency));
    let short = pump::design(
        &pump::Duty {
            suction_head: Some(1.0),
            ..duty
        },
        &pump::Choice::default(),
    )
    .unwrap();
    assert!(short.warnings.iter().any(|w| w.limit == Limit::Cavitation));
}

#[test]
fn bad_inputs_are_named() {
    let duty = pump::Duty {
        density: 998.0,
        volume_flow: 0.0,
        head: 30.0,
        speed: 150.0,
        suction_head: None,
    };
    assert_eq!(
        pump::design(&duty, &pump::Choice::default()),
        Err(SizingError::BadInput("flow"))
    );
}

/// The duty a turbine gets from its compressor is that of the engine
/// designed as a whole.
#[test]
fn a_turbine_drives_its_compressor() {
    use crate::duty::{size, Duty};
    use crate::spec::{WheelKind, WheelSpec};
    let wheel = WheelSpec::preset(WheelKind::RadialCompressor);
    let compressor = Duty::preset(wheel.kind);
    let turbine = Duty::preset(WheelKind::AxialTurbine);
    let duty = turbine.driving(&compressor, &wheel).unwrap();
    // 0.23 kg/s at a ratio of 2.2: about 24 kW and a little fuel.
    assert!((18.0..30.0).contains(&duty.rise), "{duty:?}");
    assert!(duty.flow > 0.23 && duty.flow < 0.24, "{duty:?}");
    near(duty.pressure, 1.01325 * 2.2 * 0.94, 1e-9);
    assert_eq!(duty.diameter, turbine.diameter);
    let rotor = size(&duty, &WheelSpec::preset(WheelKind::AxialTurbine)).unwrap();
    assert!((60.0..72.0).contains(&rotor.spec.back_tip));
    // Gas colder than what the compressor delivers drives nothing.
    let cold = Duty {
        temperature: 350.0,
        ..turbine
    };
    assert!(cold.driving(&compressor, &wheel).is_err());
}
