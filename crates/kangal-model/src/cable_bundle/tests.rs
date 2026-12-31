// SPDX-License-Identifier: AGPL-3.0-or-later

use super::solid::chains;
use super::*;
use crate::body::Failure;
use crate::build::Build;
use crate::doc::Document;
use kangal_kernel::measure::solid_properties;
use std::f64::consts::PI;

fn work(data: &CableBundle) -> Result<Worked, Failure> {
    worked(&Document::new(), &Build::default(), data, None, None)
}

fn volume(data: &CableBundle) -> f64 {
    let body = made(&Document::new(), data, &work(data).unwrap(), None).unwrap();
    assert!(body.solid.faces.len() == body.faces.len());
    solid_properties(&body.solid).unwrap().volume
}

fn bundle(points: &[[f64; 3]], runs: &[(&str, &str)]) -> CableBundle {
    let mut out = CableBundle::default();
    for p in points {
        out.add_point().at = *p;
    }
    for (a, b) in runs {
        out.add_run(a, b).diameter = Some(10.0);
    }
    out
}

fn wire(name: &str, from: &str, to: &str, diameter: f64) -> BundleWire {
    BundleWire {
        name: name.into(),
        from: from.into(),
        to: to.into(),
        diameter,
        ..BundleWire::default()
    }
}

fn near(got: f64, wanted: f64, by: f64) {
    assert!((got - wanted).abs() <= by, "{got} for {wanted}");
}

/// A 300 before C, B 120 aside of it, D 200 behind it; E and F at D.
fn tree() -> CableBundle {
    let points = [
        [0.0; 3],
        [300.0, 120.0, 0.0],
        [300.0, 0.0, 0.0],
        [500.0, 0.0, 0.0],
        [500.0, 150.0, 0.0],
        [500.0, -80.0, 0.0],
    ];
    let runs = [("A", "C"), ("C", "B"), ("C", "D"), ("D", "E"), ("D", "F")];
    let mut data = bundle(&points, &runs);
    data.runs.iter_mut().for_each(|r| r.diameter = None);
    data.wires = vec![
        wire("w1", "A", "B", 1.0),
        wire("w2", "A", "E", 1.0),
        wire("w3", "A", "F", 2.0),
        wire("w4", "B", "F", 1.5),
    ];
    data
}

#[test]
fn a_tree_of_straight_runs_by_hand() {
    let data = tree();
    let w = work(&data).unwrap();
    let cut: Vec<f64> = w.wires.iter().map(|w| w.cut).collect();
    assert_eq!(cut, [480.0, 710.0, 640.0, 460.0]);
    let thick = [3.0619, 2.5, 3.5, 1.0, 3.5];
    for (run, wanted) in w.runs.iter().zip(thick) {
        near(run.diameter, wanted, 1e-4);
        assert!(run.least.0 > 1e9);
    }
    assert!(w.findings.is_empty(), "{:?}", w.findings);
    let table = lengths(&data, &w);
    assert!(table.contains("w3,A,F,,2,A C D F,580.0,640.0"), "{table}");
    assert!(flat(&data, &w, 0).unwrap().contains("300 mm, D 3.1"));
}

/// Two runs in one line are one bar.
#[test]
fn a_straight_bundle_through_a_point_is_one_cylinder() {
    let points = [[0.0; 3], [100.0, 0.0, 0.0], [250.0, 0.0, 0.0]];
    let data = bundle(&points, &[("A", "B"), ("C", "B")]);
    let w = work(&data).unwrap();
    assert_eq!(chains(&w), [vec![(0, false), (1, true)]]);
    near(volume(&data), 25.0 * PI * 250.0, 1e-3);
}

#[test]
fn a_ring_is_cut_in_two() {
    let points = [
        [0.0; 3],
        [100.0, 0.0, 0.0],
        [100.0, 100.0, 0.0],
        [0.0, 100.0, 0.0],
    ];
    let runs = [("A", "B"), ("B", "C"), ("C", "D"), ("D", "A")];
    let w = work(&bundle(&points, &runs)).unwrap();
    let chains = chains(&w);
    assert_eq!(chains.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2]);
    // Every point is passed along the line between its neighbours.
    let d = w.runs[0].along[1].unwrap();
    near(
        d.distance(glam::DVec3::new(1.0, 1.0, 0.0).normalize()),
        0.0,
        1e-12,
    );
}

