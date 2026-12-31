// SPDX-License-Identifier: AGPL-3.0-or-later
//! Design in context (docs/design/in-context.md): a cover plate modelled
//! inside the product of a bracket, on the bracket's top face; the plate
//! follows when the bracket moves, and fails when the bracket is deleted
//! until its external reference is isolated.

use crate::common::products::{bracket, id_of, near, new_in, pad, rectangle};
use crate::doc::FeatureKind;
use crate::in_context;
use crate::naming::SubRef;
use crate::product::{self, is_context_item, view_id, Placement};
use crate::reference::{PlaneDef, Resolved};
use crate::session::Session;
use crate::workbench::WorkbenchId;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};

/// The context shape and its face facing +z, highest.
pub(super) fn context_top(s: &Session) -> (crate::doc::FeatureId, usize) {
    let mut best: Option<(crate::doc::FeatureId, usize, f64)> = None;
    for shape in
        s.cx.build
            .shapes
            .iter()
            .filter(|s| is_context_item(s.feature))
    {
        for (i, f) in shape.solid.faces.iter().enumerate() {
            if let Some(p) = f.plane() {
                if p.x.cross(p.y).z > 0.99 && best.is_none_or(|b| p.origin.z > b.2 + 1e-9) {
                    best = Some((shape.feature, i, p.origin.z));
                }
            }
        }
    }
    let (f, i, _) = best.expect("a context face up");
    (f, i)
}

/// The part's own solids, without the context.
pub(super) fn own_bounds(s: &Session) -> (DVec3, DVec3) {
    s.cx.build
        .shapes
        .iter()
        .filter(|s| !is_context_item(s.feature))
        .filter_map(|s| s.mesh.bounds())
        .reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)))
        .expect("a solid of its own")
}

pub(super) fn place(ws: &mut Workspace, product: DocumentId, c: product::ComponentId, at: DVec3) {
    ws.activate_document(product);
    let comp = ws.cx.doc.product_mut().unwrap().component_mut(c).unwrap();
    comp.placement = Placement::translation(at);
    ws.sync_products();
}

