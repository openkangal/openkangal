// SPDX-License-Identifier: AGPL-3.0-or-later
use super::compressor::Outlet;
use super::*;
use crate::sizing::{axial_turbine, compressor as sizing, radial_turbine};
use crate::spec::{WheelKind, WheelSpec};
use std::f64::consts::PI;

const AIR: Total = Total {
    t: 288.15,
    p: 101_325.0,
};

fn rpm(n: f64) -> f64 {
    n * PI / 30.0
}

/// The compressor of NASA TN D-7487 ("Compressor data" and figure 5 of the
/// report): 72 000 rpm, pressure ratio 6.4 when tested. The gap over its
/// blades is not in the report and taken as 0.25 mm; every second of its 32
/// blades is a splitter, taken to begin at 0.4 of the length.
fn tested() -> Compressor {
    let eye = 0.0813 / 2.0;
    let tip = eye / 0.5614;
    Compressor {
        hub: 0.5313 * eye,
        eye,
        inlet_blade: 49f64.to_radians(),
        inlet_free: 0.9,
        tip,
        width: 0.0051,
        backsweep: 25f64.to_radians(),
        outlet_free: 0.92,
        blades: 16.0,
        acting: 16.0 * 1.6,
        length: 0.72 * tip,
        clearance: 0.00025,
        diffuser: DiffuserShape {
            inlet: 1.14 * tip,
            width: 0.0051,
            throat: Some(0.00071),
            vane_angle: 78f64.to_radians(),
            outlet: Outlet::Area(0.00071 * 2.7),
        },
    }
}

/// Against the measured curves of figures 3 and 4 of the report, read off
/// by eye: speed, pressure ratio at surge, flow at choking, the best
/// efficiency.
#[test]
fn a_tested_compressor_is_found_again() {
    let measured = [
        (1.0, 6.4, 0.70, 0.785),
        (0.9, 4.97, 0.64, 0.815),
        (0.8, 3.75, 0.525, 0.815),
        (0.6, 2.25, 0.33, 0.78),
    ];
    for (part, ratio, choke, best) in measured {
        let map = compressor_map(&tested(), &Gas::AIR, AIR, &[part * rpm(72_000.0)], 12);
        let line = &map[0];
        let (first, last) = (line.points[0], line.points[11]);
        let own = line.points.iter().map(|p| p.efficiency).fold(0.0, f64::max);
        println!(
            "{part}: ratio {:.2} ({ratio}), choke {:.3} ({choke}) by {:?}, efficiency {own:.3} ({best})",
            first.ratio, last.flow, line.choke_by
        );
        assert!((first.ratio / ratio - 1.0).abs() < 0.10);
        assert!((last.flow / choke - 1.0).abs() < 0.08);
        assert!((own - best).abs() < 0.05);
        // The range: 0.86, 0.79, 0.74 and 0.69 of the choking flow or so.
        assert!((0.55..0.95).contains(&(first.flow / last.flow)));
    }
    // The report too finds the wheel choked at full speed and the diffuser
    // below.
    let speeds = [rpm(72_000.0), 0.8 * rpm(72_000.0)];
    let map = compressor_map(&tested(), &Gas::AIR, AIR, &speeds, 5);
    assert_eq!(map[0].choke_by, ChokeBy::Wheel);
    assert_eq!(map[1].choke_by, ChokeBy::Diffuser);
}

fn small() -> (sizing::Compressor, Compressor) {
    let duty = sizing::Duty {
        gas: Gas::AIR,
        inlet: AIR,
        mass_flow: 0.23,
        pressure_ratio: 2.2,
        speed: None,
        diameter: Some(0.066),
    };
    let choice = sizing::Choice::default();
    let made = sizing::design(&duty, &choice).unwrap();
    let shape = Compressor::of_sized(&made, &choice, &duty);
    (made, shape)
}

/// At the point it was sized for a wheel gives what the sizing says.
#[test]
fn a_sized_compressor_keeps_its_point() {
    let (made, shape) = small();
    let p = shape.at(&Gas::AIR, AIR, 0.23, made.speed).unwrap();
    println!("{p:?}, sized {:.3}", made.efficiency);
    assert!((p.ratio - 2.2).abs() < 0.1);
    assert!((p.efficiency - made.efficiency).abs() < 0.03);
}

