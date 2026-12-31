// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool of a part of plies whose corner closes, driven through the session
//! (docs/design/composites.md, "Corners that close").

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::steps::*;

/// The angle between the two flat faces of a result, degrees.
fn turn(s: &Session, id: FeatureId) -> f64 {
    let faces = &sheet(s, id).faces;
    assert_eq!(faces.len(), 2);
    let normal = |f: usize| faces[f].normal(glam::DVec2::ZERO);
    normal(0).angle_between(normal(1)).to_degrees()
}

/// Growth, cooling and shrinking of a carbon laminate.
fn values(s: &mut Session) {
    for (key, v) in [
        ("f_cure_along", 2.72),
        ("f_cure_through", 60.1),
        ("f_cure_cooled", 160.0),
        ("f_cure_shrink_through", 0.5),
    ] {
        s.set_field(key, FieldValue::Number(v));
    }
}

#[test]
fn the_tool_of_an_angle_is_opened() {
    let mut s = Session::new();
    let corner = run_of_lines(&[v(100.0, 0.0), v(0.0, 0.0), v(0.0, 100.0)]);
    let part = wall(&mut s, "xy plane", &corner, 50.0);
    assert!((turn(&s, part) - 90.0).abs() < 1e-9);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(12));
    s.click(part, false);
    values(&mut s);
    assert!(s.field_text("f_cure_told").contains("88.728"));
    let tool = ok(&mut s);
    assert!((turn(&s, tool) - 88.727501).abs() < 1e-6);
    round_trip(&mut s, tool);

    // And the part that comes out of this tool.
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(12));
    s.click(tool, false);
    values(&mut s);
    s.set_field("f_deform_reverse", FieldValue::Bool(true));
    let back = ok(&mut s);
    assert!((turn(&s, back) - 90.0).abs() < 1e-9);

    // A closing that was measured takes the place of the computed one.
    s.activate(tool);
    s.set_field("f_cure_measured", FieldValue::Angle(1.5f64.to_radians()));
    ok(&mut s);
    assert!((turn(&s, tool) - 90.0 * 90.0 / 91.5).abs() < 1e-9);
}
