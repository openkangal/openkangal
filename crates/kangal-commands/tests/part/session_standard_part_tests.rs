// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standard Part (docs/design/standard-parts.md), driven through the session
//! like a user: a screw in the hole of a plate, a part document of a bearing,
//! saved, opened, changed to another size, and driven by a formula.

use crate::command::FieldValue;
use crate::common::plates::{field, is_cylinder, pad_of, plane_face};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::{SubName, SubRef};
use crate::params::ParamKind;
use crate::session::Session;
use crate::standard_part::library::{self, Choice};
use crate::standard_part::{describe, whole_part, StandardPart};
use glam::{DVec2, DVec3};

fn data(s: &Session, id: FeatureId) -> &StandardPart {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::StandardPart(x) => x,
        k => panic!("not a standard part: {k:?}"),
    }
}

/// The volume of the only body, a sound solid.
fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.build.shapes.len(), 1);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid).unwrap().volume
}

fn volume_of(choice: &Choice) -> f64 {
    let shape = library::shape(choice).unwrap();
    crate::measure::solid_properties(&shape.solid)
        .unwrap()
        .volume
}

fn choose(s: &mut Session, key: &str, name: &str) {
    let FieldValue::Choice { options, .. } = field(s, key) else {
        panic!("{key} is no list")
    };
    let selected = options.iter().position(|o| *o == name).unwrap();
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn accepted(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    s.cx.doc.state.features.last().unwrap().id
}

fn click(s: &mut Session, sub: SubRef) {
    let feature = s.cx.build.shapes[0].feature;
    s.click_sub(feature, sub, false);
    assert_eq!(s.error, None);
}

/// A plate 80 x 50 x 20 with a hole of 9 mm in its middle.
fn drilled() -> Session {
    let mut s = Session::new();
    pad_of(
        &mut s,
        80.0,
        50.0,
        20.0,
        Some((DVec2::new(40.0, 25.0), 4.5)),
    );
    s
}

fn hole(s: &Session) -> SubRef {
    let faces = &s.cx.build.shapes[0].solid.faces;
    SubRef::Face(faces.iter().position(|f| is_cylinder(&f.surface)).unwrap())
}

#[test]
fn a_hole_gives_the_place_and_the_size() {
    let mut s = drilled();
    let plate = volume(&s);
    assert!(s.run("standard_part"));
    choose(&mut s, "f_std_size", "M12");
    let wall = hole(&s);
    click(&mut s, wall);
    let top = plane_face(&s, DVec3::Z, DVec3::new(0.0, 0.0, 20.0));
    click(&mut s, top);
    s.set_field("f_std_length", FieldValue::Length(40.0));
    assert!(s.preview.is_some(), "a preview before OK");
    let id = accepted(&mut s);
    let choice = data(&s, id).choice.clone();
    assert_eq!((choice.size.as_str(), choice.length), ("M8", Some(40.0)));
    // The shank stands in the hole without touching it.
    let (all, screw) = (volume(&s), volume_of(&choice));
    println!("plate {plate}, screw {screw}, both {all}");
    assert!((all - plate - screw).abs() < 1e-6 * all);
    let bounds = s.cx.build.shapes[0].solid.vertices.iter();
    let low = bounds.map(|v| v.z).fold(f64::INFINITY, f64::min);
    assert!((low + 20.0).abs() < 1e-6, "40 mm below the head: {low}");
}

#[test]
fn a_bearing_is_a_part_with_its_material_and_changes_size() {
    let mut s = Session::new();
    assert!(s.run("standard_part"));
    s.set_field_text("f_std_search", "6204");
    let id = accepted(&mut s);
    assert_eq!(whole_part(&s.cx.doc).map(|(f, _)| f), Some(id));
    let body = s.cx.doc.body_of(id).unwrap();
    let material = s.cx.doc.state.materials.of_body(body).unwrap();
    assert_eq!(material.name, "Steel");
    let small = volume(&s);
    let faces = s.cx.build.shapes[0].faces.clone();

    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(data(&t, id), data(&s, id));
    assert_eq!(t.cx.build.shapes[0].faces, faces);

    s.activate(id);
    assert_eq!(s.active_id(), Some("standard_part"));
    choose(&mut s, "f_std_size", "6205");
    s.ok();
    assert_eq!(s.error, None);
    assert!(volume(&s) > small);
    // The bore is the same face, so what refers to it holds.
    let bore = faces.iter().find(|f| f.element.0 < 10_000).unwrap();
    let shape = &s.cx.build.shapes[0];
    assert!(shape.resolve(&SubName::Face(*bore)).is_ok());
    assert!(s.run("undo"));
    assert_eq!(volume(&s), small);
}

#[test]
fn the_length_of_a_beam_is_a_parameter() {
    let mut s = Session::new();
    assert!(s.run("standard_part"));
    s.set_field_text("f_std_search", "ipe 100");
    s.set_field("f_std_length", FieldValue::Length(500.0));
    let id = accepted(&mut s);
    let half = volume(&s);
    s.activate(id);
    s.set_field_formula("f_std_length", "=2 * 500mm").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    let whole = volume(&s);
    println!("500 mm: {half} mm3, 1000 mm: {whole} mm3");
    assert!((whole / half - 2.0).abs() < 1e-9);
}

#[test]
fn what_cannot_be_made_is_said_and_keeps_the_dialog() {
    let mut s = Session::new();
    assert!(s.run("standard_part"));
    s.set_field("f_std_length", FieldValue::Length(9000.0));
    s.ok();
    assert_eq!(s.error, Some("err_std_length"));
    assert_eq!(s.active_id(), Some("standard_part"));
    let said = s.field_text("f_std_designation");
    assert!(said.contains("8 to 200 mm"), "what can be had: {said}");
    assert!(!s.field_text("f_std_state").is_empty());
    s.cancel();
    assert!(whole_part(&s.cx.doc).is_none());
}

/// The bearing follows the shaft: a formula gives its size, and the names of
/// the part document follow the size.
#[test]
fn a_formula_chooses_the_bearing() {
    let mut s = Session::new();
    s.add_parameter(ParamKind::Length, Some("Shaft"), Some("20mm"))
        .unwrap();
    assert!(s.run("standard_part"));
    s.set_field_text("f_std_search", "6204");
    let id = accepted(&mut s);
    // The document is named after the bearing, as a component of a product is.
    let bearing = data(&s, id).choice.clone();
    describe(&mut s.cx.doc.state, None, &bearing);
    let name = s.cx.doc.state.features.last().unwrap().name.clone();
    let size = s.resolve_param(&format!("{name}\\Size")).unwrap();
    s.set_formula(&size, "Shaft").unwrap();
    assert_eq!(data(&s, id).choice.size, "6204");
    let shaft = s.resolve_param("Shaft").unwrap();
    s.set_parameter(&shaft, "24").unwrap();
    // 24 mm is no bore: the next larger of the series.
    assert_eq!(data(&s, id).choice.size, "6205");
    let own = &s.cx.doc.state.properties;
    println!("{:?}", own.part_number);
    assert!(own.part_number.as_deref().unwrap().contains("6205"));
    assert!(volume(&s) > 0.0);
}

/// A formula for the size takes the usual hole and width along; every kind
/// brings a material the library knows.
#[test]
fn an_insert_follows_the_size_of_its_screw() {
    let mut s = Session::new();
    s.add_parameter(ParamKind::Length, Some("Screw"), Some("3mm"))
        .unwrap();
    assert!(s.run("standard_part"));
    s.set_field_text("f_std_search", "heat-set M3");
    let id = accepted(&mut s);
    let body = s.cx.doc.body_of(id).unwrap();
    let material = s.cx.doc.state.materials.of_body(body).unwrap();
    assert_eq!(material.name, "Brass CuZn39Pb3");
    let name = s.cx.doc.state.features.last().unwrap().name.clone();
    let size = s.resolve_param(&format!("{name}\\Size")).unwrap();
    s.set_formula(&size, "Screw").unwrap();
    let screw = s.resolve_param("Screw").unwrap();
    s.set_parameter(&screw, "4").unwrap();
    let choice = &data(&s, id).choice;
    assert_eq!(choice.size, "M4");
    assert_eq!((choice.values["hole"], choice.values["outer"]), (5.3, 6.0));
    for family in library::catalogue::all() {
        let classes = family.classes().iter().map(|c| Some(*c));
        for class in classes.chain([None]) {
            let mut choice = Choice::new(family.about().id, "");
            choice.class = class.map(str::to_owned);
            let made_of = library::data(&choice).unwrap().material.name;
            assert!(crate::material::builtin(made_of).is_some(), "{made_of}");
        }
    }
}