/// Parallel plugs 200 apart with 400 between them, 20 straight on at each.
#[test]
fn a_u_of_a_given_length_keeps_it() {
    let mut data = bundle(&[[0.0; 3], [200.0, 0.0, 0.0]], &[("A", "B")]);
    for p in &mut data.points {
        p.along = Some([0.0, 0.0, -1.0]);
        p.straight = 20.0;
    }
    data.runs[0].form = RunForm::Length(440.0);
    let w = work(&data).unwrap();
    let run = &w.runs[0];
    near(run.line.length(), 400.0, 1e-6);
    near(run.least.0, 84.2335, 0.17);
    near(run.length, 440.0, 1e-9);
    // Bent tighter than ten times its thickness.
    assert_eq!(w.findings[0].key, "warn_cable_bend");
    data.least_bend = 8.0;
    assert!(work(&data).unwrap().findings.is_empty());
    // The area times the length: the curve through the points is a little
    // longer than the pieces.
    near(volume(&data) / (25.0 * PI * 440.0), 1.0, 2e-3);
    data.runs[0].form = RunForm::Length(230.0);
    assert_eq!(work(&data).unwrap_err().key, "err_cable_short");
    data.runs[0].form = RunForm::Length(440.0);
    data.runs[0].diameter = Some(190.0);
    let folded = made(&Document::new(), &data, &work(&data).unwrap(), None);
    assert_eq!(folded.unwrap_err().key, "err_cable_folded");
}

/// Tape 19 wide, 0.5 thick, half over, on 300 of 12: 31.579 turns, 1275.87.
#[test]
fn tape_is_counted_and_makes_a_run_thicker() {
    let mut data = bundle(&[[0.0; 3], [300.0, 0.0, 0.0]], &[("A", "B")]);
    data.runs[0].diameter = Some(12.0);
    assert_eq!(work(&data).unwrap().tape(), None);
    data.tape = Some(BundleTape {
        thickness: 0.5,
        ..BundleTape::default()
    });
    let w = work(&data).unwrap();
    near(w.tape().unwrap(), 1275.87, 0.01);
    // Two layers all round.
    near(w.runs[0].diameter, 14.0, 1e-12);
    assert!(lengths(&data, &w).contains("A - B,14.00,300.0,straight,0,31.6,1276"));
    data.tape = Some(BundleTape {
        overlap: 1.0,
        ..BundleTape::default()
    });
    assert_eq!(work(&data).unwrap_err().key, "err_cable_tape");
}

#[test]
fn what_is_wrong_is_named() {
    let mut data = tree();
    data.runs[2].not = vec!["power".into()];
    data.wires[2].group = "power".into();
    data.add_point();
    let w = work(&data).unwrap();
    let keys: Vec<&str> = w.findings.iter().map(|f| f.key).collect();
    assert_eq!(keys, ["warn_cable_no_way", "warn_cable_loose_point"]);
    assert_eq!(w.wires[2].way, None);
    data.runs[0].diameter = Some(1.0);
    let full = work(&data).unwrap();
    assert!(full.findings.iter().any(|f| f.key == "warn_cable_full"));
    data.wires[0].to = "Z".into();
    assert_eq!(work(&data).unwrap_err().key, "err_cable_no_point");
    data.wires.clear();
    assert_eq!(work(&data).unwrap_err().key, "err_cable_no_thickness");
}

#[test]
fn the_mass_lies_in_the_middle_of_a_straight_wire() {
    let mut data = bundle(&[[0.0; 3], [1000.0, 0.0, 0.0]], &[("A", "B")]);
    data.wires = vec![wire("w", "A", "B", 2.0)];
    assert_eq!(work(&data).unwrap().mass, None);
    data.wires[0].mass = 20.0;
    let (mass, at) = work(&data).unwrap().mass.unwrap();
    near(mass, 0.020, 1e-12);
    near(at.x, 500.0, 1e-9);
}

#[test]
fn names_follow_a_point_and_the_file_keeps_all() {
    let mut data = tree();
    data.rename(2, "Clip");
    assert_eq!(data.runs[1].from, "Clip");
    assert!(work(&data).is_ok());
    data.runs[0].form = RunForm::Slack(0.01);
    data.points[0].along = Some([1.0, 0.0, 0.0]);
    let text = serde_json::to_string(&data).unwrap();
    assert_eq!(serde_json::from_str::<CableBundle>(&text).unwrap(), data);
}
