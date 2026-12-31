// SPDX-License-Identifier: AGPL-3.0-or-later
//! Properties of surfaces and curves (docs/design/graphic-properties.md).

use crate::command::FieldValue;
use crate::graphics::{LineType, LineWidth};
use crate::session::Session;
use crate::steps::*;

fn colour(rgb: [u8; 3]) -> FieldValue {
    FieldValue::Colour {
        rgb,
        default: false,
        mixed: false,
        can_default: true,
    }
}

#[test]
fn a_surface_takes_a_colour_and_a_curve_a_line() {
    let mut s = Session::new();
    let skin = wall(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(0.0, 0.0), v(40.0, 0.0)]),
        20.0,
    );
    assert!(s.run("gsd_boundary"));
    click_edge(&mut s, skin, p3(20.0, 0.0, 20.0));
    let rim = ok(&mut s);

    s.click(skin, false);
    assert!(s.enabled("object_properties"));
    assert!(s.run("object_properties"));
    s.set_field("p_fill", colour([10, 120, 60]));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();

    // A click on a piece of the curve means the curve.
    click_edge(&mut s, rim, p3(20.0, 0.0, 20.0));
    assert!(s.run("object_properties"));
    s.set_field("p_line_color", colour([200, 0, 200]));
    s.set_field("p_line_width", choice(3));
    s.set_field("p_line_type", choice(2));
    s.ok();
    assert_eq!(s.error, None);

    let shown = s.visible();
    let place = |f| shown.solids.iter().position(|x| x.feature == f).unwrap();
    let faces = &shown.solid_looks[place(skin)];
    assert!(faces.iter().all(|l| l.color == Some([10, 120, 60])));
    let line = shown.solid_lines[place(rim)];
    assert_eq!(line.color, Some([200, 0, 200]));
    assert_eq!(
        (line.width, line.line_type),
        (LineWidth::Thick, LineType::Dashed)
    );
}