/// A wheel for much flow at a high speed, as small jet engines have: it
/// passes its own flow, and somewhat more.
#[test]
fn a_fast_wheel_passes_its_own_flow() {
    let duty = sizing::Duty {
        gas: Gas::AIR,
        inlet: AIR,
        mass_flow: 0.398,
        pressure_ratio: 3.0,
        speed: Some(rpm(117_000.0)),
        diameter: None,
    };
    let choice = sizing::Choice::default();
    let made = sizing::design(&duty, &choice).unwrap();
    let shape = Compressor::of_sized(&made, &choice, &duty);
    let p = shape.at(&Gas::AIR, AIR, 0.398, made.speed).unwrap();
    assert!((p.ratio - 3.0).abs() < 0.15, "{p:?}");
    let map = compressor_map(&shape, &Gas::AIR, AIR, &[made.speed], 5);
    assert!(map[0].points[4].flow > 1.02 * 0.398);
}

#[test]
fn a_map_is_ordered() {
    let (made, shape) = small();
    let speeds: Vec<f64> = (3..=10).map(|k| 0.1 * f64::from(k) * made.speed).collect();
    let map = compressor_map(&shape, &Gas::AIR, AIR, &speeds, 9);
    assert!(map.len() >= 7);
    for line in &map {
        let rises = line.points.windows(2).all(|w| w[1].flow > w[0].flow);
        assert!(rises);
        // Surge stands at the peak or right of it.
        assert!(line.points[0].ratio >= line.points[8].ratio);
        let sound = |p: &MapPoint| p.ratio > 1.0 && (0.0..0.95).contains(&p.efficiency);
        assert!(line.points.iter().all(sound));
    }
    let faster = |w: &[CompressorLine]| w[1].points[0].ratio > w[0].points[0].ratio;
    assert!(map.windows(2).all(faster));
}

/// A drawn wheel has a map near that of the same one sized.
#[test]
fn drawn_wheels_have_maps() {
    let wheel = WheelSpec::preset(WheelKind::RadialCompressor);
    let around = WheelSpec::preset(WheelKind::Diffuser);
    for diffuser in [Some(&around), None] {
        let c = Compressor::of_wheel(&wheel, diffuser).unwrap();
        let map = compressor_map(&c, &Gas::AIR, AIR, &[rpm(105_000.0)], 8);
        println!("{:?}", map[0]);
        assert!((1.7..2.7).contains(&map[0].points[0].ratio));
        assert!((0.15..0.32).contains(&map[0].points[7].flow));
        assert_eq!(c.diffuser.throat.is_some(), diffuser.is_some());
    }
    assert!(Compressor::of_wheel(&around, None).is_none());

    let hot = Total {
        t: 1000.0,
        p: 2.1e5,
    };
    for (kind, vanes) in [
        (WheelKind::AxialTurbine, true),
        (WheelKind::AxialTurbine, false),
        (WheelKind::RadialTurbine, false),
    ] {
        let vanes = vanes.then(|| WheelSpec::preset(WheelKind::GuideVanes));
        let t = Turbine::of_wheel(&WheelSpec::preset(kind), vanes.as_ref()).unwrap();
        let map = turbine_map(&t, &Gas::COMBUSTION, hot, &[rpm(105_000.0)], 3.0, 15);
        let last = map[0].points.last().unwrap();
        println!("{kind:?} {last:?}");
        assert!((0.03..0.6).contains(&last.flow));
        assert!((0.4..0.95).contains(&last.efficiency));
    }
    assert!(Turbine::of_wheel(&wheel, None).is_none());
}

const HOT: Total = Total {
    t: 963.0,
    p: 2.16e5,
};

fn axial() -> (axial_turbine::AxialTurbine, Turbine, f64) {
    let speed = rpm(115_675.0);
    let duty = axial_turbine::Duty {
        gas: Gas::COMBUSTION,
        inlet: HOT,
        mass_flow: 0.2235,
        work: 99_000.0,
        speed,
        tip_diameter: Some(0.066),
    };
    let made = axial_turbine::design(&duty, &axial_turbine::Choice::default()).unwrap();
    let shape = Turbine::of_axial(&made, 0.0003, &Gas::COMBUSTION, HOT, 0.2235).unwrap();
    (made, shape, speed)
}

