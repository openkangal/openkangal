// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sweep, Multi-sections Surface and Fill of Surface Design, driven
//! through the session like a user: the dialogs with their selection boxes,
//! the types, OK, a redefinition, the refusals.

use crate::command::{FieldValue, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::check::check_sheet;
use kangal_kernel::surface::Surface;

fn last(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

/// A reference point by coordinates.
pub(crate) fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(s);
    s.click_empty();
    id
}

/// OK, accepted; the new feature.
pub(crate) fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    let id = last(s);
    s.click_empty();
    id
}

/// A polyline through `points`, closed or not.
pub(crate) fn polyline(s: &mut Session, points: &[DVec3], closed: bool) -> FeatureId {
    let ids: Vec<FeatureId> = points.iter().map(|&p| point_at(s, p)).collect();
    assert!(s.run("gsd_polyline"));
    for &p in &ids {
        s.click(p, false);
    }
    s.set_field("f_gsd_closed", FieldValue::Bool(closed));
    ok(s)
}

/// The whole circle through three points.
fn circle3(s: &mut Session, a: DVec3, b: DVec3, c: DVec3) -> FeatureId {
    let ids: Vec<FeatureId> = [a, b, c].iter().map(|&p| point_at(s, p)).collect();
    assert!(s.run("gsd_circle"));
    s.set_field(
        "f_gsd_circle_type",
        FieldValue::Choice {
            options: &[],
            selected: 2,
        },
    );
    for &p in &ids {
        s.click(p, false);
    }
    s.set_field("f_gsd_whole", FieldValue::Bool(true));
    ok(s)
}

/// The circle of radius `r` about the z axis at height `z`.
pub(crate) fn ring(s: &mut Session, r: f64, z: f64) -> FeatureId {
    circle3(
        s,
        DVec3::new(r, 0.0, z),
        DVec3::new(0.0, r, z),
        DVec3::new(-r, 0.0, z),
    )
}

/// The sheet `feature` made, checked.
pub(crate) fn sheet(s: &Session, feature: FeatureId) -> &Solid {
    assert_eq!(s.cx.build.error(feature), None);
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
    assert_eq!(check_sheet(&shape.solid), Ok(()));
    &shape.solid
}

pub(crate) fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

#[test]
fn sweeps_of_every_type_make_sheets() {
    let mut s = Session::new();
    // Explicit: a ring carried up a straight guide.
    let profile = ring(&mut s, 5.0, 0.0);
    let up = polyline(&mut s, &[DVec3::ZERO, DVec3::new(0.0, 0.0, 40.0)], false);
    assert!(s.run("gsd_sweep"));
    s.click(profile, false);
    s.click(up, false);
    let tube = ok(&mut s);
    let solid = sheet(&s, tube);
    for p in &solid.vertices {
        let r = DVec3::new(p.x, p.y, 0.0).length();
        assert!((r - 5.0).abs() < 1e-6, "on the tube: {p}");
    }
    // Line: the ruled band between two parallel lines.
    let a = polyline(&mut s, &[DVec3::ZERO, DVec3::new(40.0, 0.0, 0.0)], false);
    let b = polyline(
        &mut s,
        &[DVec3::new(0.0, 20.0, 10.0), DVec3::new(40.0, 20.0, 10.0)],
        false,
    );
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(1));
    s.click(a, false);
    s.click(b, false);
    let band = ok(&mut s);
    assert_eq!(sheet(&s, band).faces.len(), 1);
    // Circle through three guides.
    let c = polyline(
        &mut s,
        &[DVec3::new(0.0, 10.0, 10.0), DVec3::new(40.0, 10.0, 10.0)],
        false,
    );
    let d = polyline(
        &mut s,
        &[DVec3::new(0.0, 20.0, 0.0), DVec3::new(40.0, 20.0, 0.0)],
        false,
    );
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(2));
    s.set_field("f_gsd_sweep_subtype", choice(0));
    s.click(a, false);
    s.click(c, false);
    s.click(d, false);
    let vault = ok(&mut s);
    sheet(&s, vault);
    // Circle about a centre curve, redefined to a larger radius.
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(2));
    s.set_field("f_gsd_sweep_subtype", choice(3));
    s.click(a, false);
    s.set_field("f_gsd_radius", FieldValue::Length(3.0));
    let pipe = ok(&mut s);
    sheet(&s, pipe);
    s.activate(pipe);
    s.set_field("f_gsd_radius", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    let FeatureKind::Sweep(x) = &s.cx.doc.feature(pipe).unwrap().kind else {
        panic!("a sweep");
    };
    assert_eq!(x.radius, 4.0);
    for p in &sheet(&s, pipe).vertices {
        let r = DVec3::new(0.0, p.y, p.z).length();
        assert!((r - 4.0).abs() < 1e-6, "on the pipe: {p}");
    }
    // A centre curve with a corner is refused, the dialog stays open.
    let bent = polyline(
        &mut s,
        &[
            DVec3::new(0.0, 50.0, 0.0),
            DVec3::new(30.0, 50.0, 0.0),
            DVec3::new(30.0, 80.0, 0.0),
        ],
        false,
    );
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(2));
    s.set_field("f_gsd_sweep_subtype", choice(3));
    s.click(bent, false);
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
}

