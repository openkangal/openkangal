// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surfaces and curves out of foreign files, from the file to a solid
//! (docs/design/import.md, "Surfaces, curves and points").

use crate::command::{FieldValue, SelItem};
use crate::common::plates::id_of;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_core::export::step as out;
use kangal_kernel::body::{extract_faces, wire};
use kangal_kernel::brep::Solid;
use kangal_kernel::curve::{Curve, Line};
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::make_box;
use kangal_kernel::transform::Transform;

/// A STEP file of one product with these bodies.
fn file(bodies: Vec<(&str, Solid)>) -> Vec<u8> {
    let part = out::Product {
        part_number: "Supplier".to_owned(),
        bodies: (bodies.into_iter())
            .map(|(name, s)| out::Body::of(name, s))
            .collect(),
        ..Default::default()
    };
    let model = out::Model {
        products: vec![part],
    };
    let made = out::write(&model, &out::Options::default(), "skin.stp");
    made.unwrap().bytes
}

fn cube() -> Solid {
    make_box(&Frame::WORLD, 100.0, 100.0, 100.0).unwrap()
}

/// The cube without its lid, and the lid `raised` above its place.
fn open_and_lid(raised: f64) -> (Solid, Solid) {
    let block = cube();
    let lid = (0..6)
        .find(|&k| {
            let p = block.faces[k].surface.closest(DVec3::splat(50.0)).1;
            (p.z - 100.0).abs() < 1e-9
        })
        .unwrap();
    let rest: Vec<usize> = (0..6).filter(|&k| k != lid).collect();
    let up = Transform::translation(DVec3::Z * raised);
    (
        extract_faces(&block, &rest).unwrap().sheet,
        extract_faces(&block, &[lid])
            .unwrap()
            .sheet
            .transformed(&up),
    )
}

fn shown(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog_row(key).map(|f| f.value)
}

fn faces(s: &Session, id: FeatureId) -> usize {
    s.cx.build.body(id).expect("built").solid.faces.len()
}

#[test]
fn an_open_cube_gets_its_lid_and_becomes_a_solid() {
    let (open, lid) = open_and_lid(0.004);
    let mut s = Session::new();
    let bytes = file(vec![("Open", open), ("Lid", lid)]);
    assert!(s.import_file("skin.stp", &bytes), "{:?}", s.notice_problem);
    let (open, lid) = (id_of(&s, "Open"), id_of(&s, "Lid"));
    assert_eq!((faces(&s, open), faces(&s, lid)), (5, 1));
    let set = s.cx.doc.container_of(open).unwrap();
    assert_eq!(s.cx.doc.feature(set).unwrap().name, "Supplier");
    assert_eq!(s.cx.doc.container_of(lid), Some(set));

    assert!(s.run("gsd_healing"));
    s.click(open, false);
    s.click(lid, false);
    assert_eq!(shown(&s, "f_gsd_heal_pieces"), Some(FieldValue::Count(2)));
    let rows = s.list_rows("f_gsd_heal_faults");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.key == "fault_gap"));
    s.set_field(
        "f_gsd_heal_faults",
        FieldValue::List {
            rows: 0,
            selected: Some(1),
        },
    );
    s.press("f_gsd_heal_take");
    assert_eq!(shown(&s, "f_gsd_heal_pieces"), Some(FieldValue::Count(1)));
    assert!(shown(&s, "f_gsd_heal_volume").is_some());
    assert!(s.list_rows("f_gsd_heal_faults").is_empty());
    s.ok();
    assert_eq!(s.error, None);
    let healed = id_of(&s, "Healing.1");
    assert_eq!(faces(&s, healed), 6);

    let body = s.cx.doc.main_body().unwrap();
    s.cx.doc.set_in_work(body);
    // The skin just made is selected: the box holds it from the start.
    assert_eq!(s.cx.selection, vec![SelItem::Feature(healed)]);
    assert!(s.run("pd_close_surface"));
    s.ok();
    assert_eq!(s.error, None);
    let shapes = s.cx.build.shapes.iter();
    let volume: f64 = shapes
        .filter_map(|b| kangal_kernel::measure::solid_properties(&b.solid))
        .map(|p| p.volume)
        .sum();
    assert!((volume - 1e6).abs() <= 40.0 + 1e-3, "{volume}");
}

#[test]
fn a_skin_and_its_wire_are_saved_and_taken_back_in_one_step() {
    let (open, _) = open_and_lid(0.0);
    let line = Curve::Line(Line::through(DVec3::ZERO, DVec3::X));
    let line = wire(&[(line, [0.0, 7.0])]).unwrap();
    let mut s = Session::new();
    let before = s.cx.doc.state.features.len();
    assert!(s.import_file("a/skin.stp", &file(vec![("Skin", open), ("Axis", line)])));
    let skin = id_of(&s, "Skin");
    match &s.cx.doc.feature(skin).unwrap().kind {
        FeatureKind::DatumShape(x) => assert_eq!(x.source, "skin.stp"),
        other => panic!("{other:?}"),
    }
    let text = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(faces(&t, id_of(&t, "Skin")), 5);
    let axis = t.cx.build.body(id_of(&t, "Axis")).unwrap();
    assert_eq!(axis.solid.edges.len(), 1);
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state.features.len(), before);
}

/// A newer skin takes the place of the old one; a file of a solid does not.
#[test]
fn replace_from_file_takes_a_skin_for_a_skin() {
    let (open, lid) = open_and_lid(0.0);
    let mut s = Session::new();
    assert!(s.import_file("skin.stp", &file(vec![("Skin", open)])));
    let skin = id_of(&s, "Skin");
    s.cx.select_only(skin);
    assert!(s.run("replace_solid"));
    s.cx.file_request = None;
    assert!(!s.import_file("solid.stp", &file(vec![("Block", cube())])));
    assert_eq!(s.notice, Some("err_replace_shape_count"));
    s.cx.select_only(skin);
    assert!(s.run("replace_solid"));
    s.cx.file_request = None;
    assert!(s.import_file("lid.stp", &file(vec![("Lid", lid)])));
    assert_eq!(faces(&s, skin), 1);
}

#[test]
fn a_file_of_a_skin_opens_as_a_part() {
    let (open, _) = open_and_lid(0.0);
    let mut ws = Workspace::new();
    assert!(ws.open_foreign("skin.stp", &file(vec![("Skin", open)])));
    let s = ws.active().unwrap();
    assert_eq!(s.cx.doc.state.name, "Supplier");
    assert_eq!(faces(s, id_of(s, "Skin")), 5);
}
