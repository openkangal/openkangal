// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fills whose cells are turned and moved, and the denser minimal surfaces
//! (docs/design/general-options.md, "Generative Texture").

use crate::command::{split_more, FieldValue};
use crate::common::plates::{id_of, pad_of, v};
use crate::doc::{FeatureId, FeatureKind};
use crate::implicit::{ImplicitBody, PLACEMENT};
use crate::session::Session;

fn implicit(s: &Session, id: FeatureId) -> &ImplicitBody {
    match s.cx.doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::Implicit(x)) => x,
        _ => panic!("not an implicit body"),
    }
}

fn volume(s: &Session, id: FeatureId) -> f64 {
    let made = crate::implicit::made_of(&s.cx.build, id).unwrap();
    assert!(made.topology.is_watertight(), "{:?}", made.topology);
    made.volume()
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    let options = &[];
    s.set_field(key, FieldValue::Choice { options, selected });
}

/// A bearing plate with a bore, filled with I-WP cells that are then stood
/// on their corner: the skin and about the same weight stay, a formula
/// target is there, and Undo takes the turn back.
#[test]
fn a_fill_with_turned_cells_keeps_its_skin_and_its_weight() {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 40.0, 20.0, Some((v(20.0, 20.0), 6.0)));
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("gt_tpms_fill"));
    s.click(body, false);
    choose(&mut s, "f_gt_type", 3);
    s.set_field("f_gt_cell", FieldValue::Length(12.0));
    s.set_field("f_gt_wall", FieldValue::Length(1.0));
    s.set_field("f_gt_skin", FieldValue::Length(1.5));
    let rows = s.dialog().unwrap();
    assert!(split_more(&rows).1.iter().any(|f| f.key == "f_gt_turn_x"));
    s.ok();
    assert_eq!(s.error, None);
    let fill = id_of(&s, "TPMS Fill.1");
    assert!(implicit(&s, fill).graph.contains("iwp@1"));
    assert_eq!(implicit(&s, fill).param("TurnX"), None);
    let plain = volume(&s, fill);

    s.activate(fill);
    s.set_field("f_gt_turn_x", FieldValue::Angle(45_f64.to_radians()));
    s.set_field("f_gt_turn_y", FieldValue::Angle(35.26_f64.to_radians()));
    s.set_field("f_gt_shift_z", FieldValue::Length(3.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let x = implicit(&s, fill);
    assert!(PLACEMENT.iter().all(|n| x.param(n).is_some()));
    assert!(x.graph.contains("rotate@1"), "{}", x.graph);
    let turned = volume(&s, fill);
    assert!((turned / plain - 1.0).abs() < 0.08, "{turned} vs {plain}");
    assert_ne!(turned, plain);

    // The turn is a parameter: a value from outside drives it.
    let target = crate::params::ParamRef::feature(fill, "TurnX".to_string());
    s.set_parameter_value(&target, 0.2).unwrap();
    assert_ne!(volume(&s, fill), turned);
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    assert!((volume(&s, fill) - plain).abs() < 1e-6);
}
