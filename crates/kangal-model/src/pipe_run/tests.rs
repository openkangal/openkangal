// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::body::Failure;
use crate::build::Build;
use crate::doc::Document;
use kangal_kernel::measure::solid_properties;
use std::f64::consts::PI;

fn work(data: &PipeRun) -> Result<Worked, Failure> {
    worked(&Document::new(), &Build::default(), data, None, None)
}

fn volume(data: &PipeRun) -> f64 {
    let (doc, built) = (Document::new(), Build::default());
    let body = made(&doc, &built, data, &work(data).unwrap(), None).unwrap();
    assert_eq!(body.solid.faces.len(), body.faces.len());
    solid_properties(&body.solid).unwrap().volume
}

fn near(got: f64, wanted: f64, by: f64) {
    assert!((got - wanted).abs() <= by, "{got} for {wanted}");
}

/// Invented sizes: a pipe 50 by 3 with elbows of 76.
fn size(name: &str) -> PipeSize {
    PipeSize {
        name: name.into(),
        outer: 50.0,
        wall: 3.0,
        long: 76.0,
        flange: 50.0,
        flange_diameter: 140.0,
        flange_thickness: 16.0,
        gasket: 3.0,
        bolts: "4 M16".into(),
        ..PipeSize::default()
    }
}

fn run() -> PipeRun {
    let at = [
        [0.0, 0.0, 0.0],
        [1000.0, 0.0, 0.0],
        [1000.0, 600.0, 0.0],
        [1000.0, 600.0, 800.0],
    ];
    PipeRun {
        points: at.map(|at| PipePoint { at, place: None }).to_vec(),
        class: vec![size("50")],
        ..PipeRun::default()
    }
}

#[test]
fn the_list_of_parts_is_the_walk() {
    let mut data = run();
    data.flanged = [true, false];
    let w = work(&data).unwrap();
    assert!(w.findings.is_empty(), "{:?}", w.findings);
    let list = parts(&data, &w);
    for row in [
        "Pipe,50,,872.0,1",
        "Pipe,50,,444.0,1",
        "Pipe,50,,722.0,1",
        "Long elbow 90\u{b0},50,,,2",
        "Flange,50,,,1",
        "Bolt set: 4 M16,50,,,1",
        "Weld,50,,,5",
        "Along its middle mm,2334.8",
        "1,872.0 722.0 444.0,3956.0",
    ] {
        assert!(list.lines().any(|l| l == row), "{row}\n{list}");
    }
}

#[test]
fn a_run_weighs_what_its_middle_line_says() {
    let mut data = run();
    let ring = PI / 4.0 * (50.0 * 50.0 - 44.0 * 44.0);
    near(volume(&data) / (ring * 2334.7610), 1.0, 1e-6);
    // Bent it is the same solid.
    data.corners = PipeCorners::Bent(76.0);
    near(volume(&data) / (ring * 2334.7610), 1.0, 1e-6);
    // A flange adds its ring outside the pipe.
    data.flanged = [true, false];
    let flange = PI / 4.0 * (140.0 * 140.0 - 50.0 * 50.0) * 16.0;
    near(volume(&data) / (ring * 2334.7610 + flange), 1.0, 1e-6);
}

#[test]
fn a_valve_leaves_its_room_open() {
    let mut data = run();
    data.points.truncate(2);
    data.items.push(PipeItem {
        name: "Valve".into(),
        at: 400.0,
        length: 120.0,
        ..PipeItem::default()
    });
    let w = work(&data).unwrap();
    assert_eq!(w.walked.stretches.len(), 2);
    assert!(parts(&data, &w).contains("Valve,50,,,1"));
    let ring = PI / 4.0 * (50.0 * 50.0 - 44.0 * 44.0);
    let flange = PI / 4.0 * (140.0 * 140.0 - 50.0 * 50.0) * 16.0;
    near(volume(&data) / (ring * 874.0 + 2.0 * flange), 1.0, 1e-6);
    data.items[0].leg = 2;
    assert_eq!(work(&data).unwrap_err().key, "err_pipe_item");
}

#[test]
fn a_run_that_falls_tells_which_elbow_does_not_fit() {
    let mut data = run();
    data.points[3].at[2] = -800.0;
    data.fall = 0.02;
    let w = work(&data).unwrap();
    near(w.points[2].z, -32.0, 1e-9);
    // 89.98 and 88.85 degrees: the second is more than one off.
    assert_eq!(w.findings.len(), 1);
    assert_eq!(w.findings[0].what, "3: 88.85\u{b0}, 90\u{b0}");
    data.give = 2f64.to_radians();
    assert!(work(&data).unwrap().findings.is_empty());
}

#[test]
fn what_the_class_lacks_is_named() {
    let mut data = run();
    data.class.push(size("80"));
    assert_eq!(work(&data).unwrap_err().key, "err_pipe_size");
    data.size = "80".into();
    data.class[1].long = 0.0;
    assert_eq!(work(&data).unwrap_err().key, "err_pipe_no_elbow");
    data.class[1].long = 114.0;
    data.class[1].flange = 0.0;
    data.flanged[1] = true;
    assert_eq!(work(&data).unwrap_err().key, "err_pipe_no_flange");
    data.class.clear();
    assert_eq!(work(&data).unwrap_err().key, "err_pipe_no_class");
}

