// SPDX-License-Identifier: AGPL-3.0-or-later
//! Split by a surface that ends inside the element
//! (docs/design/cutting-tools.md, "A cutter that is too short").

use crate::command::FieldValue;
use crate::session::Session;
use crate::steps::*;
use kangal_kernel::measure::sheet_properties;

#[test]
fn a_short_cutter_is_carried_on_through_the_wall() {
    let mut s = Session::new();
    // A wall of 100 by 40 in the zx plane; a board square to it at x = 30
    // that reaches from z = 0 to 25 only.
    let wide = wall(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(0.0, 0.0), v(100.0, 0.0)]),
        40.0,
    );
    let board = wall(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(30.0, -20.0), v(30.0, 20.0)]),
        25.0,
    );
    assert!(s.run("gsd_split"));
    s.click(wide, false);
    s.click(board, false);
    let split = ok(&mut s);
    let kept = sheet_properties(sheet(&s, split)).unwrap().area;
    let small = (kept - 30.0 * 40.0).abs() < 1e-6;
    assert!(small || (kept - 70.0 * 40.0).abs() < 1e-6, "{kept}");
    let mut opened = round_trip(&mut s, split);

    // As it is, the board parts nothing off.
    opened.activate(split);
    opened.set_field("f_gsd_split_extend", FieldValue::Bool(false));
    opened.ok();
    if opened.error.is_none() {
        let whole = sheet_properties(sheet(&opened, split)).unwrap().area;
        near(whole, 100.0 * 40.0);
    }
}
