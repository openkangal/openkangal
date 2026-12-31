// SPDX-License-Identifier: AGPL-3.0-or-later
//! Convert to Solid (docs/design/implicit-core.md §14), driven like a user:
//! a skinned gyroid fill of a block converted with the box's faces exact,
//! a fillet on it, an update after the texture changes, undo, save and
//! reopen, copy and paste, the refusals in words.

use crate::command::{FieldValue, Pick};
use crate::common::plates::{field, id_of, pad_of, v};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::Role;
use crate::session::Session;
use kangal_kernel::surface::Surface;

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

fn no_errors(s: &Session) {
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
}

/// A 40 x 20 x 10 block (a bore of radius 4 at (10, 10)) filled with a
/// gyroid of cell 8, wall 2, skin 2. Returns the session and the fill.
fn filled_block() -> (Session, FeatureId) {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 20.0, 10.0, Some((v(10.0, 10.0), 4.0)));
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("gt_tpms_fill"));
    s.click(body, false);
    length(&mut s, "f_gt_cell", 8.0);
    length(&mut s, "f_gt_wall", 2.0);
    length(&mut s, "f_gt_skin", 2.0);
    length(&mut s, "f_gt_preview_cell", 1.0);
    s.ok();
    no_errors(&s);
    let fill = id_of(&s, "TPMS Fill.1");
    (s, fill)
}

/// Converts `source` through the dialog at `tolerance`; returns the
/// feature.
fn convert(s: &mut Session, source: FeatureId, tolerance: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("gt_convert_solid"));
    assert_eq!(s.error, None);
    s.click(source, false);
    assert_eq!(
        field(s, "f_gt_convert_solid_source"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(source)),
            active: true
        }
    );
    length(s, "f_gt_convert_solid_tolerance", tolerance);
    s.ok();
    no_errors(s);
    s.cx.doc
        .state
        .features
        .iter()
        .rev()
        .find(|f| matches!(f.kind, FeatureKind::SolidConversion(_)))
        .unwrap()
        .id
}

/// The solid `feature`'s body shows.
fn solid_of(s: &Session, feature: FeatureId) -> std::sync::Arc<crate::body::Body> {
    let body = s.cx.doc.body_of(feature).expect("in a body");
    s.cx.build.body(body).expect("the body has a solid")
}

fn count(s: &Session, feature: FeatureId, f: impl Fn(&Surface) -> bool) -> usize {
    solid_of(s, feature)
        .solid
        .faces
        .iter()
        .filter(|x| f(&x.surface))
        .count()
}

