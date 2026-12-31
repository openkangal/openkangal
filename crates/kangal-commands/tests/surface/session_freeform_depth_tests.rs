// SPDX-License-Identifier: AGPL-3.0-or-later
//! Control Points on both sides of a plane, Rebuild until close enough
//! (docs/design/freeform-core.md §3).

use crate::command::FieldValue;
use crate::doc::FeatureKind;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;

fn text(s: &Session, key: &str) -> String {
    s.field_text(key)
}

#[test]
fn a_rebuild_adds_points_until_it_is_close() {
    let mut s = Session::new();
    // A half circle of radius 40: four points of degree 3 are 0.7 off.
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(40.0, 0.0),
        end: v(-40.0, 0.0),
    };
    let sketch = sketch_on(&mut s, "xy plane", &[arc]);
    assert!(s.run("ff_rebuild"));
    s.click(sketch, false);
    s.set_field("f_ff_count_u", whole_number(4));
    s.set_field("f_ff_until", FieldValue::Bool(true));
    s.set_field("f_ff_within", FieldValue::Length(0.001));
    let count: usize = text(&s, "f_ff_reached")
        .parse()
        .expect("a number of points");
    assert!((6..=30).contains(&count), "{count}");
    let rebuilt = ok(&mut s);
    let edge = &wire(&s, rebuilt).edges[0];
    for k in 0..=100 {
        let t = edge.t0 + (edge.t1 - edge.t0) * k as f64 / 100.0;
        let off = (edge.eval(t).length() - 40.0).abs();
        assert!(off < 0.0015, "{off}");
    }
    round_trip(&mut s, rebuilt);
}

#[test]
fn a_row_of_control_points_is_laid_straight() {
    let mut s = Session::new();
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(40.0, 0.0),
        end: v(-40.0, 0.0),
    };
    let sketch = sketch_on(&mut s, "xy plane", &[arc]);
    assert!(s.run("gsd_extrude"));
    s.click(sketch, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(30.0));
    let arch = ok(&mut s);
    assert!(s.run("ff_rebuild"));
    s.click(arch, false);
    s.set_field("f_ff_count_u", whole_number(6));
    s.set_field("f_ff_count_v", whole_number(6));
    let light = ok(&mut s);
    // The bent rows run one way; whichever it is, the first is made
    // straight by one of the two modes and the last stays bent.
    let highest = |s: &Session, f, z: f64| {
        let surface = &sheet(s, f).faces[0].surface;
        (0..=20)
            .map(|k| surface.closest(p3(40.0 - 4.0 * k as f64, 0.0, z)).1)
            .map(|p| p.y)
            .fold(f64::MIN, f64::max)
    };
    let mut lowest = [f64::MAX; 2];
    for mode in [3, 4] {
        assert!(s.run("ff_control_points"));
        s.click(light, false);
        s.set_field("f_ff_cp_mode", choice(mode));
        assert!(!has_row(&s, "f_ff_cp_x"));
        // The mode chosen first waits for its point.
        s.set_field("f_ff_cp_i", whole_number(1));
        let made = ok(&mut s);
        match &s.cx.doc.feature(made).unwrap().kind {
            FeatureKind::ControlPoints(x) => assert_eq!(x.edits.len(), 1),
            other => panic!("{other:?}"),
        }
        for (low, z) in lowest.iter_mut().zip([0.0, 30.0]) {
            *low = low.min(highest(&s, made, z));
        }
        round_trip(&mut s, made);
    }
    println!("arches after: {lowest:?}");
    assert!(lowest.iter().any(|y| y.abs() < 1e-6), "{lowest:?}");
}

fn has_row(s: &Session, key: &str) -> bool {
    s.dialog().expect("a dialog").iter().any(|f| f.key == key)
}

#[test]
fn a_curve_meets_another_inside_it() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(-50.0, 0.0), v(50.0, 0.0)]);
    let rail = sketch_on(&mut s, "xy plane", &line);
    let line = run_of_lines(&[v(12.0, 5.0), v(40.0, 30.0)]);
    let branch = sketch_on(&mut s, "xy plane", &line);
    let place = point_at(&mut s, p3(10.0, 0.0, 0.0));
    assert!(s.run("ff_rebuild"));
    s.click(branch, false);
    s.set_field("f_ff_count_u", whole_number(8));
    let branch = ok(&mut s);
    assert!(s.run("ff_match_curve"));
    s.click(branch, false);
    s.click(rail, false);
    into_box(&mut s, "f_ff_at");
    s.click(place, false);
    s.set_field("f_ff_end", choice(0));
    let made = ok(&mut s);
    round_trip(&mut s, made);
    // The curve starts on the rail and runs on along it, away to the right;
    // the other way it starts to the left.
    let start = |s: &Session| {
        let e = &wire(s, made).edges[0];
        (e.eval(e.t0), e.curve.d1(e.t0).normalize())
    };
    for (turned, x) in [(false, 1.0), (true, -1.0)] {
        s.activate(made);
        s.set_field("f_ff_other_way", FieldValue::Bool(turned));
        s.ok();
        assert_eq!(s.error, None);
        let (p, way) = start(&s);
        assert!(p.distance(p3(10.0, 0.0, 0.0)) < 1e-6, "{p}");
        assert!(way.distance(p3(x, 0.0, 0.0)) < 1e-6, "{way}");
    }
}

#[test]
fn a_control_point_moves_with_its_image() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(-30.0, 0.0), v(30.0, 0.0)]);
    let sketch = sketch_on(&mut s, "xy plane", &line);
    assert!(s.run("ff_rebuild"));
    s.click(sketch, false);
    s.set_field("f_ff_count_u", whole_number(7));
    let curve = ok(&mut s);
    assert!(s.run("ff_control_points"));
    s.click(curve, false);
    into_box(&mut s, "f_ff_symmetry");
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.set_field("f_ff_cp_mode", choice(1));
    s.set_field("f_ff_cp_i", whole_number(3));
    s.set_field("f_ff_cp_y", FieldValue::Length(8.0));
    let bent = ok(&mut s);
    let edge = &wire(&s, bent).edges[0];
    let at = |k: usize| edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / 40.0);
    assert!(at(14).y > 2.0);
    for k in 0..=20 {
        let (a, b) = (at(k), at(40 - k));
        assert!(a.distance(p3(-b.x, b.y, b.z)) < 1e-9, "{k}");
    }
    let opened = round_trip(&mut s, bent);
    match &opened.cx.doc.feature(bent).unwrap().kind {
        FeatureKind::ControlPoints(x) => assert_eq!(x.edits.len(), 1),
        other => panic!("{other:?}"),
    }
    // A plane the points are not symmetric about is refused by name.
    s.activate(bent);
    into_box(&mut s, "f_ff_symmetry");
    let zx = id_of(&s, "zx plane");
    s.click(zx, false);
    // Every point lies on this plane: moves across it are taken out.
    s.ok();
    assert_eq!(s.error, None);
    assert!(wire(&s, bent).edges[0].eval(0.35).y.abs() < 1e-9);
}
