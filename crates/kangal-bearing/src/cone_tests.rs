// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cone rollers and tilted rings, by hand and by their own slopes.

use crate::*;

fn near(got: f64, want: f64, within: f64) {
    assert!((got / want - 1.0).abs() < within, "{got} for {want}");
}

/// Sixteen cone rollers whose races push at 12 and 15 degrees and whose rib
/// stands at 10.
fn cones() -> Rolling {
    Rolling {
        kind: Kind::Cones {
            length: 15.0,
            angles: [12f64.to_radians(), 15f64.to_radians()],
            rib: 10f64.to_radians(),
        },
        diameter: 10.0,
        circle: 70.0,
        count: 16,
        clearance: 0.0,
        crown: 0.0,
        element: STEEL,
        rings: STEEL,
    }
}

/// 1000 N on the outer race of each: 996.802 N on the inner one and 52.368 N on
/// the rib, by the balance of three forces.
#[test]
fn a_cone_roller_leans_on_its_rib() {
    let axial = 16.0 * 1000.0 * 15f64.to_radians().sin();
    let work = Working {
        axial,
        ..Working::default()
    };
    let s = cones().at(&work, 0.0).unwrap();
    for e in &s.elements {
        near(e.forces[1], 1000.0, 1e-5);
        near(e.forces[0], 996.802, 1e-5);
        near(e.rib, 52.368, 1e-4);
    }
    near(s.axial, axial, 1e-6);
    // At speed the outer race holds what is thrown as well.
    let fast = cones().at(&work, 1000.0).unwrap();
    assert!(fast.elements[0].forces[1] > fast.elements[0].forces[0]);
    near(fast.axial, axial, 1e-6);
}

/// The stiffness is how the load grows with the way, with crowned rollers and a
/// tilted ring too.
#[test]
fn the_stiffness_is_the_slope_of_the_load() {
    let b = Rolling {
        crown: 0.003,
        ..cones()
    };
    let at = |radial: f64| {
        let work = Working {
            radial,
            axial: 6000.0,
            tilt: 5e-4,
            fixed: true,
            ..Working::default()
        };
        b.at(&work, 500.0).unwrap()
    };
    let (less, now, more) = (at(3990.0), at(4000.0), at(4010.0));
    // Held along the axis at slightly other places: near is enough.
    let slope = 20.0 / (more.moved[1] - less.moved[1]);
    near(now.answer.stiffness[0][0], slope, 0.03);
    assert!(now.moment > 0.0);
}

/// A tilted ring loads one end of the rollers, and they tire sooner.
#[test]
fn a_tilted_ring_shortens_the_life() {
    let life = |tilt: f64, crown: f64| {
        let b = Rolling { crown, ..cones() };
        let work = Working {
            radial: 5000.0,
            axial: 3000.0,
            tilt,
            ..Working::default()
        };
        let s = b.at(&work, 300.0).unwrap();
        b.life(&s, None).unwrap().turns
    };
    let (even, tilted) = (life(0.0, 0.0), life(2e-3, 0.0));
    assert!(tilted < 0.9 * even, "{tilted} of {even}");
    assert!(life(2e-3, 0.006) > tilted);
}

#[test]
fn cones_that_cannot_be_are_refused() {
    let turned = Rolling {
        kind: Kind::Cones {
            length: 15.0,
            angles: [0.3, 0.2],
            rib: 0.1,
        },
        ..cones()
    };
    let work = Working {
        axial: 1000.0,
        ..Working::default()
    };
    assert!(turned.at(&work, 0.0).is_err());
    // Without a push along the axis nothing holds them.
    assert!(cones().at(&Working::default(), 0.0).is_err());
}
