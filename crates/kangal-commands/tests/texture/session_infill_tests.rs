// SPDX-License-Identifier: AGPL-3.0-or-later
//! Infill (docs/design/infill.md), driven like a user: every pattern, the
//! density that came out, skins, a wall that changes, save and reopen.

use crate::command::FieldValue;
use crate::common::plates::{field, id_of, pad_of};
use crate::doc::FeatureKind;
use crate::implicit::{made_of, InfillPattern};
use crate::session::Session;

fn block() -> Session {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 40.0, 20.0, None);
    assert_eq!(s.cx.build.errors, vec![]);
    assert!(s.run("gt_infill"));
    s
}

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    let options = &[];
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn skins(s: &mut Session, sizes: [f64; 3]) {
    for (key, v) in ["f_gt_skin_side", "f_gt_skin_top", "f_gt_skin_bottom"]
        .into_iter()
        .zip(sizes)
    {
        length(s, key, v);
    }
}

fn reading(s: &Session, key: &str) -> f64 {
    match field(s, key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key}: {other:?}"),
    }
}

#[test]
fn a_block_is_filled_to_the_density_asked_for() {
    let mut s = block();
    s.set_field("f_gt_density", FieldValue::Number(25.0));
    length(&mut s, "f_gt_wall", 1.0);
    for (n, pattern) in InfillPattern::ALL.into_iter().enumerate() {
        choose(&mut s, "f_gt_type", n);
        assert_eq!(s.error, None, "{pattern:?}");
        let inside = reading(&s, "f_gt_share_inside");
        let part = reading(&s, "f_gt_share_part");
        assert!(part > inside && part < 100.0, "{pattern:?}: {part}");
        if pattern == InfillPattern::Tree {
            assert!(inside > 0.3 && inside < 15.0, "{pattern:?}: {inside}");
        } else {
            // A few cells across: the edge of the block counts.
            assert!((inside - 25.0).abs() < 6.0, "{pattern:?}: {inside}");
        }
    }
    // Set by the cell: it goes on from what the density gave.
    choose(&mut s, "f_gt_type", 1);
    let used = reading(&s, "f_gt_cell_used");
    choose(&mut s, "f_gt_size_by", 1);
    match field(&s, "f_gt_cell") {
        FieldValue::Length(cell) => assert!((cell - used).abs() < 0.01, "{cell} {used}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_infill_is_made_kept_and_opened_again() {
    let mut s = block();
    choose(&mut s, "f_gt_type", 4);
    s.set_field("f_gt_density", FieldValue::Number(30.0));
    length(&mut s, "f_gt_wall", 2.0);
    // Open at the bottom, a thick top.
    skins(&mut s, [2.0, 4.0, 0.0]);
    s.ok();
    assert_eq!(s.error, None);
    let id = id_of(&s, "Infill.1");
    let made = made_of(&s.cx.build, id).unwrap();
    assert!(made.topology.is_watertight(), "{:?}", made.topology);
    let inside = |p: [f64; 3]| {
        kangal_implicit::Tape::new(&made.graph, made.root)
            .unwrap()
            .eval(p.into())
            < 0.0
    };
    // The middle of a cell: solid under the top only.
    let middle = [30.0, 20.0];
    assert!(inside([middle[0], middle[1], 17.0]));
    assert!(!inside([middle[0], middle[1], 15.0]));
    assert!(!inside([middle[0], middle[1], 0.5]));
    // The sides, to 2 mm.
    assert!((0..40).all(|n| inside([0.25 + 0.04 * f64::from(n), 7.3, 9.0])));

    let text = s.cx.doc.to_json();
    let again = crate::doc::Document::from_json(&text).unwrap();
    let Some(FeatureKind::Implicit(x)) = again.feature(id).map(|f| &f.kind) else {
        panic!("not an implicit body");
    };
    assert_eq!(x.infill_pattern(), Some(InfillPattern::Honeycomb));
    s.activate(id);
    assert_eq!(s.active_id(), Some("gt_infill"));
    assert_eq!(field(&s, "f_gt_density"), FieldValue::Number(30.0));
    s.cancel();

    // A skin set to 0 in the tree is gone, not an error.
    let top = crate::params::ParamRef::feature(id, "SkinTop".to_string());
    s.set_parameter_value(&top, 0.0).unwrap();
    assert_eq!(s.cx.build.errors, vec![]);
    let made = made_of(&s.cx.build, id).unwrap();
    assert!(
        kangal_implicit::Tape::new(&made.graph, made.root)
            .unwrap()
            .eval([30.0, 20.0, 17.0].into())
            > 0.0
    );
}

#[test]
fn a_wall_is_thicker_near_the_skin() {
    let mut s = block();
    choose(&mut s, "f_gt_type", 0);
    skins(&mut s, [0.0, 0.0, 0.0]);
    choose(&mut s, "f_gt_size_by", 1);
    length(&mut s, "f_gt_cell", 10.0);
    length(&mut s, "f_gt_wall", 1.0);
    let even = reading(&s, "f_gt_share_part");
    choose(&mut s, "f_gt_grade", 3);
    length(&mut s, "f_gt_wall_near", 4.0);
    length(&mut s, "f_gt_near", 8.0);
    s.ok();
    assert_eq!(s.error, None);
    let made = made_of(&s.cx.build, id_of(&s, "Infill.1")).unwrap();
    // Across a wall in the middle of the block, at the bottom and 8 mm up.
    let wide = |z: f64| {
        let solid = |n: &i32| {
            let p = [25.0 + 0.01 * f64::from(*n), 20.0, z];
            kangal_implicit::Tape::new(&made.graph, made.root)
                .unwrap()
                .eval(p.into())
                < 0.0
        };
        0.01 * f64::from((0..1000).filter(solid).count() as u32)
    };
    assert!((wide(0.01) - 4.0).abs() < 0.05, "{}", wide(0.01));
    assert!((wide(9.0) - 1.0).abs() < 0.05, "{}", wide(9.0));
    assert!(made.volume() / 48_000.0 > 0.01 * even + 0.05);
}

#[test]
fn values_that_make_no_fill_are_refused() {
    let mut s = block();
    s.set_field("f_gt_density", FieldValue::Number(97.0));
    s.ok();
    assert_eq!(s.error, Some("err_gt_infill_values"));
    s.set_field("f_gt_density", FieldValue::Number(20.0));
    length(&mut s, "f_gt_skin_top", -1.0);
    s.ok();
    assert!(s.error.is_some());
    s.cancel();
}
