// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is missing, and the stamps.

use crate::fixture::{face, settings, Bench};
use crate::stamp::{canonical, digest};
use crate::*;
use serde_json::{json, Value};

fn missing(b: &Bench, name: &str) -> Vec<Missing> {
    match b.status(name) {
        Status::Incomplete(m) => m,
        other => panic!("{name} is {other:?}"),
    }
}

#[test]
fn a_new_study_says_all_it_misses() {
    let mut b = Bench::new();
    let id = b
        .doc
        .add_study(&b.kinds, "static", Uses::default())
        .unwrap();
    let all = [
        Missing::Geometry,
        Missing::Mesh,
        Missing::Material,
        Missing::Restraint,
    ];
    assert_eq!(missing(&b, "Static.5"), all);
    let solution = b.doc.study(id).unwrap().solution.id;
    let states = b.states();
    assert_eq!(states.status(solution), states.status(id));
    assert_eq!(states.stamp(id), None);
    // A free part vibrates; it needs no restraint.
    b.doc
        .add_study(&b.kinds, "frequency", Uses::default())
        .unwrap();
    assert_eq!(missing(&b, "Frequency.3"), all[..3]);
}

#[test]
fn a_part_that_is_not_there_makes_all_on_it_incomplete() {
    let mut b = Bench::computed();
    let cover = b.id("Cover");
    b.known.geometries.get_mut(&cover).unwrap().shape = Err("cover.kpart not found".into());
    let why = Missing::Shape("cover.kpart not found".into());
    for name in ["Cover", "Mesh.2", "Static.4"] {
        assert_eq!(missing(&b, name), [why.clone()], "{name}");
    }
    assert_eq!(b.stale(), ["Mesh.2", "Static.4"]);
}

#[test]
fn a_material_misses_only_what_is_read() {
    let mut b = Bench::new();
    b.property(property::DENSITY, Value::Null);
    let body = "PartBody".to_owned();
    let property = property::DENSITY.to_owned();
    let density = [Missing::Property { body, property }];
    assert_eq!(missing(&b, "Static.2"), density);
    assert_eq!(missing(&b, "Frequency.1"), density);
    assert_eq!(b.status("Static.1"), Status::OutOfDate(Why::NeverComputed));
    // What feeds on nothing incomplete is not held up by it.
    assert_eq!(
        b.status("Static.3"),
        Status::Waiting(vec![b.id("Thermal.1")])
    );
}

#[test]
fn conditions_say_what_they_miss_unless_switched_off() {
    let mut b = Bench::new();
    let id = b.id("Pressure.1");
    b.known.lost.insert(id, vec!["Pad.1\\Side.2".into()]);
    b.doc.condition_mut(id).unwrap().values.clear();
    let condition = id;
    let expected = [
        Missing::Lost {
            condition,
            label: "Pad.1\\Side.2".into(),
        },
        Missing::Value {
            condition,
            value: "pressure".into(),
        },
    ];
    assert_eq!(missing(&b, "Static.1"), expected);
    b.doc.condition_mut(id).unwrap().supports.clear();
    assert_eq!(missing(&b, "Static.1")[0], Missing::Support(id));
    b.doc.condition_mut(id).unwrap().active = false;
    assert_eq!(b.status("Static.1"), Status::OutOfDate(Why::NeverComputed));
    // A clamp that is switched off holds nothing.
    let clamp = b.id("Clamp.1");
    b.doc.condition_mut(clamp).unwrap().active = false;
    assert_eq!(missing(&b, "Static.1"), [Missing::Restraint]);
}

#[test]
fn a_heated_static_needs_its_reference_temperature() {
    let mut b = Bench::new();
    let id = b.id("Static.3");
    b.doc.study_mut(id).unwrap().options.clear();
    let reference = Missing::Option("reference_temperature".into());
    assert_eq!(missing(&b, "Static.3"), [reference]);
}

#[test]
fn unusable_modes_and_modes_not_computed_are_named() {
    let mut b = Bench::new();
    let id = b.id("Frequency.1");
    for bad in [json!(0), json!(2.5), json!(-3), json!("six")] {
        let options = &mut b.doc.study_mut(id).unwrap().options;
        options.insert("modes".into(), bad);
        assert_eq!(
            missing(&b, "Frequency.1"),
            [Missing::Option("modes".into())]
        );
    }
}

#[test]
fn a_lost_face_of_a_local_size_holds_up_the_mesh_and_its_studies() {
    let mut b = Bench::computed();
    let mesh = b.id("Mesh.2");
    let id = b.doc.take_id();
    b.doc.mesh_mut(mesh).unwrap().local.push(Condition {
        id,
        name: "Local Size.1".into(),
        kind: "local_size".into(),
        supports: vec![face(9)],
        values: settings(json!({ "size": 0.5 })),
        active: true,
    });
    b.known.lost.insert(id, vec!["Pad.1\\Side.9".into()]);
    assert_eq!(missing(&b, "Mesh.2").len(), 1);
    assert_eq!(b.status("Static.4"), Status::Waiting(vec![mesh]));
}

#[test]
fn the_digest_is_fnv_1a_of_128_bits() {
    // The reference values of the published algorithm.
    assert_eq!(digest(""), "6c62272e07bb014262b821756295c58d");
    assert_eq!(digest("a"), "d228cb696f1a8caf78912b704e4a8964");
}

#[test]
fn equal_values_read_the_same_and_large_ids_keep_every_digit() {
    let a: Value = serde_json::from_str(r#"{"b": 2.0, "a": [1, -0.0], "c": null}"#).unwrap();
    let b: Value = serde_json::from_str(r#"{"a": [1.0, 0], "b": 2}"#).unwrap();
    assert_eq!(canonical(&a), r#"{"a":[1,0],"b":2}"#);
    assert_eq!(canonical(&a), canonical(&b));
    let id = (1_u64 << 57) + 1;
    assert_eq!(canonical(&json!(id)), id.to_string());
    let next = 0.1_f64.next_up();
    assert_ne!(canonical(&json!(0.1)), canonical(&json!(next)));
    assert_eq!(canonical(&json!("a\nb")), r#""a\nb""#);
}

#[test]
fn the_order_of_conditions_and_faces_does_not_count_but_their_number_does() {
    let b = Bench::new();
    let id = b.id("Static.1");
    let stamp = |b: &Bench| b.states().stamp(id).unwrap().to_owned();
    let before = stamp(&b);
    let mut turned = b.clone();
    turned.doc.study_mut(id).unwrap().conditions.reverse();
    assert_eq!(stamp(&turned), before);
    let mut faces = b.clone();
    let load = faces.id("Pressure.1");
    let supports = |b: &mut Bench, list: &[u64]| {
        let list = list.iter().map(|n| face(*n)).collect();
        b.doc.condition_mut(load).unwrap().supports = list;
    };
    supports(&mut faces, &[2, 5]);
    let two = stamp(&faces);
    assert_ne!(two, before);
    supports(&mut faces, &[5, 2, 5]);
    assert_eq!(stamp(&faces), two);
    let mut twice = b.clone();
    let pressure = json!({ "pressure": 2.5 });
    twice.condition("Static.1", "pressure", "Pressure", 2, pressure);
    assert_ne!(stamp(&twice), before);
}
