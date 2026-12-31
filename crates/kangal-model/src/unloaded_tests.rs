// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boxes of what is not loaded, the rule that says which ones are, and the
//! file.

use super::*;
use crate::doc::Document;
use crate::product::{Link, LinkKind, Placement};
use crate::test_support::product_schema_errors;
use glam::DMat3;

fn link(name: &str) -> Link {
    Link {
        id: name.to_lowercase(),
        kind: LinkKind::Part,
        name: name.into(),
        part_number: None,
        path: None,
        revision: None,
        extra: Default::default(),
    }
}

fn cube(side: f64) -> Card {
    Card {
        bounds: Some([[0.0; 3], [side; 3]]),
        mass: Some(side),
        ..Card::default()
    }
}

/// A case of 100, a bolt of 10 beside it at 150 and one far off at 1000, and
/// a seal nothing is known of.
fn pump() -> (Product, [ComponentId; 4]) {
    let mut p = Product::new();
    let mut put = |name: &str, x: f64| {
        let at = Placement::translation(DVec3::X * x);
        p.insert_document(None, link(name), at).unwrap()
    };
    let ids = [
        put("Case", 0.0),
        put("Bolt", 150.0),
        put("Bolt", 1000.0),
        put("Seal", 5000.0),
    ];
    p.cards.insert("case".into(), cube(100.0));
    p.cards.insert("bolt".into(), cube(10.0));
    (p, ids)
}

fn unloaded(p: &Product, asked: &Loading) -> Vec<ComponentId> {
    let changes = p.loading(asked).unwrap();
    changes.into_iter().filter(|c| c.1).map(|c| c.0).collect()
}

#[test]
fn a_turned_box_is_never_too_small() {
    let b = [[-1.0, -2.0, -3.0], [1.0, 2.0, 3.0]];
    let turned = DMat3::from_rotation_z(std::f64::consts::FRAC_PI_4);
    let at = Transform::from_parts(turned, DVec3::new(10.0, 0.0, 0.0)).unwrap();
    let m = moved(&b, &at);
    let reach = 3.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert!((m[0][0] - (10.0 - reach)).abs() < 1e-12);
    assert!((m[1][1] - reach).abs() < 1e-12 && (m[1][2] - 3.0).abs() < 1e-12);
    for c in corners(&b, &at) {
        assert!((0..3).all(|k| c[k] >= m[0][k] - 1e-12 && c[k] <= m[1][k] + 1e-12));
    }
}

#[test]
fn boxes_are_apart_by_the_corner_between_them() {
    let a = [[0.0; 3], [1.0; 3]];
    let b = [[4.0, 5.0, 0.0], [6.0, 6.0, 1.0]];
    assert_eq!(apart(&a, &b), 5.0);
    assert_eq!(apart(&b, &a), 5.0);
    assert_eq!(apart(&a, &a), 0.0);
}

#[test]
fn a_rule_keeps_what_meets_it_and_what_is_not_known() {
    let (p, [case, near, far, seal]) = pump();
    let by = |rule: LoadRule| unloaded(&p, &Loading::Rule(rule));
    let size = LoadRule {
        size: Some(50.0),
        ..LoadRule::default()
    };
    assert_eq!(by(size), [near, far]);
    let within = |distance| LoadRule {
        near: Some(Near {
            of: vec![case],
            distance,
        }),
        ..LoadRule::default()
    };
    // The case ends at 100, the bolt begins at 150.
    assert_eq!(by(within(50.0)), [far]);
    assert_eq!(by(within(49.9)), [near, far]);
    let name = LoadRule {
        name: "bolt".into(),
        ..LoadRule::default()
    };
    assert_eq!(by(name), [case, seal]);
    // The seal takes one of the two places.
    let most = LoadRule {
        most: Some(2),
        ..LoadRule::default()
    };
    assert_eq!(by(most), [near, far]);
    let unknown = LoadRule {
        near: Some(Near {
            of: vec![seal],
            distance: 1.0,
        }),
        ..LoadRule::default()
    };
    let refused = p.loading(&Loading::Rule(unknown));
    assert_eq!(refused, Err("err_asm_loading_near"));
}

#[test]
fn a_document_rests_when_none_of_its_instances_is_loaded() {
    let (mut p, [_, near, far, _]) = pump();
    p.component_mut(near).unwrap().unloaded = true;
    assert!(p.resting_documents().is_empty());
    p.component_mut(far).unwrap().unloaded = true;
    assert!(p.resting_documents().contains("bolt"));
    let all = p.loading(&Loading::All).unwrap();
    assert_eq!(all, [(near, false), (far, false)]);
}

#[test]
fn a_constraint_rests_while_a_side_is_not_loaded_and_a_fix_does_not() {
    use crate::asm_constraint::{ConstraintKind, ElementRef, Orientation};
    use crate::asm_datum::Datum;
    use crate::reference::FramePart;
    let (mut p, [case, near, ..]) = pump();
    let fix = p.add_constraint(p.fix_here(near), Vec::new());
    let side = |component| ElementRef {
        component,
        path: Vec::new(),
        name: Datum {
            feature: None,
            part: Some(FramePart::Origin),
        }
        .into(),
    };
    let orientation = Orientation::default();
    let kind = ConstraintKind::Coincidence { orientation };
    let on = p.add_constraint(kind, vec![side(case), side(near)]);
    let rests = |p: &Product, k| p.rests(p.constraint(k).unwrap());
    assert!(!rests(&p, on));
    p.component_mut(near).unwrap().unloaded = true;
    assert!(rests(&p, on) && !rests(&p, fix));
}

#[test]
fn the_file_keeps_the_cards_and_fits_the_schema() {
    let (mut p, [_, near, ..]) = pump();
    p.component_mut(near).unwrap().unloaded = true;
    p.load_rule = Some(LoadRule {
        name: "bolt".into(),
        size: Some(5.0),
        near: Some(Near {
            of: vec![near],
            distance: 2.0,
        }),
        most: Some(3),
    });
    let card = p.cards.get_mut("bolt").unwrap();
    card.description = "Bolt M10".into();
    card.nomenclature = "Bolt".into();
    card.revision = "A".into();
    card.material = "Steel".into();
    card.custom.insert("Supplier".into(), "Any".into());
    let mut doc = Document::new_product("Pump".into());
    doc.state.product = Some(p.into());
    let text = doc.to_json_at(None);
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(product_schema_errors(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.state.product, doc.state.product);
}
