// SPDX-License-Identifier: AGPL-3.0-or-later
//! Links between parts in depth (docs/design/in-context.md): a copy that keeps
//! its place, a ring that is not followed, elements offered by a name, and a
//! round edge taken as a curve.

use super::constraint_tests::{constrain, face, plane};
use super::in_context_tests::{context_top, own_bounds, place};
use crate::command::FieldValue;
use crate::common::products::{block, circle, id_of, new_in, pad, rectangle};
use crate::doc::{FeatureId, FeatureKind};
use crate::in_context::{self, CopyAs, LinkState, Offers};
use crate::naming::{SubName, SubRef};
use crate::product::{self, is_context_item, ComponentId, Source};
use crate::reference::Resolved;
use crate::session::Session;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};

/// A product of two parts: `make` models the first, the second is empty.
struct Two {
    ws: Workspace,
    top: DocumentId,
    a: ComponentId,
    b: ComponentId,
    first: DocumentId,
}

fn two(make: fn(&mut Session)) -> Two {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    let a = new_in(&mut ws, "asm_new_part");
    ws.click(product::root_item(), false);
    let b = new_in(&mut ws, "asm_new_part");
    assert!(ws.open_component(a));
    make(&mut ws);
    let first = ws.active_document().unwrap();
    assert!(ws.leave_context());
    Two {
        ws,
        top,
        a,
        b,
        first,
    }
}

/// In the part edited: a pad 5 high on the highest face of the other part. The
/// document and the copied plane.
fn cover(ws: &mut Workspace, b: ComponentId) -> (DocumentId, FeatureId) {
    assert!(ws.open_component(b));
    let part = ws.active_document().unwrap();
    assert!(ws.run("sketch"));
    let (f, top) = context_top(ws);
    ws.click_sub(f, SubRef::Face(top), false);
    rectangle(DVec2::ZERO, DVec2::new(8.0, 10.0))(ws);
    assert!(ws.run("exit_sketch"));
    assert!(ws.run("pad"));
    ws.set_field("f_length", FieldValue::Length(5.0));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let linked = |f: &&crate::doc::Feature| in_context::link_of(&f.kind).is_some();
    let copy = ws.cx.doc.state.features.iter().find(linked);
    (part, copy.expect("a copy").id)
}

fn height(ws: &Workspace, part: DocumentId, plane: FeatureId) -> f64 {
    match ws.document(part).unwrap().cx.build.resolved(plane) {
        Some(Resolved::Plane(p)) => p.origin.z,
        other => panic!("not a plane: {other:?}"),
    }
}

/// External References on the first row of the part: `way` and OK.
fn choose(ws: &mut Workspace, part: DocumentId, way: usize) {
    ws.activate_document(part);
    assert!(ws.run("external_links"));
    let list = FieldValue::List {
        rows: 1,
        selected: Some(0),
    };
    ws.set_field("f_links_list", list);
    let choice = FieldValue::Choice {
        options: &[],
        selected: way,
    };
    ws.set_field("f_links_way", choice);
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
}

#[test]
fn a_copy_that_keeps_its_place_says_that_the_source_moved() {
    let mut t = two(block);
    let (part, plane) = cover(&mut t.ws, t.b);
    let state = |ws: &Workspace| ws.document(part).unwrap().cx.doc.link_state(plane);
    assert_eq!(state(&t.ws), LinkState::Current);
    choose(&mut t.ws, part, 1);
    place(&mut t.ws, t.top, t.a, DVec3::new(0.0, 0.0, 7.0));
    assert!((height(&t.ws, part, plane) - 10.0).abs() < 1e-9);
    assert_eq!(state(&t.ws), LinkState::Newer);
    // It follows again: at once where the source is.
    choose(&mut t.ws, part, 0);
    assert!((height(&t.ws, part, plane) - 17.0).abs() < 1e-9);
    assert_eq!(state(&t.ws), LinkState::Current);
    // Frozen with its source gone: it does not fail.
    choose(&mut t.ws, part, 1);
    t.ws.activate_document(t.top);
    t.ws.click(product::view_id(t.a, 0), false);
    assert!(t.ws.run("delete"));
    t.ws.sync_products();
    assert_eq!(state(&t.ws), LinkState::Lost("err_ref_external_lost"));
    assert_eq!(
        t.ws.document(part).unwrap().cx.build.error(plane),
        None,
        "a copy that keeps its place needs no source"
    );
    // Cut: an ordinary plane, in one step that undo takes back.
    choose(&mut t.ws, part, 2);
    let kind = |ws: &Workspace| ws.cx.doc.feature(plane).unwrap().kind.clone();
    assert!(in_context::link_of(&kind(&t.ws)).is_none());
    assert!(t.ws.run("undo"));
    assert!(in_context::link_of(&kind(&t.ws)).is_some_and(|l| l.frozen));
}

