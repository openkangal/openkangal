// SPDX-License-Identifier: AGPL-3.0-or-later
//! Patch from Mesh, Curve on Mesh, Pull to Mesh and the files of scanners
//! (docs/design/mesh-fit.md), driven like a user on a dome.

use crate::command::FieldValue;
use crate::common::plates::id_of;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use glam::DVec3;
use kangal_kernel::brep::BodyKind;
use std::fmt::Write;

const RADIUS: f64 = 50.0;

fn on_dome(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, (RADIUS * RADIUS - x * x - y * y).sqrt())
}

/// A dome over 60 by 60 mm, its points 1.5 mm apart, lifted by `up`: as text,
/// with faces of four corners or without any.
fn dome(up: f64, with_faces: bool) -> String {
    const N: usize = 41;
    let mut out = String::new();
    for k in 0..N * N {
        let at = |i: usize| 1.5 * i as f64 - 30.0;
        let p = on_dome(at(k / N), at(k % N));
        writeln!(out, "v {} {} {}", p.x, p.y, p.z + up).unwrap();
    }
    if with_faces {
        for k in (0..N * (N - 1)).filter(|k| k % N < N - 1) {
            let (a, b) = (k + 1, k + 1 + N);
            writeln!(out, "f {a} {b} {} {}", b + 1, a + 1).unwrap();
        }
    }
    out
}

fn read(s: &mut Session, name: &str, text: &str) -> FeatureId {
    assert!(s.import_file(name, text.as_bytes()), "{:?}", s.notice);
    s.ok();
    assert_eq!(s.error, None);
    let made = s.cx.committed.expect("a mesh");
    s.click_empty();
    made
}

fn value(s: &Session, key: &str) -> f64 {
    match s.dialog_row(key).map(|f| f.value) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

/// OK of the dialog; what it made is a dead shape of `kind`.
fn made(s: &mut Session, kind: BodyKind) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let id = s.cx.committed.expect("a shape");
    let own = s.cx.doc.feature(id).map(|f| &f.kind);
    assert!(matches!(own, Some(FeatureKind::DatumShape(_))));
    let shape = s.cx.build.shape(id).unwrap();
    assert_eq!(shape.solid.kind(), Some(kind));
    s.click_empty();
    id
}

/// How far the picture of `id` lies off a dome lifted by `up`.
fn off(s: &Session, id: FeatureId, up: f64) -> f64 {
    let shape = s.cx.build.shape(id).unwrap();
    let points = shape.mesh.tris.iter().flat_map(|t| t.p);
    // Past the last points of the mesh the patch is a guess.
    let inner = points.filter(|p| p.x.abs() < 28.0 && p.y.abs() < 28.0);
    let away = inner.map(|p| ((p - up * DVec3::Z).length() - RADIUS).abs());
    away.fold(0.0, f64::max)
}

/// The patch on the dome.
fn patched(s: &mut Session, mesh: FeatureId) -> FeatureId {
    assert!(s.run("gt_mesh_patch"));
    s.ok();
    assert_eq!(s.error, Some("err_fit_no_place"));
    s.error = None;
    s.click_at(mesh, on_dome(3.0, 2.0), false);
    assert!(s.overlay().shaded.len() > 1000);
    s.set_field("f_patch_tolerance", FieldValue::Length(0.01));
    s.press("f_patch_fit");
    assert_eq!(s.error, None);
    assert!(value(s, "f_patch_largest") < 0.03);
    assert!(s.preview.is_some());
    made(s, BodyKind::Sheet)
}

#[test]
fn a_patch_is_fitted_to_a_scan_and_opens_again() {
    let mut s = Session::new();
    let mesh = read(&mut s, "dome.obj", &dome(0.0, true));
    let id = patched(&mut s, mesh);
    assert!(off(&s, id, 0.0) < 0.05, "{}", off(&s, id, 0.0));
    let mut again = Session::new();
    assert!(again.opened(&s.cx.doc.to_json(), None));
    assert!(off(&again, id, 0.0) < 0.05);
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
}

#[test]
fn a_curve_follows_a_scan() {
    let mut s = Session::new();
    let mesh = read(&mut s, "dome.obj", &dome(0.0, true));
    assert!(s.run("gt_mesh_curve"));
    s.click_at(mesh, on_dome(-20.0, 0.0), false);
    s.ok();
    assert_eq!(s.error, Some("err_curve_places"));
    s.error = None;
    s.click_at(mesh, on_dome(20.0, 0.0), false);
    let (options, selected) = (&["opt_way_smooth", "opt_way_shortest"][..], 1);
    s.set_field("f_way_kind", FieldValue::Choice { options, selected });
    // An arc of twice asin 0.4 on a radius of 50.
    let known = 2.0 * RADIUS * 0.4f64.asin();
    assert!((value(&s, "f_way_length") - known).abs() < 0.1);
    assert!(value(&s, "f_way_largest") < 0.1);
    made(&mut s, BodyKind::Wire);
}

/// The surface lies 1 mm under the second scan and comes up to it.
#[test]
fn a_surface_is_pulled_to_a_scan() {
    let mut s = Session::new();
    let low = read(&mut s, "low.obj", &dome(0.0, true));
    let patch = patched(&mut s, low);
    let high = read(&mut s, "high.obj", &dome(1.0, true));
    assert!(s.run("gt_mesh_pull"));
    s.click(high, false);
    s.click(patch, false);
    s.press("f_pull_pull");
    assert_eq!(s.error, None);
    assert!(value(&s, "f_pull_before") > 0.7);
    assert!(value(&s, "f_pull_after") < 0.02);
    let pulled = made(&mut s, BodyKind::Sheet);
    assert!(off(&s, pulled, 1.0) < 0.1, "{}", off(&s, pulled, 1.0));
    // The one it was made from stays.
    assert!(off(&s, patch, 0.0) < 0.05);
}

#[test]
fn bare_points_become_a_mesh() {
    let mut s = Session::new();
    let mesh = read(&mut s, "points.obj", &dome(0.0, false));
    assert!(off(&s, mesh, 0.0) < 0.05, "{}", off(&s, mesh, 0.0));
    let tris = s.cx.build.shape(mesh).unwrap().mesh.tris.len();
    assert!((1500..8000).contains(&tris), "{tris}");
    // Too few for a skin.
    assert!(!s.import_file("few.xyz", b"0 0 0\n1 0 0\n0 1 0\n"));
    assert_eq!(s.notice, Some("err_scan_no_skin"));
    assert_eq!(id_of(&s, "Mesh.1"), mesh);
}
