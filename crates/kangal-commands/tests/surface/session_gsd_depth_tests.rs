// SPDX-License-Identifier: AGPL-3.0-or-later
//! The depth options of Surface Design (docs/design/gsd-depth.md)
//! through the session like a user: sweeps by laws, tangency surfaces and
//! conics, a multi-sections surface on a spine with a coupling by hand, a fill
//! tangent all round, a tangent healing with its report, planes along a curve,
//! and a trimmed connect.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::gsd_surface_tests::{
    activate_box, choice, gap, ok, plane_named, point_at, polyline, ring, sheet, spline,
};
use crate::session::Session;
use glam::DVec3;
use kangal_kernel::brep::BodyKind;

fn whole(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 0,
        max: 1000,
    }
}

/// What row `key` of the running dialog shows.
#[track_caller]
fn shown(s: &Session, key: &str) -> FieldValue {
    let rows = s.dialog().expect("a dialog");
    rows.iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// A law of `t` from 0 to 1 giving a parameter kind by its list row.
fn law(s: &mut Session, output: usize, formula: &str) -> FeatureId {
    assert!(s.run("know_law"));
    s.set_field("f_law_formal", choice(1));
    s.set_field("f_law_output", choice(output));
    s.set_field_text("f_law_body", formula);
    ok(s)
}

/// The cylinder of radius `r` about z, `up` above and `down` below z = 0.
fn drum(s: &mut Session, r: f64, up: f64, down: f64) -> FeatureId {
    let o = point_at(s, DVec3::ZERO);
    let xy = plane_named(s, "xy plane");
    assert!(s.run("gsd_cylinder"));
    s.click(o, false);
    s.click(xy, false);
    s.set_field("f_gsd_radius", FieldValue::Length(r));
    s.set_field("f_gsd_length1", FieldValue::Length(up));
    s.set_field("f_gsd_length2", FieldValue::Length(down));
    ok(s)
}

fn upright(s: &mut Session, x: f64, y: f64, to: f64) -> FeatureId {
    polyline(s, &[v(x, y, 0.0), v(x, y, to)], false)
}

/// The ribs and lips of a housing: a fin whose height follows a law, a bead
/// of varying radius between two edges, a tangent lip, a conic shoulder.
fn sweeps(s: &mut Session) -> [FeatureId; 4] {
    let body = drum(s, 20.0, 40.0, 0.0);
    let edge = upright(s, 20.0, 0.0, 40.0);
    let far = upright(s, 20.0, 12.0, 40.0);
    let tall = law(s, 0, "5mm + 4mm * t");
    let bead = law(s, 0, "8mm + 3mm * t");
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(1));
    s.set_field("f_gsd_sweep_subtype", choice(2));
    s.click(edge, false);
    s.click(body, false);
    activate_box(s, "f_gsd_sweep_length1_by");
    s.click(tall, false);
    s.set_field("f_gsd_sweep_angle", FieldValue::Angle(1.0));
    let fin = ok(s);
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(2));
    s.set_field("f_gsd_sweep_subtype", choice(1));
    s.click(edge, false);
    s.click(far, false);
    activate_box(s, "f_gsd_sweep_radius_by");
    s.click(bead, false);
    let bead = ok(s);
    let out = upright(s, 30.0, 18.0, 40.0);
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(2));
    s.set_field("f_gsd_sweep_subtype", choice(4));
    s.click(edge, false);
    s.click(body, false);
    s.click(out, false);
    let lip = ok(s);
    let (g1, g2, g3, g4, g5) = (
        upright(s, 40.0, 0.0, 40.0),
        upright(s, 38.0, 8.0, 40.0),
        upright(s, 32.0, 14.0, 40.0),
        upright(s, 22.0, 18.0, 40.0),
        upright(s, 10.0, 20.0, 40.0),
    );
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(3));
    s.set_field("f_gsd_sweep_subtype", choice(3));
    for g in [g1, g2, g3, g4, g5] {
        s.click(g, false);
    }
    let shoulder = ok(s);
    [fin, bead, lip, shoulder]
}