/// A pad stands on a block, and the block is then laid on top of that very
/// pad: followed, both would climb for ever.
#[test]
fn a_ring_through_a_place_is_not_followed() {
    let mut t = two(block);
    let (part, plane_id) = cover(&mut t.ws, t.b);
    // The part with the pad is held: the block moves.
    t.ws.activate_document(t.top);
    t.ws.click_empty();
    t.ws.click(product::view_id(t.b, 0), false);
    assert!(t.ws.run("asm_fix"));
    assert!((height(&t.ws, part, plane_id) - 10.0).abs() < 1e-9);
    t.ws.sync_products();
    t.ws.activate_document(t.top);
    let under = face(&t.ws, t.a, plane(-DVec3::Z, 0.0));
    let over = face(&t.ws, t.b, plane(DVec3::Z, 15.0));
    constrain(&mut t.ws, "asm_contact", under, over, &[]);
    for _ in 0..3 {
        t.ws.run("asm_update");
        t.ws.sync_products();
    }
    let doc = &t.ws.document(part).unwrap().cx.doc;
    let LinkState::Ring(way) = doc.link_state(plane_id) else {
        panic!("{:?}", doc.link_state(plane_id));
    };
    assert!(way.contains("Pad.1"), "{way}");
    let FeatureKind::RefPlane(crate::reference::PlaneDef::Explicit { origin, .. }) =
        &doc.feature(plane_id).unwrap().kind
    else {
        panic!("no plane");
    };
    assert!((origin[2] - 10.0).abs() < 1e-9, "{origin:?}");
    let build = &t.ws.document(part).unwrap().cx.build;
    assert_eq!(build.error(plane_id), Some("err_ref_external_ring"));
    // Held where it is, the ring is open and the part is whole.
    choose(&mut t.ws, part, 1);
    let s = t.ws.document(part).unwrap();
    assert_eq!(s.cx.build.error(plane_id), None);
    let (lo, hi) = own_bounds(s);
    assert!((lo.z - 10.0).abs() < 1e-6 && (hi.z - 15.0).abs() < 1e-6);
}

/// The highest face of the part's main body, by name.
fn top_name(s: &Session) -> (FeatureId, SubName) {
    let (feature, at) = crate::common::products::top_face(s);
    let shape = s.cx.build.shape(feature).unwrap();
    (feature, shape.name_of(SubRef::Face(at)))
}

fn offers_of(s: &Session, name: &str) -> Offers {
    let (feature, element) = top_name(s);
    let mut offers = Offers::default();
    assert!(offers.add(name, feature, Some(element)));
    offers
}

#[test]
fn a_part_that_offers_only_some_elements_gives_no_others() {
    let mut t = two(block);
    // Offered in the dialog.
    t.ws.activate_document(t.first);
    t.ws.click_empty();
    assert!(t.ws.run("offered_elements"));
    let (feature, at) = crate::common::products::top_face(&t.ws);
    t.ws.click_sub(feature, SubRef::Face(at), false);
    t.ws.set_field_text("f_offers_name", "Seat");
    t.ws.press("f_offers_add");
    assert!(t.ws.error.is_none(), "{:?}", t.ws.error);
    t.ws.set_field("f_offers_only", FieldValue::Bool(true));
    t.ws.ok();
    let offers = t.ws.cx.doc.state.offers.clone();
    assert!(offers.only);
    assert_eq!(offers.list, offers_of(&t.ws, "Seat").list);
    // The face below is refused with a reason; the seat is taken and knows by
    // what name.
    t.ws.activate_document(t.top);
    assert!(t.ws.open_component(t.b));
    assert!(t.ws.run("sketch"));
    let (f, _) = context_top(&t.ws);
    let shape = t.ws.cx.build.shape(f).unwrap();
    let is_low = |k: &kangal_kernel::brep::Face| k.plane().is_some_and(|p| p.origin.z < 1e-9);
    let low = shape.solid.faces.iter().position(is_low).unwrap();
    t.ws.click_sub(f, SubRef::Face(low), false);
    assert_eq!(t.ws.error, Some("err_ref_external_only"));
    t.ws.cancel();
    assert!(t.ws.leave_context());
    let (_, copy) = cover(&mut t.ws, t.b);
    let kind = &t.ws.cx.doc.feature(copy).unwrap().kind;
    let link = in_context::link_of(kind).unwrap();
    assert_eq!(link.offer.as_ref().map(|o| o.name.as_str()), Some("Seat"));
    assert_eq!(t.ws.cx.doc.feature(copy).unwrap().name, "Seat");
}

