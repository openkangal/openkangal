// SPDX-License-Identifier: AGPL-3.0-or-later
//! Skins for ducts (docs/design/ducts-and-edits.md): a sheet that can be laid
//! flat, a joint of three pipes, a dome laid flat, a surface out of a table.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec3;
use kangal_kernel::surface::Surface;
use std::fmt::Write;

fn round(r: f64) -> Vec<SketchEntity> {
    let center = v(0.0, 0.0);
    vec![SketchEntity::Circle { center, radius: r }]
}

/// The value of a reading row.
#[track_caller]
fn reading(s: &Session, key: &str) -> f64 {
    let rows = s.dialog().expect("a dialog");
    match rows.iter().find(|f| f.key == key).map(|f| f.value) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

/// The rim of radius 25 at z = 80, as a border of a short pipe above it.
fn rim(s: &mut Session) -> FeatureId {
    let sketch = sketch_on(s, "xy plane", &round(25.0));
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(100.0));
    s.set_field("f_gsd_limit2", FieldValue::Length(-80.0));
    ok(s)
}

#[test]
fn a_square_goes_into_a_round_and_lies_flat() {
    let mut s = Session::new();
    let corners = [[-50.0, -30.0], [50.0, -30.0], [50.0, 30.0], [-50.0, 30.0]];
    let mut path: Vec<_> = corners.iter().map(|c| v(c[0], c[1])).collect();
    path.push(path[0]);
    let foot = sketch_on(&mut s, "xy plane", &run_of_lines(&path));
    let pipe = rim(&mut s);
    assert!(s.run("gsd_multi_sections"));
    s.set_field("f_gsd_ms_unrolls", FieldValue::Bool(true));
    s.click(foot, false);
    refused(&mut s, "err_gsd_ms_unroll_two");
    click_edge(&mut s, pipe, p3(25.0, 0.0, 80.0));
    let made = ok(&mut s);
    let flat = |s: &Session| {
        let faces = sheet(s, made).faces.iter();
        faces
            .filter(|f| matches!(f.surface, Surface::Plane(_)))
            .count()
    };
    assert_eq!(flat(&s), 4);
    round_trip(&mut s, made);
    // For the brake: flat pieces only.
    s.activate(made);
    s.set_field("f_gsd_ms_pieces", FieldValue::Bool(true));
    s.set_field("f_gsd_ms_piece_count", whole_number(16));
    assert!(reading(&s, "f_gsd_ms_sharpest") > 0.0);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(flat(&s), sheet(&s, made).faces.len());
}

/// A pipe of radius 10 along the normal of `plane`, from 30 to 60.
fn pipe(s: &mut Session, plane: &str, side: f64) -> FeatureId {
    let sketch = sketch_on(s, plane, &round(10.0));
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    let (near, far) = if side > 0.0 {
        (-30.0, 60.0)
    } else {
        (60.0, -30.0)
    };
    s.set_field("f_gsd_limit1", FieldValue::Length(far));
    s.set_field("f_gsd_limit2", FieldValue::Length(near));
    ok(s)
}

#[test]
fn three_pipes_run_together() {
    let mut s = Session::new();
    let pipes = [
        pipe(&mut s, "yz plane", 1.0),
        pipe(&mut s, "yz plane", -1.0),
        pipe(&mut s, "zx plane", 1.0),
    ];
    let rims = [
        p3(30.0, 0.0, 10.0),
        p3(-30.0, 0.0, 10.0),
        p3(0.0, 30.0, 10.0),
    ];
    assert!(s.run("gsd_fill"));
    s.set_field("f_gsd_fill_joint", FieldValue::Bool(true));
    for (p, at) in pipes.iter().zip(rims) {
        click_edge(&mut s, *p, at);
    }
    into_box(&mut s, "f_gsd_fill_supports");
    for p in pipes {
        s.click(p, false);
    }
    let angle = reading(&s, "f_gsd_fill_angle");
    assert!(angle < 0.05, "{angle}");
    let made = ok(&mut s);
    let joint = sheet(&s, made);
    for at in rims {
        let near = |p: &DVec3| p.distance(at) < 1e-3;
        assert!(joint.vertices.iter().any(near), "{at}");
    }
    round_trip(&mut s, made);
}