#[test]
fn sweeps_follow_laws_supports_and_five_guides() {
    let mut s = Session::new();
    let [fin, bead, lip, shoulder] = sweeps(&mut s);
    // The fin leaves the drum at one radian to its wall, 5 to 9 tall.
    for (z, tall) in [(0.0, 5.0), (40.0, 9.0)] {
        let p = v(20.0 + tall * 1f64.sin(), tall * 1f64.cos(), z);
        let q = v(p.x, -p.y, z);
        assert!(gap(&s, fin, p).min(gap(&s, fin, q)) < 1e-4);
    }
    // The bead bulges off both edges, one way or the other.
    assert!(gap(&s, bead, v(20.0, 0.0, 20.0)) < 1e-4);
    assert!(gap(&s, bead, v(20.0, 12.0, 20.0)) < 1e-4);
    assert!(gap(&s, lip, v(30.0, 18.0, 5.0)) < 1e-4);
    assert!(gap(&s, shoulder, v(32.0, 14.0, 25.0)) < 1e-4);
    // A law of the wrong kind is refused in words.
    let wrong = law(&mut s, 1, "10deg * t");
    s.activate(bead);
    activate_box(&mut s, "f_gsd_sweep_radius_by");
    s.click(wrong, false);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_sweep_law_length"));
}

/// A duct along a bent spine that runs on past its last ring.
fn duct(s: &mut Session) -> FeatureId {
    let a = ring(s, 10.0, 0.0);
    let b = ring(s, 6.0, 20.0);
    let up = polyline(s, &[v(0.0, 0.0, 0.0), v(0.0, 0.0, 30.0)], false);
    let p = point_at(s, v(0.0, 10.0, 0.0));
    let q = point_at(s, v(6.0 * 0.5f64.sin(), 6.0 * 0.5f64.cos(), 20.0));
    assert!(s.run("gsd_multi_sections"));
    s.click(a, false);
    s.click(b, false);
    activate_box(s, "f_gsd_ms_spine");
    s.click(up, false);
    s.set_field("f_gsd_ms_cut_end", FieldValue::Bool(false));
    activate_box(s, "f_gsd_ms_coupling_points");
    s.click(p, false);
    s.click(q, false);
    // Both rings have their point: the row stands on a new coupling.
    assert!(matches!(
        shown(s, "f_gsd_ms_coupling_line"),
        FieldValue::Integer { value: 2, .. }
    ));
    ok(s)
}

#[test]
fn a_multi_sections_surface_takes_a_spine_a_coupling_and_an_open_end() {
    let mut s = Session::new();
    let made = duct(&mut s);
    let top = sheet(&s, made)
        .vertices
        .iter()
        .map(|p| p.z)
        .fold(0.0, f64::max);
    assert!(
        (top - 30.0).abs() < 1e-4,
        "on to the end of the spine: {top}"
    );
    let mid = v(3.0 * 0.5f64.sin(), 5.0 + 3.0 * 0.5f64.cos(), 10.0);
    assert!(gap(&s, made, mid) < 1e-3, "the coupled points are joined");
}

/// The end of a drum filled tangent all round, one curve asked for by hand.
fn domed(s: &mut Session) -> (FeatureId, FeatureId) {
    let body = drum(s, 20.0, 10.0, 30.0);
    let rim = ring(s, 20.0, 10.0);
    assert!(s.run("gsd_fill"));
    s.click(rim, false);
    activate_box(s, "f_gsd_fill_side_support");
    s.click(body, false);
    s.set_field("f_gsd_fill_side_continuity", choice(3));
    assert!(matches!(
        shown(s, "f_gsd_fill_angle"),
        FieldValue::Reading { value, .. } if value < 1e-3
    ));
    (body, ok(s))
}

#[test]
fn a_fill_domes_a_drum() {
    let mut s = Session::new();
    let (_, dome) = domed(&mut s);
    assert_eq!(sheet(&s, dome).faces.len(), 5);
    let top = v(0.0, 0.0, 10.0);
    assert!(gap(&s, dome, top) > 4.0, "a dome, not a lid");
}

