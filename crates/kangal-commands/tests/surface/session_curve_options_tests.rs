// SPDX-License-Identifier: AGPL-3.0-or-later
//! Options of curves: Projection smoothed, Intersection with endless lines
//! and as an area, Extract's angle, a corner on a bottle, a law and a connect
//! led by curves (docs/design/surface-options.md §16 to §18,
//! docs/design/curve-laws.md).

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use std::f64::consts::PI;

/// The sharpest turn between two edges of a wire that follow each other.
fn sharpest(w: &Solid) -> f64 {
    let mut most: f64 = 0.0;
    for a in &w.edges {
        for b in &w.edges {
            if a.end == b.start && a.start != b.end {
                let turn = a.curve.d1(a.t1).angle_between(b.curve.d1(b.t0));
                most = most.max(turn);
            }
        }
    }
    most
}

fn places(w: &Solid) -> Vec<DVec3> {
    let along = |e: &kangal_kernel::brep::Edge| -> Vec<DVec3> {
        let at = |k: i32| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 40.0);
        (0..=40).map(at).collect()
    };
    w.edges.iter().flat_map(along).collect()
}

fn block(s: &mut Session, h: f64) -> FeatureId {
    let p = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 30.0), v(0.0, 30.0)];
    let mut curves: Vec<SketchEntity> = (0..4)
        .map(|k| SketchEntity::Line {
            a: p[k],
            b: p[(k + 1) % 4],
        })
        .collect();
    curves.push(SketchEntity::Circle {
        center: v(20.0, 15.0),
        radius: 5.0,
    });
    let sketch = sketch_on(s, "xy plane", &curves);
    s.click(sketch, false);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(h));
    ok(s)
}

#[test]
fn a_projected_polyline_is_smoothed_on_its_support() {
    let mut s = Session::new();
    let bow = [SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 30.0,
    }];
    let tube = wall(&mut s, "xy plane", &bow, 60.0);
    // A zigzag in front of the tube.
    let points = [
        p3(50.0, -15.0, 15.0),
        p3(50.0, 0.0, 30.0),
        p3(50.0, 15.0, 15.0),
    ];
    let ids: Vec<FeatureId> = points.iter().map(|&p| point_at(&mut s, p)).collect();
    assert!(s.run("gsd_polyline"));
    for id in ids {
        s.click(id, false);
    }
    let zigzag = ok(&mut s);
    assert!(s.run("gsd_projection"));
    s.click(zigzag, false);
    into_box(&mut s, "f_gsd_support");
    s.click(tube, false);
    s.set_field("f_gsd_project_nearest", FieldValue::Bool(true));
    s.set_field("f_gsd_project_smoothing", choice(1));
    s.set_field("f_gsd_project_smooth", FieldValue::Length(0.5));
    let on = ok(&mut s);
    let w = wire(&s, on);
    let off = places(w)
        .iter()
        .map(|p| (p.truncate().length() - 30.0).abs())
        .fold(0.0, f64::max);
    println!(
        "{} edges, turn {:.1e}, off {off:.1e}",
        w.edges.len(),
        sharpest(w)
    );
    assert!(sharpest(w) < 2e-3);
    assert!(off < 2e-4);
    round_trip(&mut s, on);
    s.activate(on);
    s.set_field("f_gsd_project_smoothing", choice(0));
    s.ok();
    assert!(sharpest(wire(&s, on)) > 0.5, "the corner is back");
}