#[test]
fn a_cover_made_in_context_on_a_bracket_follows_it_and_isolates_when_it_is_gone() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    let a = new_in(&mut ws, "asm_new_part");
    ws.click(product::root_item(), false);
    let b = new_in(&mut ws, "asm_new_part");
    // The bracket, modelled in place: the part's tree and Part Design,
    // the product's row on top.
    assert!(ws.open_component(a));
    let part1 = ws.active_document().unwrap();
    assert_ne!(part1, top);
    assert!(ws.in_context());
    assert_eq!(ws.context_name(), Some("Product1"));
    assert_eq!(ws.cx.workbench, WorkbenchId::PartDesign);
    bracket(&mut ws);
    assert!(ws.leave_context());
    assert_eq!(ws.active_document(), Some(top));
    assert_eq!(ws.cx.workbench, WorkbenchId::Assembly);
    // The cover's instance 100 mm along x.
    place(&mut ws, top, b, DVec3::new(100.0, 0.0, 0.0));
    assert!(ws.open_component(b));
    let part2 = ws.active_document().unwrap();
    // The bracket is shown in the cover's frame, dimmed, and is not the
    // cover's: the product shows the cover without it.
    let context: Vec<_> = ws
        .cx
        .build
        .shapes
        .iter()
        .filter(|s| is_context_item(s.feature))
        .collect();
    assert_eq!(context.len(), 1);
    let (lo, hi) = context[0].mesh.bounds().unwrap();
    near(lo, DVec3::new(-100.0, 0.0, 0.0));
    near(hi, DVec3::new(-40.0, 40.0, 38.0));
    let shown = ws.visible();
    let at = shown
        .solids
        .iter()
        .position(|s| is_context_item(s.feature))
        .unwrap();
    assert!(shown.solid_looks[at]
        .iter()
        .all(|l| l.opacity <= in_context::CONTEXT_OPACITY));
    // A sketch on the bracket's top face: the face is copied into the
    // cover as an explicit plane in External References.
    assert!(ws.run("sketch"));
    let (f, face) = context_top(&ws);
    ws.click_sub(f, SubRef::Face(face), false);
    assert_eq!(ws.cx.workbench, WorkbenchId::Sketcher);
    let set = id_of(&ws, in_context::SET_NAME);
    let plane = id_of(&ws, "Plane.1");
    assert_eq!(ws.cx.doc.container_of(plane), Some(set));
    let link = in_context::link_of(&ws.cx.doc.feature(plane).unwrap().kind)
        .expect("linked")
        .clone();
    assert_eq!(link.instance, vec![b]);
    assert_eq!(link.source, vec![a]);
    match ws.cx.build.resolved(plane) {
        Some(Resolved::Plane(p)) => assert!((p.origin.z - 38.0).abs() < 1e-9),
        other => panic!("not a plane: {other:?}"),
    }
    rectangle(DVec2::ZERO, DVec2::new(8.0, 10.0))(&mut ws);
    assert!(ws.run("exit_sketch"));
    assert!(ws.run("pad"));
    ws.set_field("f_length", crate::command::FieldValue::Length(5.0));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let (lo, hi) = own_bounds(&ws);
    assert!((lo.z - 38.0).abs() < 1e-6 && (hi.z - 43.0).abs() < 1e-6);
    assert!(ws.cx.doc.is_modified());
    // The same face picked again gives the same reference.
    assert!(ws.run("sketch"));
    let (f, face) = context_top(&ws);
    ws.click_sub(f, SubRef::Face(face), false);
    assert!(ws.run("exit_sketch"));
    assert_eq!(
        ws.cx
            .doc
            .state
            .features
            .iter()
            .filter(|f| in_context::link_of(&f.kind).is_some())
            .count(),
        1
    );
    // A body pick is not a reference: Measure and tree tools copy nothing.
    ws.click_empty();
    // Back to the product; the bracket goes up 10: the cover follows.
    assert!(ws.leave_context());
    place(&mut ws, top, a, DVec3::new(0.0, 0.0, 10.0));
    let s = ws.document(part2).unwrap();
    match &s.cx.doc.feature(plane).unwrap().kind {
        FeatureKind::RefPlane(PlaneDef::Explicit { origin, .. }) => {
            assert!((origin[2] - 48.0).abs() < 1e-9, "{origin:?}")
        }
        other => panic!("{other:?}"),
    }
    let (lo, _) = own_bounds(s);
    assert!((lo.z - 48.0).abs() < 1e-6, "{lo}");
    // The bracket deleted: the cover's plane has no source; Isolate keeps
    // it where it was.
    ws.activate_document(top);
    ws.click(view_id(a, 0), false);
    assert!(ws.run("delete"));
    ws.sync_products();
    let s = ws.document(part2).unwrap();
    assert_eq!(s.cx.build.error(plane), Some("err_ref_external_lost"));
    ws.activate_document(part2);
    let d = ws.update_diagnosis().expect("the window opened");
    assert_eq!(d.rows, vec![plane]);
    assert!(ws.diagnosis_rows()[0].isolatable);
    assert!(ws.diagnosis_isolate());
    assert_eq!(ws.cx.build.error(plane), None);
    assert!(in_context::link_of(&ws.cx.doc.feature(plane).unwrap().kind).is_none());
    // It moved to Isolated External References, made after External
    // References.
    let set = ws.cx.doc.container_of(plane).unwrap();
    assert_eq!(
        ws.cx.doc.feature(set).unwrap().name,
        in_context::ISOLATED_SET_NAME
    );
    let names: Vec<&str> = ws
        .cx
        .doc
        .state
        .features
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    let at = |n: &str| names.iter().position(|m| *m == n).unwrap();
    assert!(
        at(in_context::SET_NAME) < at(in_context::ISOLATED_SET_NAME),
        "{names:?}"
    );
    let (lo, _) = own_bounds(&ws);
    assert!((lo.z - 48.0).abs() < 1e-6);
    // Undo brings the link back (and its failure).
    assert!(ws.run("undo"));
    ws.sync_products();
    assert_eq!(ws.cx.build.error(plane), Some("err_ref_external_lost"));
}

