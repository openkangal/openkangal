// SPDX-License-Identifier: AGPL-3.0-or-later
//! The check and the price of a sheet with holes and openings made by any
//! tool (docs/design/manufacturability.md, "Sheet metal").

use crate::command::FieldValue;
use crate::parts;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};

/// 100 x 60, 2 thick, a wall 20 high bent up with 3 at x = 100.
fn angle() -> Session {
    let mut s = Session::new();
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_thickness", FieldValue::Length(2.0));
    s.set_field("f_sm_bend_radius", FieldValue::Length(3.0));
    s.ok();
    parts::sketch_on(&mut s, "xy plane");
    parts::rectangle(&mut s, DVec2::ZERO, DVec2::new(100.0, 60.0));
    let base = parts::exit(&mut s);
    s.click_empty();
    assert!(s.run("sm_wall"));
    s.click(base, false);
    parts::ok(&mut s, "wall");
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    parts::click_edge(&mut s, DVec3::new(100.0, 30.0, 2.0), false);
    s.set_field("f_sm_wall_on_edge_height", FieldValue::Length(20.0));
    parts::ok(&mut s, "wall on edge");
    s.click_empty();
    s
}

/// What is said of the sheet: the findings and the result line.
fn checked(s: &mut Session) -> (Vec<String>, String) {
    s.click_empty();
    assert!(s.run("make_sheet"));
    assert_eq!(s.error, None);
    let rows = s.list_rows("f_make_found");
    let found = rows.iter().filter_map(|r| r.text.clone()).collect();
    let facts = s.field_text("f_make_facts");
    s.cancel();
    (found, facts)
}

/// The length to cut, from "1 bends, 1234 mm to cut, flat ...".
fn to_cut(facts: &str) -> f64 {
    let own = facts.split(", ").nth(1).unwrap_or_default();
    let number = own.split_whitespace().next().unwrap_or_default();
    number.parse().unwrap_or_else(|_| panic!("{facts}"))
}

#[test]
fn a_hole_of_the_hole_tool_beside_a_bend_is_found_and_priced() {
    let mut s = angle();
    let (found, before) = checked(&mut s);
    assert!(found.is_empty(), "{found:?}");
    // The plate ends at 95; the rim of the hole is one thickness from it.
    parts::hole(&mut s, DVec3::new(90.5, 30.0, 2.0), |s| {
        s.set_field("f_hole_diameter", FieldValue::Length(5.0));
    });
    let (found, after) = checked(&mut s);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("Hole near a bend"), "{found:?}");
    let more = to_cut(&after) - to_cut(&before);
    let around = std::f64::consts::PI * 5.0;
    assert!((more - around).abs() < 0.02 * around, "{before} / {after}");
}

#[test]
fn a_cutout_is_priced() {
    let mut s = angle();
    let (_, before) = checked(&mut s);
    parts::sketch_on(&mut s, "xy plane");
    let sketch = s.cx.active_sketch.unwrap();
    let (center, radius) = (DVec2::new(40.0, 30.0), 10.0);
    let round = SketchEntity::Circle { center, radius };
    s.cx.doc.sketch_mut(sketch).unwrap().add(round);
    parts::exit(&mut s);
    s.click_empty();
    assert!(s.run("sm_cutout"));
    s.click(sketch, false);
    parts::ok(&mut s, "cutout");
    let (_, after) = checked(&mut s);
    let more = to_cut(&after) - to_cut(&before);
    let around = std::f64::consts::PI * 20.0;
    assert!((more - around).abs() < 0.02 * around, "{before} / {after}");
}

#[test]
fn the_list_of_the_bends_says_order_angle_and_punch() {
    let mut s = angle();
    assert!(s.run("make_sheet"));
    let rows = s.list_rows("f_make_bends");
    assert_eq!(rows.len(), 1);
    let said = format!("{:?}", rows[0]);
    assert!(said.contains("straight"), "{said}");
    let facts = s.field_text("f_make_facts");
    assert!(facts.contains("can be made in the order given"), "{facts}");
    s.cancel();
}