#[test]
fn a_sized_turbine_keeps_its_point() {
    let (made, shape, speed) = axial();
    let gas = Gas::COMBUSTION;
    let c = made.sections[1].outlet.absolute();
    let (_, p, _) = gas.state(made.outlet_total, c).unwrap();
    let e = shape.expansion(&gas, HOT, speed, p);
    println!("{e:?}, sized {:.3}", made.efficiency);
    assert!((e.flow - 0.2235).abs() < 1e-3);
    assert!((e.work / 99_000.0 - 1.0).abs() < 0.03);
    assert!((e.efficiency - made.efficiency).abs() < 0.03);
    // Mass times work is what the gas loses.
    let lost = gas.cp * (HOT.t - e.outlet.t);
    assert!((lost / e.work - 1.0).abs() < 1e-9);

    let duty = radial_turbine::Duty {
        gas,
        inlet: HOT,
        mass_flow: 0.2,
        work: 99_000.0,
        speed: None,
        diameter: Some(0.06),
    };
    let made = radial_turbine::design(&duty, &radial_turbine::Choice::default()).unwrap();
    let shape = Turbine::of_radial(&made, &gas, HOT, 0.2).unwrap();
    let c = made.outlet[1].absolute();
    let (_, p, _) = gas.state(made.outlet_total, c).unwrap();
    let e = shape.expansion(&gas, HOT, made.speed, p);
    println!("{e:?}, sized {:.3}", made.efficiency);
    assert!((e.flow - 0.2).abs() < 1e-3);
    assert!((e.work / 99_000.0 - 1.0).abs() < 0.06);
}

/// The same stage in thin gas, at a fifth of the pressure: a fifth of the
/// Reynolds number, and by Soderberg 1.5 times the losses of the rows.
#[test]
fn thin_gas_loses_more() {
    let (_, shape, speed) = axial();
    let gas = Gas::COMBUSTION;
    let at = |part: f64| {
        let inlet = Total {
            p: part * HOT.p,
            ..HOT
        };
        let e = shape.expansion(&gas, inlet, speed, inlet.p / 1.6);
        // What the rows lose, without the gap over the blades.
        shape.kept / e.efficiency - 1.0
    };
    let more = at(0.2) / at(1.0);
    assert!((more / 5f64.powf(0.25) - 1.0).abs() < 0.05, "{more}");
}

/// The wheel of a turbocharger, wide for its size, drawn as it was sized and
/// fed as its rim needs it: near its point it passes the flow it was made for.
#[test]
fn a_drawn_wide_wheel_passes_its_flow() {
    let duty = radial_turbine::Duty {
        gas: Gas::COMBUSTION,
        inlet: Total { t: 900.0, p: 2e5 },
        mass_flow: 0.156,
        work: 82_360.0,
        speed: Some(rpm(111_420.0)),
        diameter: None,
    };
    let made = radial_turbine::design(&duty, &radial_turbine::Choice::default()).unwrap();
    let mm = 1000.0;
    let preset = WheelSpec::preset(WheelKind::RadialTurbine);
    let drawn = WheelSpec {
        front_hub: made.hub_diameter * mm,
        front_tip: made.outlet_diameter * mm,
        back_tip: made.diameter * mm,
        width: made.width * mm,
        blades: 12,
        front_angles: made.outlet.map(|t| t.relative_angle()),
        thickness: [1.7, 0.85],
        ..preset
    };
    let shape = Turbine::of_wheel(&drawn, None).unwrap();
    let c = made.outlet[1].absolute();
    let (_, p, _) = duty.gas.state(made.outlet_total, c).unwrap();
    let e = shape.expansion(&duty.gas, duty.inlet, made.speed, p);
    println!("{e:?}, sized {:.3}", made.efficiency);
    assert!((e.flow / 0.156 - 1.0).abs() < 0.12, "{}", e.flow);
    assert!((e.work / duty.work - 1.0).abs() < 0.12, "{}", e.work);
}

/// More pressure brings more flow until a row chokes, and none after.
#[test]
fn a_turbine_chokes() {
    let (_, shape, speed) = axial();
    let map = turbine_map(&shape, &Gas::COMBUSTION, HOT, &[speed], 4.0, 30);
    let line = &map[0];
    let choke = line.choke.unwrap();
    let last = line.points.last().unwrap();
    assert!((last.flow / choke - 1.0).abs() < 0.01);
    assert!(line.points[0].flow < 0.95 * choke);
    let falls = |w: &[MapPoint]| w[1].flow < w[0].flow * (1.0 - 1e-6);
    assert!(!line.points.windows(2).any(falls));
}
