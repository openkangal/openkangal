// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fit to Mesh, Align Mesh, Mesh Deviation and the section of a mesh
//! (docs/design/mesh-fit.md), driven like a user on the noisy, open scan of a
//! flange.

use super::scan_grid_tests::{scan_at, BORE, HIGH, RIM};
use crate::command::FieldValue;
use crate::common::plates::id_of;
use crate::common::products::pad;
use crate::doc::{FeatureId, FeatureKind};
use crate::reference::{feature_geometry, Resolved};
use crate::session::Session;
use glam::{DVec2, DVec3};
use kangal_kernel::curve::Curve;
use kangal_kernel::transform::Transform;

fn scanned(at: &Transform) -> Session {
    let mut s = Session::new();
    assert!(s.import_file("scan.stl", &scan_at(|p| at.point(p))));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    s
}

fn done(s: &mut Session) {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    s.click_empty();
}

fn value(s: &Session, key: &str) -> f64 {
    match s.dialog_row(key).map(|f| f.value) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

/// Fits what is at `p` of the mesh; the datum made first.
fn fitted(s: &mut Session, p: DVec3) -> FeatureId {
    let mesh = id_of(s, "Mesh.1");
    assert!(s.run("gt_mesh_fit"));
    s.click_at(mesh, p, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let made = s.cx.committed.expect("a datum");
    s.click_empty();
    made
}

fn geometry(s: &Session, id: FeatureId) -> Resolved {
    feature_geometry(&s.cx.doc, &s.cx.build, id).unwrap()
}

fn tilt() -> Transform {
    Transform::rotation(DVec3::ZERO, DVec3::new(0.4, 1.0, 0.2), 0.5)
        .unwrap()
        .then(&Transform::translation(DVec3::new(14.0, 3.0, -20.0)))
}

#[test]
fn the_faces_of_a_scan_become_datums() {
    let mut s = scanned(&Transform::identity());
    let mesh = id_of(&s, "Mesh.1");
    assert!(s.run("gt_mesh_fit"));
    // The one mesh is taken; a place is still wanted.
    s.ok();
    assert_eq!(s.error, Some("err_fit_no_place"));
    s.error = None;
    s.click_at(mesh, DVec3::new(-20.0, 0.0, HIGH), false);
    assert_eq!(
        s.dialog_row("f_fit_found").map(|f| f.value),
        Some(FieldValue::Info("opt_fit_plane"))
    );
    assert!(value(&s, "f_fit_mean") < 0.1);
    assert!(!s.overlay().shaded.is_empty());
    let top = {
        s.ok();
        s.cx.committed.unwrap()
    };
    assert_eq!(s.error, None);
    match geometry(&s, top) {
        Resolved::Plane(p) => {
            assert!(p.normal().z > 0.9999, "{p:?}");
            assert!((p.origin.z - HIGH).abs() < 0.03, "{p:?}");
            assert!(p.x.x > 0.99);
        }
        other => panic!("{other:?}"),
    }
    s.click_empty();
    // The bore: an axis over its height, and a circle of its radius.
    assert!(s.run("gt_mesh_fit"));
    s.click_at(mesh, DVec3::new(0.0, BORE, 4.0), false);
    assert_eq!(
        s.dialog_row("f_fit_found").map(|f| f.value),
        Some(FieldValue::Info("fit_hole"))
    );
    assert!((value(&s, "f_fit_radius") - BORE).abs() < 0.03);
    done(&mut s);
    match geometry(&s, id_of(&s, "Line.1")) {
        Resolved::Line { start, end } => {
            assert!(start.truncate().length() < 0.15 && end.truncate().length() < 0.15);
            assert!((end.z - start.z - HIGH).abs() < 0.5, "{start} {end}");
        }
        other => panic!("{other:?}"),
    }
    let ring = id_of(&s, "Circle.1");
    match &s.cx.doc.feature(ring).unwrap().kind {
        FeatureKind::Circle(c) => assert!((c.radius - BORE).abs() < 0.03),
        other => panic!("{other:?}"),
    }
    // One step each, and a sketch lies on the plane.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(ring).is_none());
    assert!(s.cx.doc.feature(top).is_some());
    assert!(s.run("sketch"));
    s.click(top, false);
    let sketch = s.cx.active_sketch.expect("a sketch on the fitted plane");
    assert!(s.cx.sketch_plane(sketch).unwrap().normal().z > 0.9999);
}

#[test]
fn a_scan_is_aligned_by_its_datums() {
    let t = tilt();
    let mut s = scanned(&t);
    let top = fitted(&mut s, t.point(DVec3::new(-20.0, 0.0, HIGH)));
    let axis = fitted(&mut s, t.point(DVec3::new(0.0, BORE, 4.0)));
    let mesh = id_of(&s, "Mesh.1");
    assert!(s.run("gt_mesh_align"));
    s.ok();
    assert_eq!(s.error, Some("err_align_missing"));
    s.error = None;
    s.click(top, false);
    // The axis runs the same way: no second direction, but a place.
    s.click(axis, false);
    s.ok();
    assert_eq!(s.error, Some("err_align_parallel"));
    s.error = None;
    s.set_field(
        "f_align_second",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.set_field(
        "f_align_third",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(axis, false);
    assert!(s.preview.is_some());
    done(&mut s);
    let bounds = |s: &Session| {
        let shape = s.cx.build.shape(mesh).unwrap();
        let own = shape.mesh.tris.iter().flat_map(|t| t.p);
        // Without the loose speck.
        own.filter(|p| p.truncate().length() < RIM + 5.0)
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p), hi.max(p))
            })
    };
    let (lo, hi) = bounds(&s);
    assert!(hi.z.abs() < 0.2 && (lo.z + HIGH).abs() < 0.3, "{lo} {hi}");
    for v in [lo.x + RIM, lo.y + RIM, hi.x - RIM, hi.y - RIM] {
        assert!(v.abs() < 0.4, "{lo} {hi}");
    }
    // The datums went with it, and undo brings all back at once.
    match geometry(&s, top) {
        Resolved::Plane(p) => assert!(
            p.normal().z > 1.0 - 1e-9 && p.origin.z.abs() < 1e-9,
            "{:?} {:?}",
            p.normal(),
            p.origin
        ),
        other => panic!("{other:?}"),
    }
    assert!(s.run("undo"));
    match geometry(&s, top) {
        Resolved::Plane(p) => assert!(p.normal().distance(t.vector(DVec3::Z)) < 0.01),
        other => panic!("{other:?}"),
    }
    assert!(s.run("redo"));
    let mut again = Session::new();
    assert!(again.opened(&s.cx.doc.to_json(), None));
    assert!((bounds(&again).1 - hi).length() < 1e-9);
}