#[test]
fn lines_are_extended_or_met_half_way_and_an_area_leaves_out_the_hole() {
    let mut s = Session::new();
    let a = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(0.0, 0.0), v(10.0, 0.0)]),
    );
    let b = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(30.0, 5.0), v(30.0, 20.0)]),
    );
    let point = |s: &Session, f: FeatureId| {
        let shape = &s.cx.build.shape(f).unwrap().solid;
        assert_eq!(shape.kind(), Some(BodyKind::Point));
        shape.vertices[0]
    };
    assert!(s.run("gsd_intersection"));
    s.click(a, false);
    s.click(b, false);
    refused(&mut s, "err_gsd_no_result");
    s.set_field("f_isect_extend1", FieldValue::Bool(true));
    s.set_field("f_isect_extend2", FieldValue::Bool(true));
    let met = ok(&mut s);
    assert!(point(&s, met).distance(p3(30.0, 0.0, 0.0)) < 1e-6);
    // A line 8 above the first one, across it.
    let (c, d) = (
        point_at(&mut s, p3(5.0, -10.0, 8.0)),
        point_at(&mut s, p3(5.0, 10.0, 8.0)),
    );
    s.click(c, false);
    s.click(d, true);
    assert!(s.run("ref_line"));
    let over = ok(&mut s);
    assert!(s.run("gsd_intersection"));
    s.click(a, false);
    s.click(over, false);
    s.set_field("f_isect_passing", FieldValue::Bool(true));
    let half = ok(&mut s);
    assert!(point(&s, half).distance(p3(5.0, 0.0, 4.0)) < 1e-6);
    round_trip(&mut s, half);
    // The section of a bored block as an area.
    let body = block(&mut s, 20.0);
    let xy = id_of(&s, "xy plane");
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(9.0));
    let up = ok(&mut s);
    assert!(s.run("gsd_intersection"));
    s.click(body, false);
    s.click(up, false);
    s.set_field("f_isect_result", choice(1));
    let area = ok(&mut s);
    let face = sheet(&s, area);
    assert_eq!((face.faces.len(), face.faces[0].loops.len()), (1, 2));
    let size = kangal_kernel::measure::face_area_if_exact(face, 0)
        .unwrap()
        .area;
    println!("area {size}");
    near(size, 1200.0 - PI * 25.0);
    // Two surfaces have no inside.
    assert!(s.run("gsd_intersection"));
    s.click(area, false);
    s.click(xy, false);
    s.set_field("f_isect_result", choice(1));
    refused(&mut s, "err_gsd_isect_area");
    s.cancel();
}

#[test]
fn an_extract_goes_on_over_a_small_angle_when_told() {
    let mut s = Session::new();
    // Three walls: 2 degrees, then 30 degrees between them.
    let turn = |a: f64| v(20.0 * a.to_radians().cos(), 20.0 * a.to_radians().sin());
    let p1 = v(20.0, 0.0);
    let p2 = p1 + turn(2.0);
    let p3 = p2 + turn(32.0);
    let walls = wall(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(0.0, 0.0), p1, p2, p3]),
        10.0,
    );
    for (angle, faces) in [(0.5f64, 1), (3.0, 2), (31.0, 3)] {
        assert!(s.run("gsd_extract"));
        click_face(&mut s, walls, glam::DVec3::new(10.0, 0.0, 5.0));
        s.set_field("f_gsd_propagation", choice(1));
        s.set_field("f_extract_angle", FieldValue::Angle(angle.to_radians()));
        let part = ok(&mut s);
        assert_eq!(sheet(&s, part).faces.len(), faces, "at {angle} degrees");
    }
}

/// Two walls that turn by 0.8 degrees: an Extract stops at the joint, along the
/// edges as over the faces.
#[test]
fn an_extract_stops_where_the_walls_turn() {
    let mut s = Session::new();
    let a = 0.8f64.to_radians();
    let p1 = v(20.0, 0.0);
    let run = [v(0.0, 0.0), p1, p1 + v(20.0 * a.cos(), 20.0 * a.sin())];
    let walls = wall(&mut s, "xy plane", &run_of_lines(&run), 10.0);
    assert!(s.run("gsd_extract"));
    click_edge(&mut s, walls, p3(10.0, 0.0, 10.0));
    s.set_field("f_gsd_propagation", choice(1));
    let edges = ok(&mut s);
    assert!(s.run("gsd_extract"));
    click_face(&mut s, walls, p3(10.0, 0.0, 5.0));
    s.set_field("f_gsd_propagation", choice(1));
    let faces = ok(&mut s);
    let count = |s: &Session| (wire(s, edges).edges.len(), sheet(s, faces).faces.len());
    assert_eq!(count(&s), (1, 1));
}