#[test]
fn a_multi_sections_surface_through_three_sketches() {
    let mut s = Session::new();
    let rings = [
        ring(&mut s, 10.0, 0.0),
        ring(&mut s, 6.0, 20.0),
        ring(&mut s, 8.0, 40.0),
    ];
    assert!(s.run("gsd_multi_sections"));
    for &r in &rings {
        s.click(r, false);
    }
    let skin = ok(&mut s);
    let solid = sheet(&s, skin);
    assert!(solid.faces.len() >= 2, "closed around: cut in two");
    // It starts on the first ring and ends on the last.
    for (z, r) in [(0.0, 10.0), (40.0, 8.0)] {
        assert!(solid.vertices.iter().any(
            |p| (p.z - z).abs() < 1e-6 && (DVec3::new(p.x, p.y, 0.0).length() - r).abs() < 1e-6
        ));
    }
    // Open sections: two lines make a band; a second click takes one out.
    let a = polyline(&mut s, &[DVec3::ZERO, DVec3::new(30.0, 0.0, 0.0)], false);
    let b = polyline(
        &mut s,
        &[DVec3::new(30.0, 15.0, 5.0), DVec3::new(0.0, 15.0, 5.0)],
        false,
    );
    assert!(s.run("gsd_multi_sections"));
    s.click(a, false);
    s.click(b, false);
    s.click(b, false);
    s.ok();
    assert!(s.active_id().is_some(), "one section is too few");
    s.click(b, false);
    let band = ok(&mut s);
    assert_eq!(sheet(&s, band).faces.len(), 1);
    // Mixed open and closed sections are refused.
    assert!(s.run("gsd_multi_sections"));
    s.click(a, false);
    s.click(rings[0], false);
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
}

#[test]
fn a_fill_of_a_planar_and_of_a_warped_boundary() {
    let mut s = Session::new();
    let flat = polyline(
        &mut s,
        &[
            DVec3::ZERO,
            DVec3::new(20.0, 0.0, 0.0),
            DVec3::new(20.0, 10.0, 0.0),
            DVec3::new(0.0, 10.0, 0.0),
        ],
        true,
    );
    assert!(s.run("gsd_fill"));
    s.click(flat, false);
    let lid = ok(&mut s);
    let solid = sheet(&s, lid);
    assert_eq!(solid.faces.len(), 1);
    assert!(matches!(solid.faces[0].surface, Surface::Plane(_)));
    let warped = polyline(
        &mut s,
        &[
            DVec3::new(0.0, 30.0, 0.0),
            DVec3::new(20.0, 30.0, 4.0),
            DVec3::new(20.0, 50.0, 0.0),
            DVec3::new(0.0, 50.0, 4.0),
        ],
        true,
    );
    assert!(s.run("gsd_fill"));
    s.click(warped, false);
    let patch = ok(&mut s);
    let solid = sheet(&s, patch);
    assert!(matches!(solid.faces[0].surface, Surface::Bspline(_)));
    // An open boundary is refused.
    let open = polyline(
        &mut s,
        &[DVec3::new(0.0, 70.0, 0.0), DVec3::new(20.0, 70.0, 0.0)],
        false,
    );
    assert!(s.run("gsd_fill"));
    s.click(open, false);
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
}

