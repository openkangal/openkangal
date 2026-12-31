// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape Fillet (docs/design/fillet-options.md §11): the corners of a floor
//! and a wall that cross.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::steps::*;
use kangal_kernel::measure::sheet_properties;
use std::f64::consts::PI;

fn area(s: &Session, f: FeatureId) -> f64 {
    sheet_properties(sheet(s, f)).unwrap().area
}

fn hidden(s: &Session, f: FeatureId) -> bool {
    s.cx.doc.feature(f).unwrap().hidden
}

#[test]
fn all_four_corners_of_a_floor_and_a_wall_are_rounded() {
    let mut s = Session::new();
    // Seen along x: the wall crosses the floor 12 from one end, 10 above its
    // own foot; both 40 long.
    let floor = wall(
        &mut s,
        "yz plane",
        &run_of_lines(&[v(0.0, 0.0), v(30.0, 0.0)]),
        40.0,
    );
    let side = run_of_lines(&[v(12.0, -10.0), v(12.0, 15.0)]);
    let side = wall(&mut s, "yz plane", &side, 40.0);
    assert!(s.run("gsd_shape_fillet"));
    s.click_sub(floor, crate::naming::SubRef::Face(0), false);
    s.click_sub(side, crate::naming::SubRef::Face(0), false);
    s.set_field("f_sfillet_radius", FieldValue::Length(4.0));
    let fillet = ok(&mut s);
    assert!(hidden(&s, floor) && hidden(&s, side));
    let round = 0.5 * PI * 4.0 * 40.0;
    let mut found = Vec::new();
    for (one, two) in [(false, false), (false, true), (true, false), (true, true)] {
        s.activate(fillet);
        s.set_field("f_sfillet_flip1", FieldValue::Bool(one));
        s.set_field("f_sfillet_flip2", FieldValue::Bool(two));
        s.ok();
        assert_eq!(s.error, None);
        assert_eq!(s.cx.build.error(fillet), None);
        assert_eq!(sheet(&s, fillet).faces.len(), 3);
        found.push((area(&s, fillet) - round) / 40.0);
    }
    found.sort_by(f64::total_cmp);
    // What is left of the floor (8 or 14) and of the wall (6 or 11).
    for (is, was) in found.iter().zip([14.0, 19.0, 20.0, 25.0]) {
        assert!((is - was).abs() < 1e-3, "{found:?}");
    }
    let opened = {
        let mut t = Session::new();
        assert!(t.opened(&s.document_text(), None));
        t
    };
    assert_eq!(opened.cx.build.errors, vec![]);
    assert_eq!(opened.cx.doc.state, s.cx.doc.state);
    // The fillet alone: the surfaces are shown again.
    s.activate(fillet);
    s.set_field("f_sfillet_trim", choice(3));
    s.ok();
    assert_eq!(s.error, None);
    assert!(!hidden(&s, floor) && !hidden(&s, side));
    let alone = area(&s, fillet);
    assert!((alone - round).abs() < 1e-3 * round, "{alone} vs {round}");
}
