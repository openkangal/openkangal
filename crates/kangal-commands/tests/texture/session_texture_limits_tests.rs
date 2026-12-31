// SPDX-License-Identifier: AGPL-3.0-or-later
//! Up to Last on a texture, and a pattern of a pattern there
//! (docs/design/implicit-core.md §13.1).

use super::texture_features_tests::{
    activate_box, filled_plate, hole_at, int, length, made, no_errors, plane_at, value_at,
};
use crate::command::FieldValue;
use crate::common::plates::id_of;
use crate::doc::FeatureId;
use crate::session::Session;
use glam::DVec3;

/// Sets the Extension of the open Hole dialog to `option`.
fn extension(s: &mut Session, option: &str) {
    let key = "f_hole_extension";
    let row = s.dialog().unwrap().into_iter().find(|f| f.key == key);
    let FieldValue::Choice { options, .. } = row.unwrap().value else {
        panic!("{key} is no choice")
    };
    let selected = options.iter().position(|o| *o == option).unwrap();
    s.set_field(key, FieldValue::Choice { options, selected });
}

#[test]
fn a_hole_up_to_last_leaves_the_whole_fill_behind() {
    let (mut s, _) = filled_plate();
    let top = plane_at(&mut s, 10.0);
    s.click_empty();
    assert!(s.run("hole"));
    s.click_at(top, DVec3::new(30.0, 15.0, 10.0), false);
    length(&mut s, "f_hole_diameter", 6.6);
    extension(&mut s, "lt_up_to_last");
    s.ok();
    no_errors(&s);
    let hole = id_of(&s, "Hole.1");
    for z in [9.0, 5.0, 1.0] {
        let p = DVec3::new(30.0, 15.0, z);
        // The bore begins at z = 10, so at 9 its end is the nearest.
        assert!(value_at(&s, hole, p) > 0.9, "material at {z}");
    }
    assert!(made(&s, hole).topology.is_watertight());
}

/// A pattern of two along `plane`'s normal, against it, of the last feature
/// and of `more`.
fn pair(s: &mut Session, plane: &str, spacing: f64, more: Option<FeatureId>) {
    let plane = id_of(s, plane);
    s.click_empty();
    assert!(s.run("rect_pattern"));
    activate_box(s, "f_pat_reference1");
    s.click(plane, false);
    s.set_field("f_pat_instances1", int(2));
    length(s, "f_pat_spacing1", spacing);
    s.set_field("f_pat_reversed1", FieldValue::Bool(true));
    if let Some(more) = more {
        activate_box(s, "f_pat_objects");
        s.click(more, false);
    }
    s.ok();
    no_errors(s);
}

#[test]
fn a_pattern_of_a_pattern_drills_every_place() {
    let (mut s, _) = filled_plate();
    let top = plane_at(&mut s, 10.0);
    hole_at(&mut s, top, DVec3::new(32.0, 24.0, 10.0));
    pair(&mut s, "yz plane", 20.0, None);
    let first = id_of(&s, "RectPattern.1");
    pair(&mut s, "zx plane", 14.0, Some(first));
    let both = id_of(&s, "RectPattern.2");
    for x in [32.0, 12.0] {
        let at = |y: f64| value_at(&s, both, DVec3::new(x, y, 5.0));
        assert!(at(24.0) > 1.0, "no bore at {x}, 24");
        assert!(at(10.0) > 1.0, "no bore at {x}, 10");
    }
}
