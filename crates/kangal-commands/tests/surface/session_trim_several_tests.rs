// SPDX-License-Identifier: AGPL-3.0-or-later
//! Trim of more than two elements (docs/design/surface-options.md §13): a
//! tray out of its floor and four walls.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::steps::*;
use kangal_kernel::brep::Solid;
use kangal_kernel::measure::sheet_properties;

/// A floor at y = 0 and walls that run past each other and through it, round
/// a tray of 60 by 40 by 25: every one from 10 before the tray to 10 behind
/// it, the walls from 5 under the floor.
fn boards(s: &mut Session) -> [FeatureId; 5] {
    let mut board = |plane: &str, a, b, length: f64| {
        let sketch = sketch_on(s, plane, &run_of_lines(&[a, b]));
        s.click(sketch, false);
        assert!(s.run("gsd_extrude"));
        s.set_field("f_gsd_limit1", FieldValue::Length(length));
        s.set_field("f_gsd_limit2", FieldValue::Length(10.0));
        ok(s)
    };
    [
        board("xy plane", v(-10.0, 0.0), v(70.0, 0.0), 50.0),
        board("xy plane", v(0.0, -5.0), v(0.0, 25.0), 50.0),
        board("xy plane", v(60.0, -5.0), v(60.0, 25.0), 50.0),
        board("yz plane", v(-5.0, 0.0), v(25.0, 0.0), 70.0),
        board("yz plane", v(-5.0, 40.0), v(25.0, 40.0), 70.0),
    ]
}

fn area(solid: &Solid) -> f64 {
    sheet_properties(solid).unwrap().area
}

#[test]
fn a_tray_is_trimmed_from_its_walls_and_its_floor() {
    let mut s = Session::new();
    let all = boards(&mut s);
    assert!(s.run("gsd_trim"));
    s.click(all[0], false);
    // The floor and the walls kept inside the tray after each cut.
    let kept = [
        70.0 * 60.0 + 25.0 * 60.0,
        60.0 * 60.0 + 25.0 * 120.0,
        60.0 * 50.0 + 25.0 * 160.0,
        60.0 * 40.0 + 25.0 * 200.0,
    ];
    for (board, inside) in all[1..].iter().zip(kept) {
        s.click(*board, false);
        // The sides are found as a user finds them, by looking.
        let found = [(false, false), (false, true), (true, false), (true, true)]
            .into_iter()
            .any(|(before, side)| {
                s.set_field("f_gsd_trim_other_first", FieldValue::Bool(before));
                s.set_field("f_gsd_trim_other_second", FieldValue::Bool(side));
                (s.preview_solid()).is_some_and(|made| (area(made) - inside).abs() < 1e-6)
            });
        assert!(found, "nothing of area {inside}");
    }
    let trim = ok(&mut s);
    near(area(sheet(&s, trim)), 60.0 * 40.0 + 25.0 * 200.0);
    assert_eq!(sheet(&s, trim).faces.len(), 5);
    assert_eq!(sheet(&s, trim).shells.len(), 1);
    assert!((all.iter()).all(|&f| s.cx.doc.feature(f).unwrap().hidden));
    // Redefined: the last wall taken out again.
    let mut opened = round_trip(&mut s, trim);
    opened.activate(trim);
    into_box(&mut opened, "f_gsd_trim_next");
    opened.click(all[4], false);
    ok(&mut opened);
    near(area(sheet(&opened, trim)), kept[2]);
    let FeatureKind::Trim(x) = &opened.cx.doc.feature(trim).unwrap().kind else {
        panic!("a trim");
    };
    assert_eq!(x.more.len(), 2);
}