/// Four plates: three meet along whole edges, the fourth lies a hundredth
/// beside part of an edge. Healing closes the gap.
#[test]
fn a_gap_along_part_of_an_edge_is_healed() {
    let mut s = Session::new();
    let mut plate = |a: [f64; 2], b: [f64; 2]| {
        // Drawn on the zx plane: z across, x up; extruded along y.
        let run = run_of_lines(&[v(0.0, a[0]), v(0.0, b[0])]);
        let sketch = sketch_on(&mut s, "zx plane", &run);
        s.click(sketch, false);
        assert!(s.run("gsd_extrude"));
        s.set_field("f_gsd_limit1", FieldValue::Length(b[1]));
        s.set_field("f_gsd_limit2", FieldValue::Length(-a[1]));
        ok(&mut s)
    };
    let parts = [
        plate([0.0, 0.0], [10.0, 10.0]),
        plate([0.0, 10.0], [10.0, 20.0]),
        plate([10.0, 10.0], [20.0, 20.0]),
        plate([10.01, 2.0], [20.0, 10.0]),
    ];
    assert!(s.run("gsd_healing"));
    for p in parts {
        s.click(p, false);
    }
    s.set_field("f_gsd_merge", FieldValue::Length(0.02));
    let made = ok(&mut s);
    let count = |s: &Session| {
        let x = sheet(s, made);
        (x.faces.len(), x.free_edges().len(), x.edges.len())
    };
    // Four edges between the plates, nine round them.
    assert_eq!(count(&s), (4, 9, 13));
}

#[test]
fn a_corner_runs_on_a_bottle() {
    let mut s = Session::new();
    let round = [SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 30.0,
    }];
    let tube = wall(&mut s, "xy plane", &round, 60.0);
    let mut lay = |curves: &[SketchEntity], plane: &str| {
        let sketch = sketch_on(&mut s, plane, curves);
        assert!(s.run("gsd_projection"));
        // Straight out: from the axis no place of the tube is the nearest.
        s.set_field("f_gsd_project_type", choice(1));
        into_box(&mut s, "f_gsd_direction");
        let out = id_of(&s, plane);
        s.click(out, false);
        into_box(&mut s, "f_gsd_projected");
        s.click(sketch, false);
        into_box(&mut s, "f_gsd_support");
        s.click(tube, false);
        s.set_field("f_gsd_project_nearest", FieldValue::Bool(true));
        ok(&mut s)
    };
    // An L, laid onto the tube from the plane through its axis.
    let l = lay(
        &run_of_lines(&[v(-15.0, 45.0), v(5.0, 45.0), v(5.0, 10.0)]),
        "yz plane",
    );
    assert!(s.run("gsd_corner"));
    s.click(l, false);
    s.set_field("f_corner_radius", FieldValue::Length(8.0));
    s.ok();
    assert!(s.error.take().is_some(), "in no plane");
    into_box(&mut s, "f_corner_support");
    s.click(tube, false);
    let made = ok(&mut s);
    let w = wire(&s, made);
    let off = places(w)
        .iter()
        .map(|p| (p.truncate().length() - 30.0).abs())
        .fold(0.0, f64::max);
    println!(
        "{} edges, turn {:.1e}, off {off:.1e}",
        w.edges.len(),
        sharpest(w)
    );
    assert_eq!(w.edges.len(), 3);
    assert!(sharpest(w) < 2e-3 && off < 2e-4);
    round_trip(&mut s, made);
}

#[test]
fn a_law_is_read_from_two_curves() {
    let mut s = Session::new();
    // Above a line 100 long a curve that rises from 4 to 12.
    let line = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(0.0, 0.0), v(100.0, 0.0)]),
    );
    let short = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(0.0, 4.0), v(80.0, 12.0)]),
    );
    let (low, high) = (
        point_at(&mut s, p3(0.0, 4.0, 0.0)),
        point_at(&mut s, p3(100.0, 12.0, 0.0)),
    );
    assert!(s.run("gsd_polyline"));
    s.click(low, false);
    s.click(high, false);
    let rise = ok(&mut s);
    assert!(s.run("know_law"));
    s.set_field("f_law_by", choice(1));
    s.click(line, false);
    s.click(short, false);
    refused(&mut s, "err_law_short");
    into_box(&mut s, "f_law_definition");
    s.click(rise, false);
    s.set_field("f_law_scale", FieldValue::Number(0.5));
    let law = ok(&mut s);
    // A tube along another line, its radius by the law: 2 to 6.
    let path = sketch_on(
        &mut s,
        "zx plane",
        &run_of_lines(&[v(0.0, 0.0), v(60.0, 0.0)]),
    );
    assert!(s.run("gsd_parallel"));
    s.click(path, false);
    into_box(&mut s, "f_gsd_support");
    let zx = id_of(&s, "zx plane");
    s.click(zx, false);
    into_box(&mut s, "f_gsd_law");
    s.click(law, false);
    let beside = ok(&mut s);
    let away = |s: &Session| {
        // The path is the z axis.
        let far = |p: &DVec3| p.truncate().length();
        let all: Vec<f64> = places(wire(s, beside)).iter().map(far).collect();
        [all[0], all[all.len() - 1]]
    };
    let ends = away(&s);
    println!("the parallel is {ends:?} away at its ends");
    near(ends[0], 2.0);
    near(ends[1], 6.0);
    round_trip(&mut s, beside);
    // The curve moves: what follows the law moves.
    s.activate(low);
    s.set_field("f_pt_y", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    near(away(&s)[0], 5.0);
}