#[test]
fn a_scan_is_cut_into_lines_and_arcs_a_sketch_takes() {
    let mut s = scanned(&Transform::identity());
    let mesh = id_of(&s, "Mesh.1");
    let xy = id_of(&s, "xy plane");
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(4.3));
    done(&mut s);
    let up = id_of(&s, "Plane.1");
    assert!(s.run("gsd_intersection"));
    s.click(mesh, false);
    s.click(up, false);
    assert!(s.preview.is_some());
    done(&mut s);
    let cut = id_of(&s, "Intersect.1");
    // Two whole circles, not hundreds of short lines; and the loose speck, a
    // corner of 1 mm from 4 up, which is cut 0.3 above its foot: a triangle
    // with legs of 0.7.
    let (mut radii, mut sides) = (Vec::new(), Vec::new());
    for e in &s.cx.build.shape(cut).unwrap().solid.edges {
        match &e.curve {
            Curve::Circle(c) => radii.push(c.radius),
            Curve::Line(_) => sides.push(e.curve.eval(e.t0).distance(e.curve.eval(e.t1))),
            other => panic!("{other:?}"),
        }
    }
    sides.sort_by(f64::total_cmp);
    let want = [0.7, 0.7, 0.7 * 2f64.sqrt()];
    assert_eq!(sides.len(), want.len(), "{sides:?}");
    for (side, want) in sides.iter().zip(want) {
        assert!((side - want).abs() < 1e-5, "{sides:?}");
    }
    radii.sort_by(f64::total_cmp);
    assert_eq!(radii.len(), 2, "{radii:?}");
    assert!((radii[0] - BORE).abs() < 0.05 && (radii[1] - RIM).abs() < 0.05);
    // A sketch projects one of them.
    assert!(s.run("sketch"));
    s.click(up, false);
    let sketch = s.cx.active_sketch.unwrap();
    assert!(s.run("project_3d"));
    s.click_sub(cut, crate::naming::SubRef::Edge(0), false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(!s.cx.doc.sketch(sketch).unwrap().elements.is_empty());
    assert!(s.run("exit_sketch"));
    s.click_empty();
    // A mesh and a curved face, or a mesh with itself: said, not made.
    assert!(s.run("gsd_intersection"));
    s.click(mesh, false);
    s.click(cut, false);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_isect_mesh"));
}