/// A part with a sweep of every type, a multi-sections surface and two
/// fills.
fn surfaces_part() -> Session {
    let mut s = Session::new();
    let profile = ring(&mut s, 5.0, 0.0);
    let up = polyline(&mut s, &[DVec3::ZERO, DVec3::new(0.0, 0.0, 40.0)], false);
    assert!(s.run("gsd_sweep"));
    s.click(profile, false);
    s.click(up, false);
    ok(&mut s);
    let a = polyline(&mut s, &[DVec3::ZERO, DVec3::new(40.0, 0.0, 0.0)], false);
    let b = polyline(
        &mut s,
        &[DVec3::new(0.0, 10.0, 10.0), DVec3::new(40.0, 10.0, 10.0)],
        false,
    );
    let c = polyline(
        &mut s,
        &[DVec3::new(0.0, 20.0, 0.0), DVec3::new(40.0, 20.0, 0.0)],
        false,
    );
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(1));
    s.click(a, false);
    s.click(b, false);
    ok(&mut s);
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(2));
    s.click(a, false);
    s.click(b, false);
    s.click(c, false);
    ok(&mut s);
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(2));
    s.set_field("f_gsd_sweep_subtype", choice(3));
    s.click(c, false);
    s.set_field("f_gsd_radius", FieldValue::Length(2.5));
    ok(&mut s);
    let rings = [ring(&mut s, 10.0, 60.0), ring(&mut s, 6.0, 80.0)];
    assert!(s.run("gsd_multi_sections"));
    for &r in &rings {
        s.click(r, false);
    }
    s.set_field(
        "f_gsd_ms_section",
        FieldValue::Integer {
            value: 2,
            min: 1,
            max: 2,
        },
    );
    // The closing point of the second ring: the start of its curve 1.
    s.set_field(
        "f_gsd_ms_closing",
        FieldValue::Integer {
            value: 1,
            min: 0,
            max: 999,
        },
    );
    ok(&mut s);
    let flat = polyline(
        &mut s,
        &[
            DVec3::new(60.0, 0.0, 0.0),
            DVec3::new(80.0, 0.0, 0.0),
            DVec3::new(80.0, 10.0, 0.0),
        ],
        true,
    );
    assert!(s.run("gsd_fill"));
    s.click(flat, false);
    ok(&mut s);
    let warped = polyline(
        &mut s,
        &[
            DVec3::new(60.0, 30.0, 0.0),
            DVec3::new(80.0, 30.0, 4.0),
            DVec3::new(80.0, 50.0, 0.0),
            DVec3::new(60.0, 50.0, 4.0),
        ],
        true,
    );
    assert!(s.run("gsd_fill"));
    s.click(warped, false);
    ok(&mut s);
    s
}

#[test]
fn a_saved_part_keeps_its_surfaces() {
    let t = surfaces_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let count = |f: fn(&FeatureKind) -> bool| {
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|x| f(&x.kind))
            .count()
    };
    assert_eq!(count(|k| matches!(k, FeatureKind::Sweep(_))), 4);
    assert_eq!(
        count(|k| matches!(k, FeatureKind::MultiSectionsSurface(_))),
        1
    );
    assert_eq!(count(|k| matches!(k, FeatureKind::Fill(_))), 2);
    for f in &s.cx.doc.state.features {
        if matches!(
            f.kind,
            FeatureKind::Sweep(_) | FeatureKind::MultiSectionsSurface(_) | FeatureKind::Fill(_)
        ) {
            sheet(&s, f.id);
        }
    }
}

// Spines, laws, supports and couplings.

/// A plane of the part by name ("xy plane", ...).
pub(crate) fn plane_named(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .expect("the plane")
        .id
}

