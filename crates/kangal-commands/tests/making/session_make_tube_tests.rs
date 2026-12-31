// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bent Tube, driven like a user: a tube along points in space, its table,
//! its file, and what the shop cannot bend (docs/design/manufacturability.md,
//! "Tube").

use crate::command::{FieldValue, FileRequest};
use crate::parts;
use crate::session::Session;
use glam::{DVec2, DVec3};

const POINTS: [[f64; 3]; 5] = [
    [0.0, 0.0, 0.0],
    [100.0, 0.0, 0.0],
    [100.0, 80.0, 0.0],
    [100.0, 80.0, 90.0],
    [30.0, 120.0, 150.0],
];

/// A tube 12 x 2 along a polyline through the points, bent with 25.
fn tube() -> Session {
    let mut s = Session::new();
    let mut points = Vec::new();
    for [x, y, z] in POINTS {
        s.click_empty();
        parts::run(&mut s, "ref_point");
        for (key, v) in [("f_pt_x", x), ("f_pt_y", y), ("f_pt_z", z)] {
            parts::length(&mut s, key, v);
        }
        parts::ok(&mut s, "a point");
        points.push(parts::last(&s));
    }
    s.click_empty();
    parts::run(&mut s, "gsd_polyline");
    for p in points {
        s.click(p, false);
    }
    parts::length(&mut s, "f_gsd_radius", 25.0);
    parts::ok(&mut s, "the middle line");
    let line = parts::last(&s);
    parts::sketch_on(&mut s, "yz plane");
    parts::circle(&mut s, DVec2::ZERO, 6.0);
    parts::circle(&mut s, DVec2::ZERO, 4.0);
    let ring = parts::exit(&mut s);
    parts::start_on(&mut s, "rib", ring);
    s.click(line, false);
    parts::ok(&mut s, "the tube");
    s.click_empty();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s
}

/// The table as it is saved: a line of numbers for each point.
fn saved(s: &mut Session) -> Vec<Vec<Option<f64>>> {
    s.press("f_make_tube_save");
    assert_eq!(s.error, None);
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no file");
    };
    let text = String::from_utf8(bytes).expect("a text");
    let lines = text.lines().skip(1);
    lines
        .map(|l| {
            l.split([',', ';', '\t'])
                .map(|c| c.trim().parse().ok())
                .collect()
        })
        .collect()
}

#[test]
fn a_tube_along_points_gives_them_back() {
    let mut s = tube();
    parts::run(&mut s, "make_tube");
    assert_eq!(s.error, None);
    let facts = s.field_text("f_make_facts");
    assert!(
        facts.starts_with("Tube 12") && facts.contains("3 bends"),
        "{facts}"
    );
    // The end it begins at is not said by the body: turned round if need be.
    let mut rows = saved(&mut s);
    if rows[0][1].is_none_or(|x| x.abs() > 1e-3) {
        s.set_field("f_make_tube_back", FieldValue::Bool(true));
        rows = saved(&mut s);
    }
    assert_eq!(rows.len(), POINTS.len());
    for (row, p) in rows.iter().zip(POINTS) {
        let at = [row[1], row[2], row[3]].map(|v| v.expect("a corner"));
        assert!(
            DVec3::from(at).distance(DVec3::from(p)) < 2e-3,
            "{at:?} {p:?}"
        );
    }
    // Push, turn and bend of the first two corners.
    assert!((rows[1][4].unwrap() - 75.0).abs() < 1e-2);
    assert!((rows[1][6].unwrap() - 90.0).abs() < 1e-2);
    assert!((rows[2][4].unwrap() - 30.0).abs() < 1e-2);
    assert!((rows[2][5].unwrap().abs() - 90.0).abs() < 1e-2);
    s.cancel();
}

#[test]
fn a_body_that_is_no_tube_says_so() {
    let mut s = Session::new();
    parts::sketch_on(&mut s, "xy plane");
    parts::rectangle(&mut s, DVec2::ZERO, DVec2::new(40.0, 30.0));
    let base = parts::exit(&mut s);
    parts::pad(&mut s, base, 20.0);
    s.click_empty();
    parts::run(&mut s, "make_tube");
    let said = s.field_text("f_make_note");
    assert!(said.contains("no bent tube"), "{said}");
}