/// Another part in the place of the first: 24 high in place of 10. The seat is
/// found by its name, and lost when the new part offers none of that name.
#[test]
fn an_offered_seat_survives_the_swap_of_its_part() {
    for name in ["Seat", "Foot"] {
        let mut t = two(block);
        t.ws.activate_document(t.first);
        let offers = offers_of(&t.ws, "Seat");
        t.ws.cx.doc.state.offers = offers;
        t.ws.activate_document(t.top);
        let (part, copy) = cover(&mut t.ws, t.b);
        assert!(t.ws.leave_context());
        // The other part, first a component of its own.
        t.ws.click(product::root_item(), false);
        let c = new_in(&mut t.ws, "asm_new_part");
        assert!(t.ws.open_component(c));
        let side = DVec2::new(30.0, 30.0);
        pad(&mut t.ws, false, rectangle(DVec2::ZERO, side), 24.0);
        let offers = offers_of(&t.ws, name);
        t.ws.cx.doc.state.offers = offers;
        assert!(t.ws.leave_context());
        let p = t.ws.cx.doc.product_mut().unwrap();
        let other: Source = p.component(c).unwrap().source.clone();
        p.component_mut(t.a).unwrap().source = other;
        t.ws.sync_products();
        if name == "Seat" {
            assert!((height(&t.ws, part, copy) - 24.0).abs() < 1e-9);
        } else {
            let s = t.ws.document(part).unwrap();
            assert_eq!(s.cx.build.error(copy), Some("err_ref_external_offer"));
        }
    }
}

/// The rim of a round block, radius 6: neither a line nor a point, so it comes
/// as a curve, 2 π 6 long, and follows when the block moves.
#[test]
fn a_round_edge_of_another_part_is_taken_as_a_curve() {
    let round = |s: &mut Session| pad(s, false, circle(DVec2::ZERO, 6.0), 10.0);
    let mut t = two(round);
    assert!(t.ws.open_component(t.b));
    let part = t.ws.active_document().unwrap();
    assert!(t.ws.run("gsd_extrude"));
    let mut shapes = t.ws.cx.build.shapes.iter();
    let shape = shapes.find(|s| is_context_item(s.feature)).unwrap();
    let is_rim = |e: &kangal_kernel::brep::Edge| {
        let z = |k: f64| e.eval(e.t0 + (e.t1 - e.t0) * k).z;
        [0.0, 0.3, 0.7].iter().all(|k| (z(*k) - 10.0).abs() < 1e-9)
    };
    let (f, rim) = (
        shape.feature,
        shape.solid.edges.iter().position(is_rim).unwrap(),
    );
    t.ws.click_sub(f, SubRef::Edge(rim), false);
    assert!(t.ws.error.is_none(), "{:?}", t.ws.error);
    t.ws.cancel();
    let copy = id_of(&t.ws, "Curve.1");
    let middle = |ws: &Workspace| {
        let doc = &ws.document(part).unwrap().cx.doc;
        let kind = &doc.feature(copy).unwrap().kind;
        assert_eq!(CopyAs::of(kind), CopyAs::Curves);
        let FeatureKind::DatumShape(x) = kind else {
            panic!("no curve");
        };
        let solid = x.shape.solid().unwrap();
        let long = |e: usize| kangal_kernel::measure::edge_length(&solid.edges[e]).value;
        let long: f64 = (0..solid.edges.len()).map(long).sum();
        assert!((long - 37.699112).abs() < 1e-5, "{long}");
        let e = &solid.edges[0];
        e.eval(e.t0).z
    };
    assert!((middle(&t.ws) - 10.0).abs() < 1e-9);
    place(&mut t.ws, t.top, t.a, DVec3::new(3.0, 0.0, 2.0));
    assert!((middle(&t.ws) - 12.0).abs() < 1e-9);
}