/// Box `key` made the one the next pick fills.
pub(crate) fn activate_box(s: &mut Session, key: &str) {
    s.set_field(
        key,
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
}

/// The spline through `points`.
pub(crate) fn spline(s: &mut Session, points: &[DVec3]) -> FeatureId {
    let ids: Vec<FeatureId> = points.iter().map(|&p| point_at(s, p)).collect();
    assert!(s.run("gsd_spline"));
    for &id in &ids {
        s.click(id, false);
    }
    ok(s)
}

/// The nearest any face of `feature`'s sheet comes to `p`.
pub(crate) fn gap(s: &Session, feature: FeatureId, p: DVec3) -> f64 {
    sheet(s, feature)
        .faces
        .iter()
        .map(|f| f.surface.distance(p))
        .fold(f64::INFINITY, f64::min)
}

/// Every patch of `feature` leaves its `v = start` edge square to z
/// (in a plane z = const), to `tol` of its length.
fn leaves_flat(s: &Session, feature: FeatureId, tol: f64) {
    for f in &sheet(s, feature).faces {
        let Surface::Bspline(b) = &f.surface else {
            panic!("a B-spline patch");
        };
        let [[u0, u1], [v0, _]] = b.domain();
        let d = b.d1(glam::DVec2::new(0.5 * (u0 + u1), v0))[1];
        assert!(d.z.abs() <= tol * d.length(), "flat: {d}");
    }
}

#[test]
fn sweep_options_spine_angle_lengths_and_draft() {
    let mut s = Session::new();
    // Explicit, turned a quarter about the guide by a linear law.
    let bar = polyline(&mut s, &[DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0)], false);
    let up = polyline(&mut s, &[DVec3::ZERO, DVec3::new(0.0, 0.0, 30.0)], false);
    assert!(s.run("gsd_sweep"));
    s.click(bar, false);
    s.click(up, false);
    s.set_field("f_gsd_sweep_law", choice(1));
    s.set_field(
        "f_gsd_sweep_angle_end",
        FieldValue::Angle(std::f64::consts::FRAC_PI_2),
    );
    let twisted = ok(&mut s);
    for p in &sheet(&s, twisted).vertices {
        if (p.z - 30.0).abs() < 1e-6 && p.length() > 30.1 {
            assert!(p.x.abs() < 1e-6, "turned a quarter: {p}");
        }
    }
    // A spine parallel to the guide changes nothing of the planes.
    let ring5 = ring(&mut s, 5.0, 0.0);
    let spine = polyline(
        &mut s,
        &[DVec3::new(20.0, 0.0, 0.0), DVec3::new(20.0, 0.0, 30.0)],
        false,
    );
    assert!(s.run("gsd_sweep"));
    s.click(ring5, false);
    s.click(up, false);
    s.click(spine, false);
    let tube = ok(&mut s);
    let FeatureKind::Sweep(x) = &s.cx.doc.feature(tube).unwrap().kind else {
        panic!("a sweep");
    };
    assert!(x.spine.is_some());
    for p in &sheet(&s, tube).vertices {
        assert!((DVec3::new(p.x, p.y, 0.0).length() - 5.0).abs() < 1e-6);
    }
    // Two limits with lengths past both guides.
    let a = polyline(&mut s, &[DVec3::ZERO, DVec3::new(40.0, 0.0, 0.0)], false);
    let b = polyline(
        &mut s,
        &[DVec3::new(0.0, 10.0, 0.0), DVec3::new(40.0, 10.0, 0.0)],
        false,
    );
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(1));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_gsd_length1", FieldValue::Length(2.0));
    s.set_field("f_gsd_length2", FieldValue::Length(3.0));
    let wide = ok(&mut s);
    let ys: Vec<f64> = sheet(&s, wide).vertices.iter().map(|p| p.y).collect();
    assert!(ys.iter().any(|y| (y + 2.0).abs() < 1e-6));
    assert!(ys.iter().any(|y| (y - 13.0).abs() < 1e-6));
    // With a draft direction: the xy plane's normal, 20 mm up by default.
    let xy = plane_named(&s, "xy plane");
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(1));
    s.set_field("f_gsd_sweep_subtype", choice(5));
    s.click(a, false);
    s.click(xy, false);
    let wall = ok(&mut s);
    assert!(sheet(&s, wall)
        .vertices
        .iter()
        .any(|p| (p.z.abs() - 20.0).abs() < 1e-6));
    // A draft direction along the guide is refused.
    let yz = plane_named(&s, "yz plane");
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(1));
    s.set_field("f_gsd_sweep_subtype", choice(5));
    s.click(a, false);
    s.click(yz, false);
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
}