#[test]
fn a_connect_takes_the_shape_of_a_base_curve() {
    let mut s = Session::new();
    let a = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(-40.0, 0.0), v(0.0, 0.0)]),
    );
    let b = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(60.0, 2.0), v(100.0, 2.0)]),
    );
    // A bow 20 high beside the gap.
    let bow = [SketchEntity::Arc {
        center: v(30.0, -12.5),
        start: v(60.0, 0.0),
        end: v(0.0, 0.0),
    }];
    let base = sketch_on(&mut s, "xy plane", &bow);
    assert!(s.run("gsd_connect"));
    s.click(a, false);
    s.click(b, false);
    // The rings at the ends pull the tension.
    let rings = s.overlay().handles;
    assert_eq!(rings.len(), 2);
    assert!(s.drags_handles());
    s.drag_handle(0, p3(10.0, 0.0, 0.0));
    let tension = |s: &Session, key: &str| {
        let rows = s.dialog().expect("a dialog");
        match rows.iter().find(|f| f.key == key).unwrap().value {
            FieldValue::Number(v) => v,
            other => panic!("{other:?}"),
        }
    };
    let first = tension(&s, "f_connect_tension1");
    println!("tension {first} after a pull of 10");
    assert!((first - 1.5).abs() < 0.011);
    assert_eq!(tension(&s, "f_connect_tension2"), 1.0);
    s.set_field("f_connect_tension1", FieldValue::Number(1.0));
    into_box(&mut s, "f_connect_base");
    s.click(base, false);
    let made = ok(&mut s);
    let w = wire(&s, made);
    let top = places(w).iter().map(|p| p.y).fold(0.0, f64::max);
    println!("the connect rises to {top}");
    assert!(top > 15.0, "as the bow, not straight across");
    let e = &w.edges[0];
    let (d0, d1) = (e.curve.d1(e.t0).normalize(), e.curve.d1(e.t1).normalize());
    assert!(d0.distance(DVec3::X) < 1e-3 && d1.distance(DVec3::X) < 1e-3);
    assert!(matches!(
        &s.cx.doc.feature(made).unwrap().kind,
        FeatureKind::ConnectCurve(x) if x.base.is_some()
    ));
    round_trip(&mut s, made);
}

/// A flat wall, 40 long, moved by 1 mm at one end of its lower edge and by
/// 3 mm at the other; then by what the parameter says.
#[test]
fn an_offset_grows_along_an_edge() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 0.0), v(40.0, 0.0)]);
    let flat = wall(&mut s, "xy plane", &line, 20.0);
    assert!(s.run("gsd_variable_offset"));
    s.click(flat, false);
    s.set_field("f_offset_distance", FieldValue::Length(1.0));
    into_box(&mut s, "f_offset_along");
    click_edge(&mut s, flat, p3(20.0, 0.0, 0.0));
    s.set_field("f_offset_end", FieldValue::Length(3.0));
    let made = ok(&mut s);
    let off = |s: &Session, x: f64| -> f64 {
        let places = places(sheet(s, made));
        let near = |a: &&DVec3, b: &&DVec3| (a.x - x).abs().total_cmp(&(b.x - x).abs());
        let p = places.iter().min_by(near).unwrap();
        assert!((p.x - x).abs() < 1e-3, "{p}");
        p.y.abs()
    };
    let ends = [off(&s, 0.0), off(&s, 40.0)];
    println!("ends {ends:?}, middle {}", off(&s, 20.0));
    assert!((ends[0] - ends[1]).abs() > 2.0 - 1e-5);
    assert!((ends[0] + ends[1] - 4.0).abs() < 1e-5);
    assert!((off(&s, 20.0) - 2.0).abs() < 1e-4);
    round_trip(&mut s, made);
    let end = crate::params::ParamRef::feature(made, "EndOffset");
    s.set_parameter_value(&end, 5.0).unwrap();
    assert!((off(&s, 20.0) - 3.0).abs() < 1e-4);
}
