// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners of fillets driven through the session: edges with a radius of
//! their own, setbacks, sizes up to kept edges and variable fillets with
//! sections (docs/design/fillet-setback.md).

use super::fillet_options_tests::{
    choose, click_edge, close, data, exact_volume, last, pad, rectangle,
};
use crate::command::{FieldValue, Pick};
use crate::doc::{CornerKind, FeatureId, FilletSize};
use crate::session::Session;
use std::f64::consts::PI;

/// A block 60 x 40 x 30.
fn block() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    pad(&mut s, &rectangle([0.0, 0.0], [60.0, 40.0]), 30.0);
    s.click_empty();
    s
}

/// The three edges of the corner at (60, 40, 30).
const CORNER: [[f64; 3]; 3] = [[30.0, 40.0, 30.0], [60.0, 20.0, 30.0], [60.0, 40.0, 15.0]];

fn activate_box(s: &mut Session, key: &str) {
    let empty = FieldValue::Slot {
        filled: None,
        active: true,
    };
    s.set_field(key, empty);
}

fn held(s: &Session, key: &str) -> usize {
    let row = s.dialog().unwrap().into_iter().find(|f| f.key == key);
    match row.expect("the box").value {
        FieldValue::Slot { filled: None, .. } => 0,
        FieldValue::Slot {
            filled: Some(Pick::Several(n)),
            ..
        } => n,
        _ => 1,
    }
}

/// The corner filleted with radii 4, 6 and 8.
fn three_radii() -> (Session, FeatureId) {
    let mut s = block();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(4.0));
    for p in CORNER {
        click_edge(&mut s, p);
    }
    s.set_more_open(true);
    activate_box(&mut s, "f_fillet_own");
    for p in &CORNER[1..] {
        click_edge(&mut s, *p);
    }
    assert_eq!(held(&s, "f_fillet_own"), 2);
    s.set_field("f_fillet_own_1", FieldValue::Length(6.0));
    s.set_field("f_fillet_own_2", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    (s, id)
}

#[test]
fn three_edges_with_three_radii_meet_in_a_corner() {
    let (mut s, id) = three_radii();
    let v = exact_volume(&s);
    // The fillets whole, and with nothing taken within twice the largest
    // radius of the corner.
    let along = |cut: f64| -> f64 {
        [(60.0, 4.0), (40.0, 6.0), (30.0, 8.0)]
            .iter()
            .map(|&(l, r): &(f64, f64)| (l - cut) * r * r * (1.0 - 0.25 * PI))
            .sum()
    };
    let off = 72000.0 - v;
    assert!(off > along(16.0) && off < 1.2 * along(0.0), "{off}");
    let sizes: Vec<f64> = data(&s, id).options.own.iter().map(|x| x.size).collect();
    assert_eq!(sizes, [6.0, 8.0]);
    let names: Vec<String> = s.cx.doc.param_rows().into_iter().map(|p| p.name).collect();
    assert_eq!(names.iter().filter(|n| n.contains("EdgeSize.")).count(), 2);
    assert!(s.run("undo"));
    close(exact_volume(&s), 72000.0);
    assert!(s.run("redo"));
    close(exact_volume(&s), v);
    let read = crate::doc::Document::from_json(&s.cx.doc.to_json()).expect("it reads");
    assert_eq!(read.state.features, s.cx.doc.state.features);
}

#[test]
fn a_setback_is_given_and_a_short_one_is_refused_with_the_least() {
    let (mut s, id) = three_radii();
    let v = exact_volume(&s);
    s.activate(id);
    s.set_field("f_fillet_setback", FieldValue::Length(14.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(exact_volume(&s) != v);
    s.activate(id);
    choose(&mut s, "f_fillet_corners", 2);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(data(&s, id).options.corners.kind, CornerKind::Curvature);
    exact_volume(&s);
    s.activate(id);
    s.set_field("f_fillet_setback", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.error, Some("err_fillet_setback_short"));
    s.cancel();
    assert_eq!(data(&s, id).options.corners.setback, 14.0);
}

#[test]
fn a_fillet_reaches_up_to_a_kept_edge() {
    let mut s = super::fillet_options_tests::bracket();
    let v0 = exact_volume(&s);
    assert!(s.run("edge_fillet"));
    s.set_more_open(true);
    choose(&mut s, "f_fillet_size", 2);
    click_edge(&mut s, [30.0, 17.0, 30.0]);
    s.ok();
    assert_eq!(s.error, Some("err_fillet_hold"));
    // The other long edge of the rib's top, 6 away.
    activate_box(&mut s, "f_fillet_keep");
    click_edge(&mut s, [30.0, 23.0, 30.0]);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(data(&s, last(&s)).options.size, FilletSize::KeptEdges);
    close(exact_volume(&s), v0 - 40.0 * 36.0 * (1.0 - 0.25 * PI));
}

#[test]
fn a_variable_fillet_takes_a_section() {
    let mut s = block();
    assert!(s.run("variable_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    click_edge(&mut s, CORNER[0]);
    s.set_more_open(true);
    choose(&mut s, "f_fillet_section", 1);
    s.ok();
    assert_eq!(s.error, None);
    // A parabola takes a sixth of the square.
    close(exact_volume(&s), 72000.0 - 60.0 * 9.0 / 6.0);
}