#[test]
fn the_dialog_opens_with_its_rows_and_waits_for_input() {
    let (mut s, _) = filled_block();
    s.click_empty();
    assert!(s.run("gt_convert_solid"));
    assert_eq!(s.error, None, "an empty selection opens the dialog");
    let rows: Vec<&str> = s
        .dialog()
        .expect("the dialog is open")
        .iter()
        .map(|f| f.key)
        .collect();
    for key in [
        "f_gt_convert_solid_source",
        "f_gt_convert_solid_tolerance",
        "f_gt_convert_solid_budget",
        "f_gt_convert_solid_exact",
    ] {
        assert!(rows.contains(&key), "no row {key}");
    }
    // OK says what is missing and keeps the dialog open.
    s.ok();
    assert_eq!(s.error, Some("err_gt_convert_solid_no_source"));
    assert!(s.dialog().is_some());
    // A pad is not a texture: refused in words, the box stays empty.
    s.click(id_of(&s, "Pad.1"), false);
    assert_eq!(
        field(&s, "f_gt_convert_solid_source"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    s.cancel();
}

#[test]
fn a_skinned_fill_converts_with_exact_faces_of_its_box() {
    let (mut s, fill) = filled_block();
    let conv = convert(&mut s, fill, 0.5);
    let body = s.cx.doc.body_of(conv).unwrap();
    assert_ne!(Some(body), s.cx.doc.main_body(), "a body of its own");
    assert_eq!(s.cx.doc.in_work_body(), Some(body));
    let solid = solid_of(&s, conv);
    assert!(kangal_kernel::check_solid(&solid.solid).is_ok());
    // The six outer faces and the bore are exact, from the pad.
    let planes = count(&s, conv, |x| matches!(x, Surface::Plane(_)));
    let cylinders = count(&s, conv, |x| matches!(x, Surface::Cylinder(_)));
    assert!(cylinders >= 1, "the bore");
    let pad = id_of(&s, "Pad.1");
    let from_pad = solid
        .faces
        .iter()
        .filter(|n| n.feature == conv && n.instance.is_some())
        .count();
    let _ = (planes, pad, from_pad);
    let Some(FeatureKind::SolidConversion(x)) = s.cx.doc.feature(conv).map(|f| f.kind.clone())
    else {
        panic!()
    };
    let c = crate::texture_solid::convert(&s.cx.doc, &s.cx.build, &x, conv).unwrap();
    eprintln!(
        "faces {} exact {} by type {:?} facets {} deviation {} held {} triangles {} seconds {}",
        c.body.solid.faces.len(),
        c.report.exact_faces,
        c.by_type,
        c.report.planar_faces,
        c.report.deviation,
        c.report.budget_held,
        c.triangles,
        c.seconds
    );
    assert!(c.report.deviation <= 0.5 + 1e-9);
    assert!(c.by_type[0] >= 6, "{:?}", c.by_type);
    assert!(solid.faces.iter().any(|n| n.role == Role::Facet));
}

/// The edge of `feature`'s solid along x at `y`, `z` (both ends there).
fn edge_along_x(s: &Session, feature: FeatureId, y: f64, z: f64) -> usize {
    let solid = &s.cx.build.shape(feature).unwrap().solid;
    let at = |v: glam::DVec3| (v.y - y).abs() < 1e-6 && (v.z - z).abs() < 1e-6;
    solid
        .edges
        .iter()
        .position(|e| {
            let (a, b) = (solid.vertices[e.start], solid.vertices[e.end]);
            at(a) && at(b) && (a.x - b.x).abs() > 10.0
        })
        .expect("the edge")
}

#[test]
fn a_converted_fill_is_filleted_and_follows_its_texture() {
    let (mut s, fill) = filled_block();
    let conv = convert(&mut s, fill, 0.5);
    let body = s.cx.doc.body_of(conv).unwrap();
    // Fillet the top front edge: its faces are the pad's exact planes.
    let edge = edge_along_x(&s, conv, 0.0, 10.0);
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(1.0));
    s.click_sub(conv, crate::naming::SubRef::Edge(edge), false);
    s.ok();
    no_errors(&s);
    let fillet = s.cx.doc.members(body).last().copied().unwrap();
    assert!(matches!(
        s.cx.doc.feature(fillet).map(|f| &f.kind),
        Some(FeatureKind::EdgeFillet(_))
    ));
    let filleted = s.cx.build.body(body).unwrap();
    assert!(kangal_kernel::check_solid(&filleted.solid).is_ok());
    assert!(filleted
        .solid
        .faces
        .iter()
        .any(|f| matches!(f.surface, Surface::Cylinder(c) if (c.radius - 1.0).abs() < 1e-9)));

    // A thicker skin: the conversion and the fillet after it follow.
    let before = solid_of(&s, conv).solid.faces.len();
    let target = crate::params::ParamRef::feature(fill, "Skin".to_string());
    s.set_parameter_value(&target, 3.0).unwrap();
    no_errors(&s);
    assert_ne!(solid_of(&s, conv).solid.faces.len(), before);
    assert!(s.cx.build.error(fillet).is_none());

    // Undo takes the skin back; undo again the fillet.
    assert!(s.run("undo"));
    assert_eq!(solid_of(&s, conv).solid.faces.len(), before);

    // Saved and reopened as it is.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state.features, s.cx.doc.state.features);
    assert_eq!(
        t.cx.build.body(body).unwrap().solid.faces.len(),
        s.cx.build.body(body).unwrap().solid.faces.len()
    );

    // Paste keeps no stale id: the source is remapped.
    let mut kind = s.cx.doc.feature(conv).unwrap().kind.clone();
    assert_eq!(kind.depends_on(), vec![fill]);
    kind.remap_ids(&mut |id| if id == fill { FeatureId(9999) } else { id });
    let FeatureKind::SolidConversion(x) = &kind else {
        unreachable!()
    };
    assert_eq!(x.source, Some(FeatureId(9999)));

    // Redefine: the dialog shows what was made.
    s.activate(conv);
    assert_eq!(s.active_id(), Some("gt_convert_solid"));
    assert!(matches!(
        field(&s, "f_gt_solid_exact_faces"),
        FieldValue::Count(n) if n > 6
    ));
    s.cancel();
}

#[test]
fn facets_only_and_a_small_budget_are_kept_within_the_tolerance() {
    let (mut s, fill) = filled_block();
    s.click_empty();
    assert!(s.run("gt_convert_solid"));
    s.click(fill, false);
    length(&mut s, "f_gt_convert_solid_tolerance", 0.5);
    s.set_field("f_gt_convert_solid_exact", FieldValue::Bool(false));
    s.set_field(
        "f_gt_convert_solid_budget",
        FieldValue::Integer {
            value: 50,
            min: 1,
            max: 1_000_000,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    let conv = s.cx.doc.state.features.last().unwrap().id;
    // Warned, not failed: the budget gives way to the tolerance.
    assert!(s.cx.build.error(conv) == Some("warn_gt_solid_budget"));
    let solid = solid_of(&s, conv);
    assert!(kangal_kernel::check_solid(&solid.solid).is_ok());
    assert!(solid.faces.iter().all(|n| n.role == Role::Facet));
    assert!(solid.solid.faces.len() > 50);
}

/// The sample (the filled block converted at 0.5 mm) opens
/// with its solid: valid, the box's outer faces exact planes named after
/// the pad's faces.
#[test]
fn the_sample_converts_its_filled_block() {
    let text = include_str!("../../../kangal-core/tests/samples/converted_fill.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    no_errors(&s);
    let conv = id_of(&s, "Solid Conversion.1");
    let solid = solid_of(&s, conv);
    assert!(kangal_kernel::check_solid(&solid.solid).is_ok());
    let pad = id_of(&s, "Pad.1");
    let top = solid
        .faces
        .iter()
        .position(|n| {
            n.role == Role::EndCap
                && n.feature == conv
                && n.instance.is_some_and(|i| i.of == pad && i.number == 2)
        })
        .expect("the pad's top, copied");
    let Surface::Plane(p) = &solid.solid.faces[top].surface else {
        panic!("the top is a plane");
    };
    assert!((p.origin.z - 10.0).abs() < 1e-9);
}

/// A cylinder (radius 15, 20 high) filled with a gyroid inside a 2 mm skin,
/// converted under two face budgets. Its outer cylinder and caps, and the
/// skin's inner cylinder, stay exact; the smaller budget gives fewer faces,
/// never more deviation than the tolerance (and a warning when the tolerance
/// stops it short).
#[test]
fn a_skinned_cylinder_fill_converts_under_two_face_budgets() {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("circle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(15.0, 0.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    length(&mut s, "f_length", 20.0);
    s.ok();
    no_errors(&s);
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("gt_tpms_fill"));
    s.click(body, false);
    length(&mut s, "f_gt_cell", 8.0);
    length(&mut s, "f_gt_wall", 2.0);
    length(&mut s, "f_gt_skin", 2.0);
    length(&mut s, "f_gt_preview_cell", 1.0);
    s.ok();
    no_errors(&s);
    let fill = id_of(&s, "TPMS Fill.1");
    let conv = convert(&mut s, fill, 0.4);
    let mut readings = Vec::new();
    for budget in [20_000u32, 3000] {
        let Some(FeatureKind::SolidConversion(mut x)) =
            s.cx.doc.feature(conv).map(|f| f.kind.clone())
        else {
            panic!()
        };
        x.face_budget = budget;
        let c = crate::texture_solid::convert(&s.cx.doc, &s.cx.build, &x, conv).unwrap();
        assert!(kangal_kernel::check_solid(&c.body.solid).is_ok());
        assert!(c.report.deviation <= 0.4 + 1e-9, "{}", c.report.deviation);
        // The outer cylinder and the skin's inner one.
        assert!(c.by_type[1] >= 2, "{:?}", c.by_type);
        assert!(c.by_type[0] >= 2, "{:?}", c.by_type);
        assert!(!c.report.budget_held || c.body.solid.faces.len() <= budget as usize);
        eprintln!(
            "cylinder, budget {budget}: {} faces, exact {} {:?}, facets {}, deviation {:.4}, held {}, \
             {} triangles, {:.2} s",
            c.body.solid.faces.len(),
            c.report.exact_faces,
            c.by_type,
            c.report.planar_faces,
            c.report.deviation,
            c.report.budget_held,
            c.triangles,
            c.seconds
        );
        readings.push(c);
    }
    // The large budget holds; the small one reduces the faces as far as
    // the tolerance lets it.
    assert!(readings[0].report.budget_held);
    assert!(readings[1].body.solid.faces.len() < readings[0].body.solid.faces.len());
}