#[test]
fn the_other_components_are_neither_exported_nor_in_the_product_twice() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    let a = new_in(&mut ws, "asm_new_part");
    ws.click(product::root_item(), false);
    let b = new_in(&mut ws, "asm_new_part");
    assert!(ws.open_component(a));
    bracket(&mut ws);
    assert!(ws.leave_context());
    assert!(ws.open_component(b));
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::new(10.0, 10.0)),
        4.0,
    );
    // The cover's bodies to export are its own.
    let bodies = crate::commands::export::part_bodies(&ws.cx);
    assert_eq!(bodies.len(), 1);
    // The product shows each part once.
    ws.activate_document(top);
    ws.sync_products();
    assert_eq!(ws.visible().solids.len(), 2);
    // Closing the product ends the context.
    ws.activate_document(top);
    assert!(ws.run("close"));
    // The new product is modified: Close asks to save it first.
    if ws.confirm == Some("close") {
        ws.answer(crate::session::Answer::No);
    }
    ws.sync_products();
    assert!(ws
        .documents()
        .iter()
        .all(|d| { ws.document(d.id).is_none_or(|s| !s.in_context()) }));
}

/// The cover of the first test, saved: a plate padded on a plane copied
/// from the bracket's top face. The part document and the plane.
fn saved_cover() -> (Session, crate::doc::FeatureId) {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    let a = new_in(&mut ws, "asm_new_part");
    ws.click(product::root_item(), false);
    let b = new_in(&mut ws, "asm_new_part");
    assert!(ws.open_component(a));
    bracket(&mut ws);
    assert!(ws.leave_context());
    place(&mut ws, top, b, DVec3::new(100.0, 0.0, 0.0));
    assert!(ws.open_component(b));
    assert!(ws.run("sketch"));
    let (f, face) = context_top(&ws);
    ws.click_sub(f, SubRef::Face(face), false);
    rectangle(DVec2::ZERO, DVec2::new(8.0, 10.0))(&mut ws);
    assert!(ws.run("exit_sketch"));
    assert!(ws.run("pad"));
    ws.set_field("f_length", crate::command::FieldValue::Length(5.0));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let plane = id_of(&ws, "Plane.1");
    let text = ws.cx.doc.to_json_at(Some("2026-12-09T12:00:00Z"));
    let mut s = Session::new();
    assert!(s.opened(&text, None));
    (s, plane)
}

/// A part with external references opened alone keeps their last place
/// and builds without its product.
#[test]
fn a_part_with_external_references_opens_alone_where_they_were() {
    let (s, plane) = saved_cover();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(!s.in_context());
    let link = in_context::link_of(&s.cx.doc.feature(plane).unwrap().kind).expect("linked");
    assert_eq!(link.instance.len(), 1);
    match s.cx.build.resolved(plane) {
        Some(Resolved::Plane(p)) => assert!((p.origin.z - 38.0).abs() < 1e-9),
        other => panic!("not a plane: {other:?}"),
    }
    let (lo, hi) = own_bounds(&s);
    assert!((lo.z - 38.0).abs() < 1e-6 && (hi.z - 43.0).abs() < 1e-6);
}

/// With the option off, what is taken from another component is a copy
/// that stays where it was.
#[test]
fn an_element_taken_without_a_link_does_not_follow_its_source() {
    use crate::options::{table::KEEP_LINK, RowValue};
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    let a = new_in(&mut ws, "asm_new_part");
    ws.click(product::root_item(), false);
    let b = new_in(&mut ws, "asm_new_part");
    assert!(ws.open_component(a));
    bracket(&mut ws);
    assert!(ws.leave_context());
    assert!(ws.open_component(b));
    let mut options = ws.cx.options.clone();
    options.set(&KEEP_LINK, &RowValue::Flag(false)).unwrap();
    ws.set_options(options);
    assert!(ws.run("sketch"));
    let (f, face) = context_top(&ws);
    ws.click_sub(f, SubRef::Face(face), false);
    assert!(ws.run("exit_sketch"));
    let set = id_of(&ws, in_context::ISOLATED_SET_NAME);
    let plane = id_of(&ws, "Plane.1");
    assert_eq!(ws.cx.doc.container_of(plane), Some(set));
    assert!(in_context::link_of(&ws.cx.doc.feature(plane).unwrap().kind).is_none());
    // The bracket goes up; the plane stays.
    place(&mut ws, top, a, DVec3::new(0.0, 0.0, 50.0));
    let part = ws.components(top)[1].document.unwrap();
    match ws.document(part).unwrap().cx.build.resolved(plane) {
        Some(Resolved::Plane(p)) => assert!((p.origin.z - 38.0).abs() < 1e-9),
        other => panic!("not a plane: {other:?}"),
    }
}

