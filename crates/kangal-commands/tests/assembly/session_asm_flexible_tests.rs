// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sub-products in a product (docs/design/assembly.md "Flexible
//! sub-assemblies", "Elements inside a sub-product"): a vice with two
//! instances of one jaw, a document of its own, on a table in a fixture.
//! The vice made flexible, its jaw moved by Update; a constraint on one of
//! the two jaws that keeps to it; Explode of the vice; the vice edited in
//! place.

use super::constraint_tests::{bounds, constrain, face, pick, plane, state};
use crate::asm_flexible::inner_id;
use crate::asm_journal::ProductStep;
use crate::command::FieldValue;
use crate::common::products::{insert, pad, rectangle, Disk};
use crate::product::{view_id, ComponentId, Placement};
use crate::session::Session;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};

fn block(x: f64, y: f64, z: f64) -> impl Fn(&mut Session) {
    move |s| pad(s, false, rectangle(DVec2::ZERO, DVec2::new(x, y)), z)
}

/// A fixture on a table with a vice, itself a product: the vice's body
/// 100 x 40 x 20, its jaws (10 x 40 x 15) on top at x = 0 and x = 60; and
/// a cover of the part `Cover` over nothing yet, at the origin.
pub(super) struct Fixture {
    pub ws: Workspace,
    pub vice_doc: DocumentId,
    pub product: DocumentId,
    pub table: ComponentId,
    pub vice: ComponentId,
    pub cover: ComponentId,
    /// The body and the jaws, in the vice's document.
    pub inside: [ComponentId; 3],
}

fn ids(ws: &Workspace, p: DocumentId) -> Vec<ComponentId> {
    ws.components(p).iter().map(|c| c.id).collect()
}

fn place(ws: &mut Workspace, c: ComponentId, at: DVec3) {
    let step = ProductStep::Place {
        components: vec![crate::asm_constraint::Member {
            component: c,
            at: Placement::translation(at),
        }],
    };
    ws.apply_product_step(&step).expect("placed");
    ws.sync_products();
}