/// Two panels that meet at half a degree with a gap of 0.02.
fn panels(s: &mut Session) -> (FeatureId, FeatureId) {
    let row = |s: &mut Session, x: f64, z: f64| {
        spline(s, &[v(x, 0.0, z), v(x, 20.0, z + 2.0), v(x, 40.0, z)])
    };
    let mut panel = |rows: [(f64, f64); 2]| {
        let rows = rows.map(|(x, z)| row(s, x, z));
        assert!(s.run("gsd_multi_sections"));
        for r in rows {
            s.click(r, false);
        }
        ok(s)
    };
    let a = panel([(0.0, 0.0), (30.0, 0.0)]);
    let b = panel([(30.0, 0.02), (60.0, 0.28)]);
    (a, b)
}

#[test]
fn a_healing_smooths_and_reports() {
    let mut s = Session::new();
    let (a, b) = panels(&mut s);
    assert!(s.run("gsd_healing"));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_gsd_merge", FieldValue::Length(0.05));
    s.set_field("f_gsd_heal_continuity", choice(1));
    s.set_field("f_gsd_heal_angle", FieldValue::Angle(1f64.to_radians()));
    assert_eq!(shown(&s, "f_gsd_heal_closed"), FieldValue::Count(1));
    assert_eq!(shown(&s, "f_gsd_heal_smoothed"), FieldValue::Count(1));
    assert_eq!(shown(&s, "f_gsd_heal_left"), FieldValue::Count(0));
    // A gap under the distance objective is closed without a word.
    s.set_field("f_gsd_heal_distance", FieldValue::Length(0.03));
    assert_eq!(shown(&s, "f_gsd_heal_closed"), FieldValue::Count(0));
    s.set_field("f_gsd_heal_distance", FieldValue::Length(0.0));
    // The first panel frozen: the second comes to it.
    activate_box(&mut s, "f_gsd_heal_frozen");
    s.click(a, false);
    assert_eq!(shown(&s, "f_gsd_heal_smoothed"), FieldValue::Count(1));
    let made = ok(&mut s);
    assert_eq!(sheet(&s, made).faces.len(), 2);
    s.activate(made);
    assert_eq!(shown(&s, "f_gsd_heal_smoothed"), FieldValue::Count(1));
    s.cancel();
}

/// Three planes along a bent curve, and two wires bridged into one.
fn wires(s: &mut Session) -> FeatureId {
    let bow = spline(
        s,
        &[v(0.0, 60.0, 0.0), v(20.0, 66.0, 5.0), v(40.0, 60.0, 0.0)],
    );
    assert!(s.run("gsd_repetition"));
    s.click(bow, false);
    s.set_field("f_rep_count", whole(3));
    s.set_field("f_rep_planes", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    let a = polyline(s, &[v(0.0, 80.0, 0.0), v(20.0, 80.0, 0.0)], false);
    let b = polyline(s, &[v(30.0, 90.0, 0.0), v(50.0, 90.0, 0.0)], false);
    assert!(s.run("gsd_connect"));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_connect_trim", FieldValue::Bool(true));
    ok(s)
}

#[test]
fn a_repetition_makes_planes_and_a_connect_trims() {
    let mut s = Session::new();
    let bridged = wires(&mut s);
    let planes: Vec<FeatureId> =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| {
                matches!(
                    f.kind,
                    FeatureKind::RefPlane(crate::reference::PlaneDef::NormalToCurve { .. })
                )
            })
            .map(|f| f.id)
            .collect();
    assert_eq!(planes.len(), 3);
    assert!(planes.iter().all(|&p| s.cx.build.error(p).is_none()));
    let wire = &s.cx.build.shape(bridged).unwrap().solid;
    assert_eq!(wire.kind(), Some(BodyKind::Wire));
    assert_eq!(wire.edges.len(), 3, "both lines and the bridge");
}