/// A plane 25 above the origin named Seat, and a visible sketch 40 above it.
fn seat_and_sketch(s: &mut Session) -> [crate::doc::FeatureId; 2] {
    let at = |z: f64| {
        FeatureKind::RefPlane(PlaneDef::Explicit {
            origin: [0.0, 0.0, z],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            link: None,
        })
    };
    s.cx.doc.checkpoint();
    let seat = s.cx.doc.add("Plane", at(25.0));
    let high = s.cx.doc.add("Plane", at(40.0));
    s.cx.doc.feature_mut(seat).unwrap().name = "Seat".into();
    s.refresh();
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(high, false);
    rectangle(DVec2::ZERO, DVec2::new(20.0, 10.0))(s);
    let sketch = s.cx.active_sketch.expect("a sketch");
    assert!(s.run("exit_sketch"));
    s.cx.doc.feature_mut(high).unwrap().hidden = true;
    s.refresh();
    [seat, sketch]
}

#[test]
fn a_plane_and_a_sketch_of_another_component_are_seen_and_built_on() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    let a = new_in(&mut ws, "asm_new_part");
    ws.click(product::root_item(), false);
    let b = new_in(&mut ws, "asm_new_part");
    assert!(ws.open_component(a));
    let [seat, _] = seat_and_sketch(&mut ws);
    let source = ws.active_document().unwrap();
    assert!(ws.leave_context());
    place(&mut ws, top, a, DVec3::new(0.0, 0.0, 5.0));
    assert!(ws.open_component(b));
    // The plane and the sketch are shown where they are in the product; the
    // hidden plane is not.
    let shown = ws.visible();
    let of_context: Vec<_> = (shown.elements.iter())
        .filter(|e| is_context_item(e.id))
        .collect();
    assert_eq!(of_context.len(), 1);
    let plane_item = of_context[0].id;
    assert!(
        matches!(of_context[0].geometry, Resolved::Plane(p) if (p.origin.z - 30.0).abs() < 1e-9)
    );
    let sketch = (shown.sketches.iter()).find(|k| is_context_item(k.id));
    let sketch = sketch.expect("the sketch is shown");
    assert!((sketch.plane.origin.z - 45.0).abs() < 1e-9);
    let sketch_item = sketch.id;

    // A sketch on the plane: a linked copy that is called as its source.
    ws.click_empty();
    assert!(ws.run("sketch"));
    ws.click(plane_item, false);
    assert_eq!(ws.cx.workbench, WorkbenchId::Sketcher);
    assert!(ws.run("exit_sketch"));
    let copy = id_of(&ws, "Seat");
    let link = in_context::link_of(&ws.cx.doc.feature(copy).unwrap().kind);
    let link = link.expect("linked").clone();
    assert_eq!((link.feature, &link.element), (seat, &None));
    // One on the sketch's plane.
    ws.click_empty();
    assert!(ws.run("sketch"));
    ws.click(sketch_item, false);
    assert_eq!(ws.cx.workbench, WorkbenchId::Sketcher);
    let height = |ws: &Workspace| {
        let own = ws.visible();
        let own = own.sketches.iter().filter(|k| !is_context_item(k.id));
        own.map(|k| k.plane.origin.z).fold(f64::MIN, f64::max)
    };
    assert!((height(&ws) - 45.0).abs() < 1e-9);
    assert!(ws.run("exit_sketch"));

    // Both follow when the component moves.
    place(&mut ws, top, a, DVec3::new(0.0, 0.0, 15.0));
    assert!(ws.open_component(b));
    match ws.cx.build.resolved(copy) {
        Some(Resolved::Plane(p)) => assert!((p.origin.z - 40.0).abs() < 1e-9),
        other => panic!("not a plane: {other:?}"),
    }
    assert!((height(&ws) - 55.0).abs() < 1e-9);
    // The plane deleted: the copy fails, and says so.
    ws.activate_document(source);
    ws.cx.doc.checkpoint();
    ws.cx.doc.state.features.retain(|f| f.id != seat);
    ws.refresh();
    ws.activate_document(top);
    ws.sync_products();
    assert!(ws.open_component(b));
    assert!(ws.cx.doc.lost_links.iter().any(|l| l.0 == copy));
}