pub(super) fn fix(ws: &mut Workspace, c: ComponentId) {
    ws.click_empty();
    ws.click(view_id(c, 0), false);
    assert!(ws.run("asm_fix"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
}

pub(super) fn update(ws: &mut Workspace) {
    ws.click_empty();
    assert!(ws.run("asm_update"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
}

pub(super) fn fixture() -> Fixture {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    let parts: [(&str, Box<dyn Fn(&mut Session)>); 4] = [
        ("Table", Box::new(block(200.0, 100.0, 10.0))),
        ("Body", Box::new(block(100.0, 40.0, 20.0))),
        ("Jaw", Box::new(block(10.0, 40.0, 15.0))),
        ("Cover", Box::new(block(150.0, 80.0, 60.0))),
    ];
    for (name, make) in &parts {
        ws.new_document();
        make(&mut ws);
        disk.save_as.push(format!("/work/{name}.kpart"));
        assert!(ws.run("save"));
        disk.serve(&mut ws);
    }
    assert!(ws.run("new_product"));
    let vice_doc = ws.active_document().unwrap();
    let files = ["/work/Body.kpart", "/work/Jaw.kpart", "/work/Jaw.kpart"];
    assert_eq!(insert(&mut ws, &disk, &files), 3);
    ws.sync_products();
    let inside: [ComponentId; 3] = ids(&ws, vice_doc).try_into().unwrap();
    fix(&mut ws, inside[0]);
    place(&mut ws, inside[1], DVec3::new(0.0, 0.0, 20.0));
    place(&mut ws, inside[2], DVec3::new(60.0, 0.0, 20.0));
    // The second jaw slides on the body: its foot on the body's top, its
    // side flush with the body's side.
    let foot = face(&ws, inside[2], plane(-DVec3::Z, 20.0));
    let top = face(&ws, inside[0], plane(DVec3::Z, 20.0));
    constrain(&mut ws, "asm_contact", foot, top, &[]);
    let side = face(&ws, inside[2], plane(-DVec3::Y, 0.0));
    let flank = face(&ws, inside[0], plane(-DVec3::Y, 0.0));
    constrain(&mut ws, "asm_coincidence", side, flank, &[]);
    disk.save_as.push("/work/Vice.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);

    assert!(ws.run("new_product"));
    let product = ws.active_document().unwrap();
    let files = [
        "/work/Table.kpart",
        "/work/Vice.kproduct",
        "/work/Cover.kpart",
    ];
    assert_eq!(insert(&mut ws, &disk, &files), 3);
    ws.click_empty();
    ws.sync_products();
    let c = ids(&ws, product);
    let mut f = Fixture {
        ws,
        vice_doc,
        product,
        table: c[0],
        vice: c[1],
        cover: c[2],
        inside,
    };
    fix(&mut f.ws, f.table);
    place(&mut f.ws, f.vice, DVec3::new(0.0, 0.0, 10.0));
    f
}

/// An Offset between the second jaw's left side (now at x = `at`) and the
/// table's left side, `by` further than it is.
fn offset_jaw(f: &mut Fixture, at: f64, by: f64) {
    let ws = &mut f.ws;
    ws.click_empty();
    assert!(ws.run("asm_offset"));
    let jaw = face(ws, f.vice, plane(-DVec3::X, at));
    let edge = face(ws, f.table, plane(-DVec3::X, 0.0));
    pick(ws, jaw);
    pick(ws, edge);
    let now = ws
        .dialog()
        .unwrap()
        .iter()
        .find_map(|r| match r.value {
            FieldValue::Length(v) if r.key == "f_asm_offset" => Some(v),
            _ => None,
        })
        .unwrap();
    assert!((now.abs() - at).abs() < 1e-9, "measured {now}");
    ws.set_field("f_asm_offset", FieldValue::Length(now * (at + by) / at));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
}

fn jaw_x(ws: &Workspace, vice: ComponentId, jaw: ComponentId) -> f64 {
    let p = ws.cx.doc.product().unwrap();
    p.world(inner_id(vice, jaw)).unwrap().translation.x
}

#[test]
fn a_flexible_vice_moves_its_jaw_and_leaves_its_document_alone() {
    let mut f = fixture();
    let (vice, jaw) = (f.vice, f.inside[2]);
    fix(&mut f.ws, vice);
    f.ws.click_empty();
    f.ws.click(view_id(vice, 0), false);
    assert!(f.ws.run("asm_flexible"));
    assert!(f.ws.cx.doc.product().unwrap().is_flexible(vice));
    offset_jaw(&mut f, 60.0, 25.0);
    assert_eq!(state(&f.ws, f.product, "Offset.1"), "not_satisfied");
    update(&mut f.ws);
    assert_eq!(state(&f.ws, f.product, "Offset.1"), "satisfied");
    assert!((jaw_x(&f.ws, vice, jaw) - 85.0).abs() < 1e-6);
    // The body and the other jaw stay; the vice's own contact holds.
    let p = f.ws.cx.doc.product().unwrap();
    for (c, at) in [
        (f.inside[0], DVec3::new(0.0, 0.0, 10.0)),
        (f.inside[2], DVec3::new(85.0, 0.0, 30.0)),
    ] {
        let t = p.world(inner_id(vice, c)).unwrap().translation;
        assert!((t - at).length() < 1e-6, "{t}, by hand {at}");
    }
    // The vice's document has its jaw where it was.
    let doc = f.ws.document(f.vice_doc).unwrap();
    let own = doc.cx.doc.product().unwrap().world(jaw).unwrap();
    assert!((own.translation.x - 60.0).abs() < 1e-9);
    // Rigid again: the jaw goes back to where the document has it.
    f.ws.click_empty();
    f.ws.click(view_id(vice, 0), false);
    assert!(f.ws.run("asm_flexible"));
    let p = f.ws.cx.doc.product().unwrap();
    assert!(!p.is_flexible(vice) && p.component(vice).unwrap().inner.is_empty());
    assert!((bounds(&f.ws, vice).1.x - 100.0).abs() < 1e-6);
}

#[test]
fn a_constraint_on_the_second_of_two_jaws_keeps_to_it() {
    let mut f = fixture();
    offset_jaw(&mut f, 60.0, 0.0);
    let p = f.ws.cx.doc.product().unwrap();
    let k = p.constraints.last().unwrap();
    assert_eq!(
        k.elements[0].path,
        [f.inside[2]],
        "by its place in the vice"
    );
    assert_eq!(state(&f.ws, f.product, "Offset.1"), "satisfied");
    // The first jaw leaves the vice: the second is another number in the
    // view now, and still the one constrained.
    assert!(f.ws.activate_document(f.vice_doc));
    f.ws.click_empty();
    f.ws.click(view_id(f.inside[1], 0), false);
    assert!(f.ws.run("delete"));
    assert!(f.ws.activate_document(f.product));
    f.ws.sync_products();
    assert_eq!(state(&f.ws, f.product, "Offset.1"), "satisfied");
}

#[test]
fn explode_opens_the_vice_at_all_levels_and_cancel_closes_it() {
    let mut f = fixture();
    let before = f.ws.cx.doc.product().unwrap().clone();
    f.ws.click_empty();
    assert!(f.ws.run("asm_explode"));
    let p = f.ws.cx.doc.product().unwrap();
    assert!(p.is_flexible(f.vice));
    let at = |c| p.world(inner_id(f.vice, c)).unwrap().translation;
    assert!(
        (at(f.inside[2]) - at(f.inside[1])).length() > 61.0,
        "the jaws go apart"
    );
    // First level: the vice goes as a whole.
    f.ws.set_field(
        "f_explode_depth",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    assert!(!f.ws.cx.doc.product().unwrap().is_flexible(f.vice));
    f.ws.cancel();
    assert_eq!(f.ws.cx.doc.product().unwrap(), &before);
}

#[test]
fn a_double_click_edits_the_vice_in_place_and_goes_back() {
    let mut f = fixture();
    assert!(f.ws.open_component(f.vice));
    f.ws.sync_products();
    assert_eq!(f.ws.active_document(), Some(f.vice_doc));
    assert!(f.ws.in_context());
    let around = |ws: &Workspace| {
        let shapes = &ws.cx.build.shapes;
        shapes
            .iter()
            .filter(|s| crate::product::is_context_item(s.feature))
            .count()
    };
    assert_eq!(around(&f.ws), 2, "the table and the cover are shown");
    // A constraint inside the vice, made with the table around it.
    let head = face(&f.ws, f.inside[1], plane(-DVec3::Z, 20.0));
    let top = face(&f.ws, f.inside[0], plane(DVec3::Z, 20.0));
    constrain(&mut f.ws, "asm_contact", head, top, &[]);
    f.ws.sync_products();
    assert_eq!(around(&f.ws), 2);
    assert!(f.ws.leave_context());
    assert_eq!(f.ws.active_document(), Some(f.product));
    // The body inside the vice, from its row in the fixture's tree.
    assert!(f.ws.open_inside(f.vice, &[f.inside[0]]));
    f.ws.sync_products();
    assert!(f.ws.in_context() && !f.ws.is_product());
    assert_eq!(around(&f.ws), 4, "the jaws too");
}
