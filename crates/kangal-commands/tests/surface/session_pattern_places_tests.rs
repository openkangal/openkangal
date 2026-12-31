// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface Pattern at points and along a curve, with copies left out
//! (docs/design/surface-options.md §9a).

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec3;
use kangal_kernel::brep::Solid;

/// A rib 4 long across the start of an arc of radius 30, 10 high.
fn rib(s: &mut Session) -> FeatureId {
    wall(
        s,
        "xy plane",
        &run_of_lines(&[v(28.0, 0.0), v(32.0, 0.0)]),
        10.0,
    )
}

fn middle(solid: &Solid, face: usize) -> DVec3 {
    let ends: Vec<DVec3> = solid.faces[face].loops[0]
        .iter()
        .map(|c| {
            let e = &solid.edges[c.edge];
            solid.vertices[if c.reversed { e.end } else { e.start }]
        })
        .collect();
    ends.iter().sum::<DVec3>() / ends.len() as f64
}

#[test]
fn ribs_go_along_an_arc_and_one_is_left_out() {
    let mut s = Session::new();
    let rib = rib(&mut s);
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(30.0, 0.0),
        end: v(0.0, 30.0),
    };
    let arc = sketch_on(&mut s, "xy plane", &[arc]);
    assert!(s.run("gsd_pattern"));
    s.set_field("f_srf_pattern_kind", choice(3));
    s.click(rib, false);
    s.click(arc, false);
    s.set_field("f_srf_pattern_count", whole_number(4));
    s.set_field("f_srf_pattern_whole_curve", FieldValue::Bool(true));
    s.set_field("f_srf_pattern_turning", FieldValue::Bool(true));
    // The ring of the third copy.
    assert_eq!(s.overlay().handles.len(), 3);
    s.click_handle(1);
    let ribs = ok(&mut s);
    let solid = sheet(&s, ribs);
    assert_eq!(solid.faces.len(), 3);
    let mut angles: Vec<f64> = (0..3)
        .map(|f| {
            let m = middle(solid, f);
            near(m.truncate().length(), 30.0);
            // Turned with the arc: still across it.
            let n = solid.faces[f].plane().unwrap().normal();
            assert!(n.dot(m.with_z(0.0).normalize()).abs() < 1e-6);
            m.y.atan2(m.x).to_degrees()
        })
        .collect();
    angles.sort_by(f64::total_cmp);
    println!("ribs at {angles:?} degrees");
    for (a, want) in angles.iter().zip([0.0, 30.0, 90.0]) {
        assert!((a - want).abs() < 1e-6);
    }
    round_trip(&mut s, ribs);
    // Too far apart for the arc.
    s.activate(ribs);
    s.set_field("f_srf_pattern_whole_curve", FieldValue::Bool(false));
    s.set_field("f_srf_pattern_spacing", FieldValue::Length(20.0));
    refused(&mut s, "err_pattern_curve_short");
}

#[test]
fn a_rib_is_put_at_points() {
    let mut s = Session::new();
    let rib = rib(&mut s);
    let at = [p3(30.0, 0.0, 0.0), p3(50.0, 0.0, 0.0), p3(50.0, 20.0, 5.0)];
    let points = at.map(|p| point_at(&mut s, p));
    assert!(s.run("gsd_pattern"));
    s.set_field("f_srf_pattern_kind", choice(2));
    s.click(rib, false);
    for p in points {
        s.click(p, false);
    }
    let ribs = ok(&mut s);
    let solid = sheet(&s, ribs);
    assert_eq!(solid.faces.len(), 3);
    for p in at {
        let there = |f: usize| middle(solid, f).distance(p + 5.0 * DVec3::Z) < 1e-9;
        assert!((0..3).any(there), "none at {p}");
    }
    round_trip(&mut s, ribs);
}
