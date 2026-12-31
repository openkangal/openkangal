// SPDX-License-Identifier: AGPL-3.0-or-later
//! Match Surface on two sides at once (docs/design/freeform-core.md).

use crate::command::FieldValue;
use crate::session::Session;
use crate::steps::*;
use glam::DVec3;

#[test]
fn a_surface_meets_a_wall_on_either_side() {
    let mut s = Session::new();
    let mut flat = |a: [f64; 2], b: [f64; 2]| {
        let line = run_of_lines(&[v(a[0], a[1]), v(b[0], b[1])]);
        wall(&mut s, "xy plane", &line, 40.0)
    };
    let left = flat([-20.0, 0.0], [0.0, 0.0]);
    let right = flat([30.0, 6.0], [50.0, 6.0]);
    let middle = flat([2.0, 3.0], [28.0, 3.0]);
    assert!(s.run("ff_match_surface"));
    click_edge(&mut s, middle, p3(2.0, 3.0, 20.0));
    click_edge(&mut s, left, p3(0.0, 0.0, 20.0));
    // The box for the second edge is active now.
    click_edge(&mut s, middle, p3(28.0, 3.0, 20.0));
    refused(&mut s, "err_ff_match_half");
    click_edge(&mut s, right, p3(30.0, 6.0, 20.0));
    let joined = ok(&mut s);
    let face = &sheet(&s, joined).faces[0].surface;
    for z in [1.0, 20.0, 39.0] {
        for p in [p3(0.0, 0.0, z), p3(30.0, 6.0, z)] {
            let uv = face.project(p);
            let off = face.eval(uv).distance(p);
            let turn = face.normal(uv).cross(DVec3::Y).length();
            println!("at {p}: {off} mm, {turn} rad");
            assert!(off < 1e-6 && turn < 1e-6);
        }
    }
    round_trip(&mut s, joined);
    // The same edge twice is no second side.
    s.activate(joined);
    into_box(&mut s, "f_ff_edge2");
    click_edge(&mut s, middle, p3(2.0, 3.0, 20.0));
    refused(&mut s, "err_ff_match_second");
}

/// G3 is in the list of orders and is made; its reading stands beside the
/// others, and a file keeps it.
#[test]
fn a_match_of_the_third_order_reads_the_change_of_the_bend() {
    let mut s = Session::new();
    // A wall over a curve with a changing bend, and a flat one near its end.
    let points = [(-40.0, 0.0), (-28.0, 5.0), (-14.0, 4.0), (0.0, 0.0)];
    let points = points.map(|(x, y)| point_at(&mut s, p3(x, y, 0.0)));
    assert!(s.run("gsd_spline"));
    for p in points {
        s.click(p, false);
    }
    let bent = ok(&mut s);
    s.click(bent, false);
    assert!(s.run("gsd_extrude"));
    // Up, like the flat one: a curve alone does not say which side is up.
    into_box(&mut s, "f_gsd_direction");
    let level = id_of(&s, "xy plane");
    s.click(level, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(40.0));
    let bent = ok(&mut s);
    let flat = wall(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(3.0, -2.0), v(40.0, -9.0)]),
        40.0,
    );
    assert!(s.run("ff_match_surface"));
    click_edge(&mut s, flat, p3(3.0, -2.0, 20.0));
    click_edge(&mut s, bent, p3(0.0, 0.0, 20.0));
    let mut read = |order: usize| {
        let Some(FieldValue::Choice { options, .. }) = s.dialog_row("f_ff_order").map(|f| f.value)
        else {
            panic!("no list of orders");
        };
        assert_eq!(options.len(), 4);
        let selected = order;
        s.set_field("f_ff_order", FieldValue::Choice { options, selected });
        let id = ok(&mut s);
        let c = s.cx.build.reading(id).and_then(|r| r.continuity).unwrap();
        assert!(s.cx.build.reading(id).unwrap().within().unwrap(), "{c:?}");
        s.activate(id);
        (id, c.rate.unwrap().value)
    };
    let (_, two) = read(2);
    let (id, three) = read(3);
    s.cancel();
    assert!(three < 1e-3 && two > 0.05, "{two} {three}");
    round_trip_of_edit(&mut s, id);
}