#[test]
fn multi_sections_with_a_guide_and_a_tangent_support() {
    let mut s = Session::new();
    let a = polyline(&mut s, &[DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0)], false);
    let b = polyline(
        &mut s,
        &[DVec3::new(0.0, 0.0, 20.0), DVec3::new(10.0, 0.0, 20.0)],
        false,
    );
    let bow = spline(
        &mut s,
        &[
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(10.0, -10.0, 10.0),
            DVec3::new(10.0, 0.0, 20.0),
        ],
    );
    assert!(s.run("gsd_multi_sections"));
    s.click(a, false);
    s.click(b, false);
    activate_box(&mut s, "f_gsd_ms_guides");
    s.click(bow, false);
    let guided = ok(&mut s);
    assert!(gap(&s, guided, DVec3::new(10.0, -10.0, 10.0)) < 0.05);
    // A guide that misses a section is refused.
    let off = polyline(
        &mut s,
        &[DVec3::new(30.0, 0.0, 0.0), DVec3::new(30.0, 0.0, 20.0)],
        false,
    );
    assert!(s.run("gsd_multi_sections"));
    s.click(a, false);
    s.click(b, false);
    activate_box(&mut s, "f_gsd_ms_guides");
    s.click(off, false);
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
    // Tangent to the xy plane at the bottom ring.
    let rings = [ring(&mut s, 10.0, 0.0), ring(&mut s, 6.0, 20.0)];
    let xy = plane_named(&s, "xy plane");
    assert!(s.run("gsd_multi_sections"));
    s.click(rings[0], false);
    s.click(rings[1], false);
    activate_box(&mut s, "f_gsd_ms_start_tangent");
    s.click(xy, false);
    let flared = ok(&mut s);
    leaves_flat(&s, flared, 1e-6);
}