#[test]
fn a_scan_is_compared_with_the_part_it_came_from() {
    let mut s = scanned(&Transform::identity());
    let mesh = id_of(&s, "Mesh.1");
    let part = s.cx.doc.main_body().unwrap();
    s.cx.doc.set_in_work(part);
    pad(
        &mut s,
        false,
        |s| {
            for r in [RIM, BORE] {
                assert!(s.run("circle"));
                s.point(DVec2::ZERO, 0.0);
                s.point(DVec2::new(r, 0.0), 0.0);
            }
        },
        HIGH,
    );
    s.click_empty();
    assert!(s.run("gt_mesh_deviation"));
    s.click(mesh, false);
    s.click(mesh, false);
    assert_eq!(s.error, Some("err_dev_itself"));
    s.error = None;
    s.click(part, false);
    // The speck stands 15 mm off; without it the noise is left.
    assert!((14.0..17.0).contains(&value(&s, "f_dev_largest")));
    s.set_field("f_dev_most", FieldValue::Length(1.0));
    s.set_field("f_dev_tolerance", FieldValue::Length(0.11));
    let largest = value(&s, "f_dev_largest").abs();
    assert!((0.08..0.15).contains(&largest), "{largest}");
    let mean = value(&s, "f_dev_mean");
    assert!((0.03..0.07).contains(&mean), "{mean}");
    let shown = s.overlay();
    assert!(shown.legend.is_some() && shown.shaded.len() > 10_000);
    assert_eq!(s.preview_replaces(), Some(mesh));
    // Without a trace in the document.
    let before = s.cx.doc.state.features.len();
    s.ok();
    assert_eq!(s.cx.doc.state.features.len(), before);
}

/// The flange itself, padded in the main body.
fn flange(s: &mut Session) -> FeatureId {
    let part = s.cx.doc.main_body().unwrap();
    s.cx.doc.set_in_work(part);
    let rings = |s: &mut Session| {
        for r in [RIM, BORE] {
            assert!(s.run("circle"));
            s.point(DVec2::ZERO, 0.0);
            s.point(DVec2::new(r, 0.0), 0.0);
        }
    };
    pad(s, false, rings, HIGH);
    s.click_empty();
    part
}

/// The scan lies askew; it comes to lie on the part without a pick, and the
/// round part is told to turn freely.
#[test]
fn a_scan_is_laid_on_the_part_without_picks() {
    let mut s = scanned(&tilt());
    let part = flange(&mut s);
    let mesh = id_of(&s, "Mesh.1");
    assert!(s.run("gt_mesh_align"));
    let options = &["opt_align_datums", "opt_align_body"];
    let selected = 1;
    s.set_field("f_align_way", FieldValue::Choice { options, selected });
    s.ok();
    assert_eq!(s.error, Some("err_dev_no_body"));
    s.error = None;
    s.click(part, false);
    s.ok();
    assert_eq!(s.error, Some("err_align_not_found"));
    s.error = None;
    s.press("f_align_find");
    assert_eq!(s.error, None);
    let rms = value(&s, "f_align_rms");
    assert!((0.03..0.1).contains(&rms), "{rms}");
    assert!(s.dialog_row("f_align_free").is_some());
    done(&mut s);
    let shape = s.cx.build.shape(mesh).unwrap();
    let points = shape.mesh.tris.iter().flat_map(|t| t.p);
    // Without the loose speck. The top may lie on either side of the part.
    let own: Vec<DVec3> = points
        .filter(|p| p.truncate().length() < RIM + 5.0)
        .collect();
    let widest = own.iter().map(|p| p.truncate().length());
    let widest = widest.fold(0.0, f64::max);
    assert!((widest - RIM).abs() < 0.2, "{widest}");
    let on = |p: &&DVec3| (-0.2..HIGH + 0.2).contains(&p.z);
    assert_eq!(own.iter().filter(on).count(), own.len());
}
