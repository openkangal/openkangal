// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::body::Failure;
use crate::build::Build;
use crate::doc::Document;
use kangal_kernel::measure::solid_properties;
use std::f64::consts::PI;

fn work(data: &Hose) -> Result<Worked, Failure> {
    worked(&Document::new(), &Build::default(), data, None, None)
}

fn near(got: f64, wanted: f64, by: f64) {
    assert!((got - wanted).abs() <= by, "{got} for {wanted}");
}

/// 500 between couplings that look down, 260 apart and then 200, once 100
/// higher.
fn hose() -> Hose {
    let end = |x| Coupling {
        at: [x, 0.0, 0.0],
        along: Some([0.0, 0.0, -1.0]),
        up: Some([0.0, 1.0, 0.0]),
        ..Coupling::default()
    };
    let place = |at| HosePlace {
        at,
        ..HosePlace::default()
    };
    Hose {
        ends: [end(0.0), end(260.0)],
        places: vec![place([200.0, 0.0, 0.0]), place([200.0, 0.0, 100.0])],
        straight: Some(0.0),
        ..Hose::default()
    }
}

#[test]
fn a_hose_keeps_its_length_in_every_place() {
    let mut data = hose();
    let w = work(&data).unwrap();
    for (laid, radius) in w.laid.iter().zip([110.645, 84.730, 88.314]) {
        near(laid.least.0, radius, 2e-3);
        near(laid.line.length(), 500.0, 1e-6);
        // It moves in its own plane.
        near(laid.twisted.unwrap(), 0.0, 1e-9);
    }
    assert!(w.findings.is_empty());
    data.least = 85.0;
    let w = work(&data).unwrap();
    assert_eq!(w.findings.len(), 1);
    assert_eq!(
        (w.findings[0].key, w.findings[0].place),
        ("warn_hose_bend", 1)
    );
}

#[test]
fn a_coupling_that_turns_twists_it() {
    let mut data = hose();
    // The mark of the second coupling turned by 30 degrees about its axis.
    data.places[0].up = Some([0.5, 0.75f64.sqrt(), 0.0]);
    data.twist = 20f64.to_radians();
    let w = work(&data).unwrap();
    near(w.laid[1].twisted.unwrap().abs(), PI / 6.0, 1e-9);
    assert_eq!(w.findings[0].key, "warn_hose_twist");
    data.places[0].up = Some([0.0, 0.0, 1.0]);
    assert_eq!(work(&data).unwrap_err().key, "err_hose_mark");
    data.ends[0].up = None;
    assert_eq!(work(&data).unwrap().laid[1].twisted, None);
}

#[test]
fn a_hose_is_a_tube_of_its_length() {
    let mut data = hose();
    data.straight = None;
    let w = work(&data).unwrap();
    near(w.laid[0].line.length(), 460.0, 1e-6);
    let body = made(&data, &w, None).unwrap();
    assert_eq!(body.solid.faces.len(), body.faces.len());
    let volume = solid_properties(&body.solid).unwrap().volume;
    let ring = PI / 4.0 * (400.0 - 144.0);
    near(volume / (ring * 500.0), 1.0, 2e-3);
    data.outer = 200.0;
    data.straight = Some(0.0);
    let w = work(&data).unwrap();
    data.shown = 1;
    assert_eq!(made(&data, &w, None).unwrap_err().key, "err_hose_folded");
}

#[test]
fn what_cannot_be_is_refused() {
    let mut data = hose();
    data.places[1].at = [600.0, 0.0, 0.0];
    assert_eq!(work(&data).unwrap_err().key, "err_hose_short");
    data.places[1].at = [480.0, 0.0, 0.0];
    let w = work(&data).unwrap();
    assert_eq!(w.findings[0].key, "warn_hose_tight");
    // 5 % shorter under pressure it does not reach any more.
    data.change = -0.05;
    assert_eq!(work(&data).unwrap_err().key, "err_hose_short");
    data = hose();
    data.mass = 300.0;
    assert_eq!(work(&data).unwrap_err().key, "err_hose_stiffness");
    data.stiffness = 5e4;
    assert!(work(&data).is_ok());
    data.shown = 3;
    assert_eq!(work(&data).unwrap_err().key, "err_hose_shown");
}

#[test]
fn the_file_keeps_all() {
    let mut data = hose();
    data.change = -0.02;
    data.shown = 2;
    let text = serde_json::to_string(&data).unwrap();
    assert_eq!(serde_json::from_str::<Hose>(&text).unwrap(), data);
}
