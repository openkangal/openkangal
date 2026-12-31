// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fills through several points (docs/design/gsd-depth.md §2): the cover of
//! a tray, tangent to its rim.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::steps::*;
use glam::DVec3;

/// How far `f` passes from `p`.
fn miss(s: &Session, f: FeatureId, p: DVec3) -> f64 {
    let faces = sheet(s, f).faces.iter();
    faces
        .map(|f| f.surface.eval(f.surface.project(p)).distance(p))
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn a_cover_follows_a_curve_inside_its_rim() {
    let mut s = Session::new();
    let corners = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)];
    let ring = corners.iter().chain(&corners[..1]).map(|&(x, y)| v(x, y));
    let rim = sketch_on(&mut s, "xy plane", &run_of_lines(&ring.collect::<Vec<_>>()));
    let at = [
        p3(8.0, 8.0, 2.0),
        p3(16.0, 11.0, 4.0),
        p3(24.0, 9.0, 4.0),
        p3(32.0, 12.0, 2.0),
    ];
    let points = at.map(|p| point_at(&mut s, p));
    s.click_empty();
    assert!(s.run("gsd_spline"));
    for p in points {
        s.click(p, false);
    }
    let ridge = ok(&mut s);
    assert!(s.run("gsd_fill"));
    s.click(rim, false);
    into_box(&mut s, "f_gsd_fill_passing");
    s.click(ridge, false);
    let cover = ok(&mut s);
    let curves = wire(&s, ridge).edges.clone();
    let mut worst: f64 = 0.0;
    for e in &curves {
        for k in 1..20 {
            // The ends of the curve are not among the places.
            let t = e.t0 + (e.t1 - e.t0) * f64::from(k) / 20.0;
            worst = worst.max(miss(&s, cover, e.eval(t)));
        }
    }
    println!("off the curve by {worst:.4} mm");
    assert!(worst < 0.1, "{worst:.4} mm");
    round_trip(&mut s, cover);
}

#[test]
fn a_cover_goes_through_three_points_and_one_is_taken_out() {
    let mut s = Session::new();
    let corners = [
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 20.0),
        (0.0, 20.0),
        (0.0, 0.0),
    ];
    let rim = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&corners.map(|(x, y)| v(x, y))),
    );
    let at = [
        p3(10.0, 10.0, 3.0),
        p3(20.0, 10.0, 4.5),
        p3(30.0, 10.0, 3.0),
    ];
    let points = at.map(|p| point_at(&mut s, p));
    assert!(s.run("gsd_fill"));
    s.click(rim, false);
    into_box(&mut s, "f_gsd_fill_supports");
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    into_box(&mut s, "f_gsd_fill_passing");
    for p in points {
        s.click(p, false);
    }
    // One patch bends through one point only, and says so.
    s.set_field("f_gsd_fill_one_face", FieldValue::Bool(true));
    refused(&mut s, "err_gsd_fill_points");
    s.set_field("f_gsd_fill_one_face", FieldValue::Bool(false));
    let cover = ok(&mut s);
    for p in at {
        let d = miss(&s, cover, p);
        assert!(d < 1e-6, "{d:.2e} mm from {p}");
    }
    let mut opened = round_trip(&mut s, cover);
    // Clicked again, the middle point leaves the box; the others stay.
    opened.activate(cover);
    into_box(&mut opened, "f_gsd_fill_passing");
    opened.click(points[1], false);
    opened.ok();
    assert_eq!(opened.error, None);
    let FeatureKind::Fill(fill) = &opened.cx.doc.feature(cover).unwrap().kind else {
        panic!("a fill");
    };
    assert_eq!(fill.points().count(), 2);
    for (k, p) in at.into_iter().enumerate() {
        let d = miss(&opened, cover, p);
        assert_eq!(d < 1e-6, k != 1, "{d:.2e} mm from {p}");
    }
}

/// Three sides and an open one, an opening in the middle and a point to pass:
/// one sheet.
#[test]
fn a_sheet_with_a_free_side_and_an_opening() {
    let mut s = Session::new();
    let three = run_of_lines(&[v(0.0, 0.0), v(60.0, 0.0), v(60.0, 40.0), v(0.0, 40.0)]);
    let rim = sketch_on(&mut s, "xy plane", &three);
    let hole = [
        (15.0, 15.0),
        (25.0, 15.0),
        (25.0, 25.0),
        (15.0, 25.0),
        (15.0, 15.0),
    ];
    let hole = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&hole.map(|(x, y)| v(x, y))),
    );
    let top = p3(45.0, 20.0, 4.0);
    let point = point_at(&mut s, top);
    assert!(s.run("gsd_fill"));
    s.click(rim, false);
    // As it always was, an open boundary is refused.
    refused(&mut s, "err_gsd_fill_open");
    s.set_field("f_gsd_fill_even", FieldValue::Bool(true));
    into_box(&mut s, "f_gsd_fill_holes");
    s.click(hole, false);
    into_box(&mut s, "f_gsd_fill_passing");
    s.click(point, false);
    let cover = ok(&mut s);
    let skin = sheet(&s, cover);
    assert_eq!((skin.faces.len(), skin.faces[0].loops.len()), (1, 2));
    assert!(miss(&s, cover, top) < 1e-3);
    assert!(miss(&s, cover, p3(30.0, 0.0, 0.0)) < 1e-3);
    round_trip(&mut s, cover);
}
