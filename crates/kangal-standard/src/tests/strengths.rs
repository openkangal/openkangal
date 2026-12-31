// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stress areas and tightening against published values.

use crate::catalogue::{data, mass};
use crate::family::Choice;
use crate::strength::class;
use crate::thread::metric;
use crate::tightening::with_friction;

/// The stress areas every table of fasteners gives, mm².
#[test]
fn stress_areas_of_the_coarse_threads() {
    for (name, area) in [
        ("M4", 8.78),
        ("M6", 20.1),
        ("M8", 36.6),
        ("M10", 58.0),
        ("M12", 84.3),
        ("M16", 157.0),
        ("M20", 245.0),
        ("M24", 353.0),
        ("M8x1", 39.2),
    ] {
        let found = metric(name).unwrap().stress_area();
        assert!((found - area).abs() < 0.004 * area, "{name}: {found}");
    }
}

/// Two published tables after ISO 898-1 and ISO 3506-1 each: tensile and
/// yield strength, and the stress of the proof load.
#[test]
fn the_least_strengths_of_the_classes() {
    for (name, diameter, tensile, yielding, proof) in [
        ("4.6", 10.0, 400.0, 240.0, Some(225.0)),
        ("4.8", 10.0, 420.0, 340.0, Some(310.0)),
        ("5.6", 10.0, 500.0, 300.0, Some(280.0)),
        ("5.8", 10.0, 520.0, 420.0, Some(380.0)),
        ("8.8", 16.0, 800.0, 640.0, Some(580.0)),
        ("8.8", 18.0, 830.0, 660.0, Some(600.0)),
        ("10.9", 20.0, 1040.0, 940.0, Some(830.0)),
        ("12.9", 20.0, 1220.0, 1100.0, Some(970.0)),
        ("A2-70", 24.0, 700.0, 450.0, None),
        ("A4-80", 24.0, 800.0, 600.0, None),
    ] {
        let c = class(name, diameter).unwrap();
        assert_eq!((c.tensile, c.yielding, c.proof), (tensile, yielding, proof));
        assert_eq!(c.doubt, "", "{name}");
    }
    assert!(class("A2-70", 30.0).unwrap().doubt.contains("M24"));
    assert!(class("8.8", 42.0).unwrap().doubt.contains("M39"));
    assert!(class("7.7", 10.0).is_none());
}

/// The torque by the short formula of the textbooks,
/// `M = F (0.16 P + 0.58 d2 mu + D mu / 2)`.
#[test]
fn the_torque_agrees_with_the_short_formula() {
    for name in ["M6", "M10", "M16", "M24"] {
        let size = metric(name).unwrap();
        let ring = [1.1 * size.diameter, 1.45 * size.diameter];
        let steel = class("8.8", size.diameter).unwrap();
        for friction in [0.08, 0.12, 0.2] {
            let t = with_friction(&size, &steel, ring, friction);
            let arm = 0.16 * size.pitch
                + 0.58 * size.pitch_diameter() * friction
                + 0.25 * (ring[0] + ring[1]) * friction;
            let short = t.preload * arm / 1000.0;
            assert!((t.torque - short).abs() < 0.01 * short, "{name} {friction}");
        }
    }
}

#[test]
fn a_stronger_class_is_tightened_more_and_a_low_head_less() {
    let of = |family: &str, class: &str| {
        let c = Choice::new(family, "M8").long(30.0).class(class);
        data(&c).unwrap().tightening.unwrap()
    };
    let cap = of("socket_head_screw", "10.9");
    assert!(cap.torque > of("socket_head_screw", "8.8").torque);
    assert!(of("button_head_screw", "10.9").preload < 0.85 * cap.preload);
    // Set screws are pushed, not pulled.
    assert!(data(&Choice::new("set_screw_flat", "M8"))
        .unwrap()
        .tightening
        .is_none());
}

/// Published masses for 1000 pieces, kg.
#[test]
fn masses_of_well_known_parts() {
    for (choice, published) in [
        (Choice::new("plain_washer", "M8"), 1.83),
        (Choice::new("hexagon_nut", "M8"), 5.2),
        (Choice::new("socket_head_screw", "M8").long(30.0), 16.9),
    ] {
        let found = 1000.0 * mass(&choice).unwrap();
        println!("{choice:?}: {found:.2} kg, published {published}");
        assert!((found - published).abs() < 0.06 * published, "{found}");
    }
}
