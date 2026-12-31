// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fits in the rows of a dimension (docs/design/drafting.md,
//! "Tolerances"): chosen by what they are for, with the play they give, and
//! the classes whose deviations are not held.

use super::drawn_parts::{block, choose, drawing_of, front, ok, tick, view};
use crate::command::SelItem;
use crate::drawing;
use crate::drawing_dim::StoredTolerance;
use crate::workspace::Workspace;
use glam::DVec3;

/// A drawing of a block 25 wide with that width dimensioned; the view and the
/// dimension.
fn dimensioned() -> (Workspace, u64, u64) {
    let mut ws = drawing_of(|s| block(s, 25.0, 40.0, 10.0));
    let id = front(&mut ws, 0, "2:1");
    assert!(ws.run("drw_dimension"));
    super::drawn_parts::click(&mut ws, id, DVec3::new(10.0, 0.0, 10.0));
    ok(&mut ws);
    let dim = view(&ws, id).dimensions[0].clone();
    assert!((dim.measured().unwrap() - 25.0).abs() < 1e-9);
    (ws, id, dim.id)
}

fn properties(ws: &mut Workspace, dim: u64) {
    ws.click_empty();
    ws.cx.selection = vec![SelItem::Feature(drawing::item(dim))];
    assert!(ws.run("drw_dim_properties"));
    choose(ws, "f_drw_tolerance", 4);
}

fn tolerance(ws: &Workspace, view_id: u64) -> StoredTolerance {
    view(ws, view_id).dimensions[0].tolerance.clone()
}

#[test]
fn a_fit_is_chosen_by_what_it_is_for_and_tells_its_play() {
    let (mut ws, id, dim) = dimensioned();
    properties(&mut ws, dim);
    choose(&mut ws, "f_drw_tol_fit", 4);
    assert_eq!(ws.field_text("f_drw_tol_class"), "H7/g6");
    let play = ws.field_text("f_drw_tol_sizes");
    assert_eq!(play, "Play from 0.007 to 0.041 mm");
    choose(&mut ws, "f_drw_tol_fit", 9);
    let press = ws.field_text("f_drw_tol_sizes");
    assert_eq!(press, "Pressed by 0.014 to 0.048 mm");
    choose(&mut ws, "f_drw_tol_fit", 4);
    ok(&mut ws);
    match tolerance(&ws, id) {
        StoredTolerance::Class { class, .. } => assert_eq!(class, "H7/g6"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_class_without_values_is_written_but_never_with_wrong_ones() {
    let (mut ws, id, dim) = dimensioned();
    properties(&mut ws, dim);
    ws.set_field_text("f_drw_tol_class", "z6");
    assert_eq!(ws.error, None);
    assert!(ws.field_text("f_drw_tol_sizes").contains("does not hold"));
    tick(&mut ws, "f_drw_tol_values");
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_tol_no_values"));
    ws.set_field("f_drw_tol_values", crate::command::FieldValue::Bool(false));
    ok(&mut ws);
    match tolerance(&ws, id) {
        StoredTolerance::Class { class, values } => {
            assert_eq!((class.as_str(), values), ("z6", false));
        }
        other => panic!("{other:?}"),
    }
}