#[test]
fn an_elbow_without_room_is_refused_and_a_short_piece_is_named() {
    let mut data = run();
    data.points[2].at[1] = 150.0;
    data.points[3].at[1] = 150.0;
    assert_eq!(work(&data).unwrap_err().key, "err_pipe_leg");
    data.points[2].at[1] = 180.0;
    data.points[3].at[1] = 180.0;
    assert_eq!(work(&data).unwrap().findings[0].key, "warn_pipe_short");
}

#[test]
fn the_file_keeps_all() {
    let mut data = run();
    data.corners = PipeCorners::Bent(100.0);
    data.items.push(PipeItem::default());
    data.fall = 0.01;
    let text = serde_json::to_string(&data).unwrap();
    assert_eq!(serde_json::from_str::<PipeRun>(&text).unwrap(), data);
}

/// Invented sizes: a duct 400 by 200 of 1 mm, a tray 300 by 60 of 1.5 mm.
fn flat(open: bool) -> PipeRun {
    let at = [
        [0.0, 0.0, 0.0],
        [2000.0, 0.0, 0.0],
        [2000.0, 1500.0, 0.0],
        [2000.0, 1500.0, 1200.0],
    ];
    let (outer, height, wall) = match open {
        true => (300.0, 60.0, 1.5),
        false => (400.0, 200.0, 1.0),
    };
    let size = PipeSize {
        name: "flat".into(),
        outer,
        height,
        wall,
        open,
        long: 500.0,
        flange: 40.0,
        flange_diameter: outer + 60.0,
        flange_thickness: 5.0,
        ..PipeSize::default()
    };
    PipeRun {
        points: at.map(|at| PipePoint { at, place: None }).to_vec(),
        class: vec![size],
        ..PipeRun::default()
    }
}

/// The sheet of a duct has the section 400 x 200 less 398 x 198, and its
/// middle goes 4700 - 4 x 500 + 2 x 500 pi / 2.
#[test]
fn a_duct_weighs_what_its_middle_line_says() {
    let mut data = flat(false);
    let middle = 2700.0 + 500.0 * PI;
    near(work(&data).unwrap().walked.middle, middle, 1e-6);
    near(volume(&data) / (1196.0 * middle), 1.0, 1e-6);
    // The frame of a flange stands 30 beyond it on all sides.
    data.flanged = [true, false];
    let frame = (460.0 * 260.0 - 400.0 * 200.0) * 5.0;
    near(volume(&data) / (1196.0 * middle + frame), 1.0, 1e-6);
    let w = work(&data).unwrap();
    let list = parts(&data, &w);
    assert!(list.contains("Duct,flat,,") && list.contains("Joint,flat,,,5"));
    assert!(!list.contains("Pipe") && !list.contains("Weld"), "{list}");
    // An elbow about the height needs half the width, one about the width
    // half the height.
    data.class[0].long = 150.0;
    let e = work(&data).unwrap_err();
    assert_eq!(e.key, "err_pipe_radius");
    data.points.remove(0);
    assert!(work(&data).is_ok());
}

/// A floor of 300 and two sides of 58.5, all 1.5 thick. In a level bend the
/// middle of the channel stays over that of the run.
#[test]
fn a_tray_is_open_above() {
    let mut data = flat(true);
    data.points.truncate(3);
    let middle = 2500.0 + 250.0 * PI;
    near(volume(&data) / (625.5 * middle), 1.0, 1e-6);
    assert!(work(&data).unwrap().findings.is_empty());
    // Its floor lies below: the lowest place is 30 under the run.
    let (doc, built) = (Document::new(), Build::default());
    let body = made(&doc, &built, &data, &work(&data).unwrap(), None).unwrap();
    let centre = solid_properties(&body.solid).unwrap().centroid;
    let height = (450.0 * -29.25 + 175.5 * 0.75) / 625.5;
    near(centre.z, height, 1e-6);
    // Up and then to the side it lies on its side.
    data = flat(true);
    data.points[2].at = [2000.0, 0.0, 1500.0];
    data.points[3].at = [2000.0, 1500.0, 1500.0];
    let w = work(&data).unwrap();
    let keys: Vec<_> = w
        .findings
        .iter()
        .map(|f| (f.key, f.what.as_str()))
        .collect();
    assert_eq!(keys, [("warn_pipe_open", "3")]);
    // Round there is nothing to be open.
    data.class[0].height = 0.0;
    assert_eq!(work(&data).unwrap_err().key, "err_pipe_open");
}

/// 6 m held every 2 m at most: 1, 3 and 5 m from the first point.
#[test]
fn holders_stand_at_their_spacing() {
    let mut data = run();
    data.points.truncate(2);
    data.points[1].at = [6000.0, 0.0, 0.0];
    assert!(work(&data).unwrap().held.holders.is_empty());
    data.holders = 2000.0;
    let w = work(&data).unwrap();
    let list = parts(&data, &w);
    for row in [
        "Holder,50,,,3",
        "1,1,1000.0,1000.0,0.0,0.0",
        "3,1,5000.0,5000.0,0.0,0.0",
    ] {
        assert!(list.lines().any(|l| l == row), "{row}\n{list}");
    }
    // An elbow with its room is longer than 150.
    let mut data = run();
    data.holders = 150.0;
    let w = work(&data).unwrap();
    assert!(w.findings.iter().any(|f| f.key == "warn_pipe_holders"));
    data.holders = 1e-6;
    assert_eq!(work(&data).unwrap_err().key, "err_pipe_holders");
}