#[test]
fn a_dome_is_laid_flat_with_little_stretch() {
    let mut s = Session::new();
    let centre = point_at(&mut s, DVec3::ZERO);
    assert!(s.run("gsd_sphere"));
    s.click(centre, false);
    s.set_field("f_gsd_radius", FieldValue::Length(50.0));
    for (key, v) in [
        ("f_gsd_parallel_start", -0.3),
        ("f_gsd_parallel_end", 0.3),
        ("f_gsd_meridian_start", 0.0),
        ("f_gsd_meridian_end", 0.6),
    ] {
        s.set_field(key, FieldValue::Angle(v));
    }
    let dome = ok(&mut s);
    assert!(s.run("gsd_develop"));
    s.set_field("f_develop_way", choice(1));
    s.set_field("f_develop_stretch", FieldValue::Bool(true));
    into_box(&mut s, "f_develop_surface");
    s.click(dome, false);
    // For small pieces of a ball about (size / radius)^2 / 16 to 8.
    let (least, most) = (
        reading(&s, "f_develop_least"),
        reading(&s, "f_develop_most"),
    );
    assert!(least < 0.0 && most > 0.0, "{least} {most}");
    assert!(least > -2.0 && most < 4.0, "{least} {most}");
    assert!(!s.overlay().shaded.is_empty());
    let flat = ok(&mut s);
    // The four borders of the piece, each a little longer or shorter.
    let round = 2.0 * 30.0 + 2.0 * 30.0 * 0.3_f64.cos();
    let long = wire_length(&s, flat);
    assert!((long / round - 1.0).abs() < 0.03, "{long} for {round}");
    round_trip(&mut s, flat);
}

#[test]
fn rows_of_a_table_make_a_surface() {
    let mut s = Session::new();
    let mut text = String::from("x;y;z\n");
    for row in 0..5 {
        for k in 0..7 {
            let (x, y) = (10.0 * f64::from(k), 12.0 * f64::from(row));
            writeln!(text, "{x};{y};{}", 0.01 * x * y).unwrap();
        }
        text.push('\n');
    }
    assert!(s.run("gsd_table_curve"));
    s.set_field_text("f_tc_text", &text);
    assert_eq!(s.error, None);
    s.set_field("f_tc_sheet", FieldValue::Bool(true));
    let made = ok(&mut s);
    let face = &sheet(&s, made).faces[0].surface;
    // A saddle of the second degree is met everywhere, not only at the points.
    for (x, y) in [(5.0, 7.0), (33.0, 41.0), (60.0, 48.0)] {
        let p = p3(x, y, 0.01 * x * y);
        assert!(face.closest(p).1.distance(p) < 0.05, "{p}");
    }
    round_trip(&mut s, made);
    // In one run, eight to a row do not fit.
    s.activate(made);
    s.set_field("f_tc_per_row", whole_number(8));
    refused(&mut s, "err_tc_row_length");
    s.set_field("f_tc_per_row", whole_number(7));
    s.ok();
    assert_eq!(s.error, None);
}

#[test]
fn a_point_is_walked_to_over_a_pipe() {
    let mut s = Session::new();
    let tube = wall(&mut s, "xy plane", &round(10.0), 40.0);
    let start = point_at(&mut s, p3(10.0, 0.0, 5.0));
    assert!(s.run("ref_point"));
    s.set_field("f_pt_type", choice(6));
    click_face(&mut s, tube, p3(10.0, 0.0, 5.0));
    let along = id_of(&s, "zx plane");
    s.click(along, false);
    s.click(start, false);
    s.set_field("f_pt_distance", FieldValue::Length(10.0));
    s.set_field("f_pt_walk", FieldValue::Bool(true));
    s.set_field("f_pt_across", FieldValue::Length(3.0));
    let made = ok(&mut s);
    let body = |f: FeatureId| s.cx.build.body(s.cx.build.home(f));
    let r = crate::doc::Reference::Plane(made);
    let p = crate::wireframe::point(&s.cx.doc, &s.cx.build, &body, &r).unwrap();
    // 10 round a radius of 10 is one radian.
    let (sin, cos) = 1.0_f64.sin_cos();
    let want = |z: f64| p3(10.0 * cos, 10.0 * sin, z);
    let off = p.distance(want(8.0)).min(p.distance(want(2.0)));
    assert!(off < 1e-4, "{p}");
}