#[test]
fn a_fill_tangent_to_a_plane_through_a_point() {
    let mut s = Session::new();
    let flat = polyline(
        &mut s,
        &[
            DVec3::ZERO,
            DVec3::new(20.0, 0.0, 0.0),
            DVec3::new(20.0, 10.0, 0.0),
            DVec3::new(0.0, 10.0, 0.0),
        ],
        true,
    );
    let top = point_at(&mut s, DVec3::new(10.0, 5.0, 4.0));
    let xy = plane_named(&s, "xy plane");
    assert!(s.run("gsd_fill"));
    s.click(flat, false);
    activate_box(&mut s, "f_gsd_fill_supports");
    s.click(xy, false);
    activate_box(&mut s, "f_gsd_fill_passing");
    s.click(top, false);
    let dome = ok(&mut s);
    assert!(gap(&s, dome, DVec3::new(10.0, 5.0, 4.0)) < 1e-6);
    // Tangent to the plane in the middle of every side.
    let solid = sheet(&s, dome);
    let Surface::Bspline(b) = &solid.faces[0].surface else {
        panic!("a patch");
    };
    let [[u0, u1], [v0, v1]] = b.domain();
    for (uv, dir) in [
        (glam::DVec2::new(0.5 * (u0 + u1), v0), 1),
        (glam::DVec2::new(0.5 * (u0 + u1), v1), 1),
        (glam::DVec2::new(u0, 0.5 * (v0 + v1)), 0),
        (glam::DVec2::new(u1, 0.5 * (v0 + v1)), 0),
    ] {
        let d = b.d1(uv)[dir];
        assert!(d.z.abs() < 2e-2 * d.length(), "tangent: {d}");
    }
    // Point continuity: still through the point.
    s.activate(dome);
    s.set_field("f_gsd_fill_continuity", choice(0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(gap(&s, dome, DVec3::new(10.0, 5.0, 4.0)) < 1e-6);
}

/// A part with every option: an explicit sweep with a spine and an S law, a
/// line sweep with lengths, a draft sweep, a guided multi-sections surface
/// tangent at its start, and a tangent fill through a point.
fn options_part() -> Session {
    let mut s = Session::new();
    let xy = plane_named(&s, "xy plane");
    let bar = polyline(&mut s, &[DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0)], false);
    let up = polyline(&mut s, &[DVec3::ZERO, DVec3::new(0.0, 0.0, 30.0)], false);
    let spine = polyline(
        &mut s,
        &[DVec3::new(20.0, 0.0, 0.0), DVec3::new(20.0, 0.0, 30.0)],
        false,
    );
    assert!(s.run("gsd_sweep"));
    s.click(bar, false);
    s.click(up, false);
    s.click(spine, false);
    s.set_field("f_gsd_sweep_angle", FieldValue::Angle(0.25));
    s.set_field("f_gsd_sweep_law", choice(2));
    s.set_field("f_gsd_sweep_angle_end", FieldValue::Angle(1.0));
    ok(&mut s);
    let a = polyline(&mut s, &[DVec3::ZERO, DVec3::new(40.0, 0.0, 0.0)], false);
    let b = polyline(
        &mut s,
        &[DVec3::new(0.0, 10.0, 0.0), DVec3::new(40.0, 10.0, 0.0)],
        false,
    );
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(1));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_gsd_length1", FieldValue::Length(2.0));
    s.set_field("f_gsd_length2", FieldValue::Length(3.0));
    ok(&mut s);
    assert!(s.run("gsd_sweep"));
    s.set_field("f_gsd_sweep_type", choice(1));
    s.set_field("f_gsd_sweep_subtype", choice(5));
    s.click(a, false);
    s.click(xy, false);
    s.set_field("f_gsd_draft_angle", FieldValue::Angle(0.2));
    s.set_field("f_gsd_length2", FieldValue::Length(5.0));
    ok(&mut s);
    let c = polyline(
        &mut s,
        &[DVec3::new(0.0, 50.0, 0.0), DVec3::new(10.0, 50.0, 0.0)],
        false,
    );
    let d = polyline(
        &mut s,
        &[DVec3::new(0.0, 50.0, 20.0), DVec3::new(10.0, 50.0, 20.0)],
        false,
    );
    let bow = spline(
        &mut s,
        &[
            DVec3::new(10.0, 50.0, 0.0),
            DVec3::new(10.0, 40.0, 10.0),
            DVec3::new(10.0, 50.0, 20.0),
        ],
    );
    assert!(s.run("gsd_multi_sections"));
    s.click(c, false);
    s.click(d, false);
    activate_box(&mut s, "f_gsd_ms_guides");
    s.click(bow, false);
    activate_box(&mut s, "f_gsd_ms_start_tangent");
    s.click(xy, false);
    ok(&mut s);
    let flat = polyline(
        &mut s,
        &[
            DVec3::new(60.0, 0.0, 0.0),
            DVec3::new(80.0, 0.0, 0.0),
            DVec3::new(80.0, 10.0, 0.0),
            DVec3::new(60.0, 10.0, 0.0),
        ],
        true,
    );
    let top = point_at(&mut s, DVec3::new(70.0, 5.0, 4.0));
    assert!(s.run("gsd_fill"));
    s.click(flat, false);
    activate_box(&mut s, "f_gsd_fill_supports");
    s.click(xy, false);
    activate_box(&mut s, "f_gsd_fill_passing");
    s.click(top, false);
    s.set_field("f_gsd_fill_one_face", FieldValue::Bool(true));
    ok(&mut s);
    s
}

#[test]
fn a_saved_part_keeps_its_options() {
    let t = options_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    for f in &s.cx.doc.state.features {
        match &f.kind {
            FeatureKind::Sweep(_) | FeatureKind::MultiSectionsSurface(_) | FeatureKind::Fill(_) => {
                sheet(&s, f.id);
            }
            _ => {}
        }
    }
}
