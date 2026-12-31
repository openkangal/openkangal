// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks against values known beforehand.

use super::*;
use crate::duty::{size, Duty};
use crate::spec::{WheelKind, WheelSpec};
use std::f64::consts::PI;

fn close(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() < part * b.abs(), "{a} {b}");
}

/// Plain radial plates between two cylinders.
fn plates() -> WheelSpec {
    WheelSpec {
        front_angles: [0.0; 3],
        back_angles: [0.0; 3],
        thickness: [1.0; 2],
        edges: [1.0; 2],
        blades: 20,
        ..WheelSpec::preset(WheelKind::AxialTurbine)
    }
}

/// The ring less the plates; in the throat the straight way from a point on
/// one plate to that as far out on the next, as the arc of the ring hardly
/// bends between them.
#[test]
fn radial_plates_have_the_areas_of_their_sectors() {
    let spec = plates();
    let wheel = spec.wheel().unwrap();
    let [a, b] = [spec.front_hub, spec.front_tip].map(|d| d / 2.0);
    let ring = PI * (b * b - a * a) - 20.0 * (b - a);
    let half_way = areas(&wheel)[STATIONS / 2][1];
    println!("ring {ring:.1} mm2, found {half_way:.1}");
    close(half_way, ring, 1e-6);
    let t = throat(&wheel).unwrap();
    // The plates are 1 mm thick, the middles of two an angle of 2π/20 apart.
    let across = |r: f64| 2.0 * r.hypot(0.5) * (PI / 20.0 - (0.5 / r).atan()).sin();
    let step = (b - a) / 1000.0;
    let radii = (0..1000).map(|k| a + step * (f64::from(k) + 0.5));
    let sectors = 20.0 * step * radii.map(across).sum::<f64>();
    println!("throat {:.1} mm2, by hand {sectors:.1}", t.area);
    close(t.area, sectors, 1e-5);
    close(t.area, ring, 5e-3);
}

/// Radial blades at a rim carry `r c_u = ω r²`: the two sides differ by
/// `4π ω r / Z` where the path runs straight outwards.
#[test]
fn radial_blades_are_loaded_by_the_rotation() {
    let spec = WheelSpec {
        front_angles: [0.0; 3],
        back_angles: [0.0; 3],
        ..WheelSpec::preset(WheelKind::Pump)
    };
    let duty = Duty::preset(WheelKind::Pump);
    let stream = Stream::of(&duty, &spec).unwrap();
    let found = speeds(&spec.wheel().unwrap(), &stream, false).unwrap();
    let k = STATIONS - 1;
    let difference = found.suction[k][1] - found.pressure[k][1];
    let wheel = spec.wheel().unwrap();
    let (at, next) = (
        local(&wheel, 1.0 - 1.0 / 40.0, 0.5),
        local(&wheel, 1.0, 0.5),
    );
    let slope = (next.r - at.r) / (at.along / 40.0);
    let omega = duty.speed * PI / 30.0;
    let wanted = 2.0 * TAU / 6.0 * omega * at.r / 1000.0 * slope;
    println!("sides differ by {difference:.2} m/s, by hand {wanted:.2}");
    close(difference, wanted, 0.03);
}

/// The mean speed carries the flow: density times area times speed.
#[test]
fn a_pump_and_a_fan_pass_their_flow() {
    for kind in [WheelKind::Pump, WheelKind::AxialFan] {
        let duty = Duty::preset(kind);
        let spec = size(&duty, &WheelSpec::preset(kind)).unwrap().spec;
        let wheel = spec.wheel().unwrap();
        let stream = Stream::of(&duty, &spec).unwrap();
        let v = speeds(&wheel, &stream, false).unwrap();
        for (a, w) in areas(&wheel).iter().zip(&v.mean) {
            close(a[1] * 1e-6 * w[1], duty.flow / 3600.0, 1e-9);
        }
        println!(
            "{kind:?}: slowing {:.2}, peak {:.2}, incidence {:?}",
            v.slowing,
            v.peak,
            v.incidence.unwrap().map(f64::to_degrees)
        );
        assert!((0.3..1.2).contains(&v.slowing) && v.peak >= 1.0);
        assert_eq!(v.choking, None);
        // Sized for this flow: the blades meet it within some degrees.
        let off = v.incidence.unwrap().map(|i| i.to_degrees().abs());
        assert!(off.iter().all(|i| *i < 12.0), "{off:?}");
    }
}

/// The direction the wheel turns does not change what the flow meets.
#[test]
fn a_mirrored_wheel_has_the_same_speeds() {
    let duty = Duty::preset(WheelKind::RadialCompressor);
    let spec = WheelSpec::preset(WheelKind::RadialCompressor);
    let spec = size(&duty, &spec).unwrap().spec;
    let turned = WheelSpec {
        clockwise: true,
        ..spec.clone()
    };
    let of = |s: &WheelSpec| {
        let stream = Stream::of(&duty, s).unwrap();
        speeds(&s.wheel().unwrap(), &stream, s.clockwise).unwrap()
    };
    let (a, b) = (of(&spec), of(&turned));
    println!("slowing {:.2}, choking {:?}", a.slowing, a.choking);
    close(a.peak, b.peak, 1e-6);
    close(a.slowing, b.slowing, 1e-6);
    let choking = a.choking.unwrap();
    assert!((0.4..1.0).contains(&choking));
}

/// Every kind has its speeds at the duty it was sized for.
#[test]
fn every_kind_is_checked() {
    for kind in WheelKind::ALL {
        let duty = Duty::preset(kind);
        let spec = size(&duty, &WheelSpec::preset(kind)).unwrap().spec;
        let stream = Stream::of(&duty, &spec).unwrap();
        let v = speeds(&spec.wheel().unwrap(), &stream, spec.clockwise).unwrap();
        println!("{kind:?}: {:.2} {:.2} {:?}", v.slowing, v.peak, v.choking);
        assert!(v.mean.iter().all(|p| p[1].is_finite() && p[1] > 0.0));
    }
}
