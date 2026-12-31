// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored form.

use crate::fixture::{settings, Bench};
use crate::*;
use serde_json::json;

#[test]
fn a_document_reads_back_as_it_was_written() {
    let mut b = Bench::computed();
    let study = b.id("Static.1");
    b.doc.layout.push(Position {
        item: study,
        at: [12.5, -4.0],
    });
    let text = serde_json::to_string_pretty(&b.doc).unwrap();
    let back: Analysis = serde_json::from_str(&text).unwrap();
    assert_eq!(back, b.doc);
    b.doc = back;
    assert_eq!(b.stale(), Vec::<String>::new());
}

/// As in the file, where the document stands beside the name and the
/// properties in one object.
#[test]
fn a_document_reads_back_through_a_flattened_member() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Body {
        name: String,
        #[serde(flatten)]
        analysis: Analysis,
    }
    let mut analysis = Bench::computed().doc;
    let id = (1u64 << 57) + 1;
    let item = analysis.studies[0].id;
    analysis.layout.push(Position {
        item,
        at: [0.5, 1.0],
    });
    let support = &mut analysis.studies[0].conditions[0].supports[0];
    support.reference.insert("body".into(), json!(id));
    let name = "Analysis1".to_owned();
    let body = Body { name, analysis };
    let text = serde_json::to_string(&body).unwrap();
    let back: Body = serde_json::from_str(&text).unwrap();
    assert_eq!(back.analysis, body.analysis);
}

#[test]
fn the_form_of_the_file() {
    let kinds = Kinds::builtin();
    let mut doc = Analysis::new();
    let g = doc.add_geometry("Bracket");
    let uses = Uses {
        geometry: Some(g),
        material: Some(doc.add_material(g)),
        mesh: Some(doc.add_mesh(g)),
    };
    let from = doc.add_study(&kinds, "static", uses).unwrap();
    let to = doc.add_study(&kinds, "frequency", uses).unwrap();
    let feed = Feed::new(from, Quantity::StressState).scaled(1.5);
    doc.link(&kinds, to, feed).unwrap();
    let face = Support {
        label: "Pad.1\\Side.2".into(),
        reference: settings(json!({ "body": 4, "face": "Side.2" })),
    };
    let load = settings(json!({ "pressure": 2.5 }));
    doc.add_condition(&kinds, from, "pressure", "Pressure", vec![face], load)
        .unwrap();
    let expected = json!({
        "geometries": [{ "id": 1, "name": "Bracket" }],
        "materials": [{ "id": 2, "name": "Material.1", "geometry": 1 }],
        "meshes": [{ "id": 3, "name": "Mesh.1", "geometry": 1 }],
        "studies": [
            {
                "id": 4, "name": "Static.1", "kind": "static",
                "geometry": 1, "material": 2, "mesh": 3,
                "conditions": [{
                    "id": 8, "name": "Pressure.1", "kind": "pressure",
                    "supports": [
                        { "label": "Pad.1\\Side.2", "body": 4, "face": "Side.2" }
                    ],
                    "values": { "pressure": 2.5 }
                }],
                "solution": { "id": 5 }
            },
            {
                "id": 6, "name": "Frequency.1", "kind": "frequency",
                "geometry": 1, "material": 2, "mesh": 3,
                "feeds": [{ "from": 4, "what": "stress_state", "scale": 1.5 }],
                "solution": { "id": 7 }
            }
        ],
        "next_id": 9,
        "counters": {
            "Material": 1, "Mesh": 1, "Static": 1, "Frequency": 1, "Pressure": 1
        }
    });
    assert_eq!(serde_json::to_value(&doc).unwrap(), expected);
}

#[test]
fn the_steps_of_a_feed_in_the_file() {
    for (step, form) in [
        (
            StepChoice::Modes { first: 1, last: 6 },
            json!({ "modes": { "first": 1, "last": 6 } }),
        ),
        (StepChoice::Time(2.5), json!({ "time": 2.5 })),
        (StepChoice::Worst, json!("worst")),
    ] {
        let feed = Feed::new(3, Quantity::Modes).at(step);
        let written = serde_json::to_value(feed).unwrap();
        assert_eq!(written["step"], form);
        assert_eq!(serde_json::from_value::<Feed>(written).unwrap(), feed);
    }
}

#[test]
fn every_id_knows_what_it_belongs_to() {
    let b = Bench::new();
    let study = b.doc.study(b.id("Static.1")).unwrap();
    let owned = |kind| Some((kind, study.id));
    assert_eq!(b.doc.item(study.id), owned(ItemKind::Study));
    assert_eq!(b.doc.item(study.solution.id), owned(ItemKind::Solution));
    let condition = study.conditions[0].id;
    assert_eq!(b.doc.item(condition), owned(ItemKind::Condition));
    assert_eq!(b.doc.item(0), None);
}
