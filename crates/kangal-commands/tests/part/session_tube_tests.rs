// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tube or Bar and the corners of Rib (docs/design/tubes.md), driven like a
//! user: typed points, sections by numbers and from stock, a closed frame, a
//! pipe that opens a tank, templates, parameters, save and open.

use crate::command::FieldValue;
use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

fn part_volume(s: &Session) -> f64 {
    let body = id(s, "PartBody");
    assert_valid(s, body);
    volume(s, body)
}

fn near(got: f64, expected: f64, rel: f64) {
    assert!(rel_close(got, expected, rel), "{got} vs {expected}");
}

fn start(s: &mut Session, points: &str) {
    s.click_empty();
    run(s, "tube");
    s.set_field_text("f_tube_points", points);
}

#[test]
fn a_pipe_through_typed_points_bends_at_its_corners() {
    let mut s = Session::new();
    start(&mut s, "0; 0; 0\n200; 0; 0\n200; 200; 0");
    assert_eq!(row(&s, "f_sweep_radius"), FieldValue::Length(40.0));
    length(&mut s, "f_tube_outer", 10.0);
    length(&mut s, "f_tube_round_wall", 1.0);
    assert_eq!(row(&s, "f_tube_inner"), FieldValue::Length(8.0));
    // The bend followed the diameter: 2 x 10.
    assert_eq!(row(&s, "f_sweep_radius"), FieldValue::Length(20.0));
    ok(&mut s, "pipe");
    let long = 360.0 + 10.0 * PI;
    near(part_volume(&s), 9.0 * PI * long, 1e-9);
    near(part_volume(&reopen(&s)), 9.0 * PI * long, 1e-9);
    // Redefined: cut on the mitre, with templates to save.
    s.activate(last(&s));
    assert_eq!(s.active_id(), Some("tube"));
    choose(&mut s, "f_sweep_corner", "sc_mitre");
    assert!(has_row(&s, "f_tube_template"));
    ok(&mut s, "mitred pipe");
    near(part_volume(&s), 9.0 * PI * 400.0, 1e-6);
}

#[test]
fn a_frame_of_hollow_section_closes() {
    let mut s = Session::new();
    start(&mut s, "0 0 0\n200 0 0\n200 100 0\n0 100 0");
    flag(&mut s, "f_tube_closed", true);
    choose(&mut s, "f_tube_section", "ts_section_rectangle");
    for (key, v) in [
        ("f_tube_width", 40.0),
        ("f_tube_height", 40.0),
        ("f_tube_wall", 3.0),
    ] {
        length(&mut s, key, v);
    }
    ok(&mut s, "frame");
    near(part_volume(&s), 266400.0, 1e-9);
}

#[test]
fn a_size_from_stock_goes_along_a_sketch() {
    let mut s = Session::new();
    let sk = sketch_on(&mut s, "xy plane");
    line(&mut s, v2(0.0, 0.0), v2(500.0, 0.0));
    exit(&mut s);
    s.click_empty();
    run(&mut s, "tube");
    s.click(sk, false);
    assert!(!has_row(&s, "f_tube_points"));
    choose(&mut s, "f_tube_section", "ts_section_stock");
    ok(&mut s, "stock");
    // 48.3 x 3.2: pi (48.3 - 3.2) 3.2.
    near(part_volume(&s), PI * 45.1 * 3.2 * 500.0, 1e-9);
}

#[test]
fn a_pipe_opens_the_wall_of_a_tank() {
    let mut s = Session::new();
    // A box tank 100 x 100 x 100 with a wall of 5, hollow and open above.
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 100.0));
    rectangle(&mut s, v2(5.0, 5.0), v2(95.0, 95.0));
    let sk = exit(&mut s);
    pad(&mut s, sk, 100.0);
    let tank = part_volume(&s);
    near(tank, (10000.0 - 8100.0) * 100.0, 1e-9);
    // The pipe 20/16 ends 10 before the wall.
    start(&mut s, "-60; 50; 50\n-10; 50; 50");
    flag(&mut s, "f_tube_merge_ends", true);
    ok(&mut s, "closed");
    let ring = PI * (100.0 - 64.0);
    near(part_volume(&s), tank + 60.0 * ring, 1e-6);
    s.activate(last(&s));
    choose(&mut s, "f_tube_hollow", "hw_first_wall");
    ok(&mut s, "open");
    // One wall is opened, not the one behind.
    near(part_volume(&s), tank + 60.0 * ring - 5.0 * 64.0 * PI, 1e-6);
    s.activate(last(&s));
    choose(&mut s, "f_tube_hollow", "hw_through");
    ok(&mut s, "through");
    near(part_volume(&s), tank + 60.0 * ring - 10.0 * 64.0 * PI, 1e-6);
}

#[test]
fn what_cannot_be_made_is_said() {
    let mut s = Session::new();
    start(&mut s, "0; 0; 0\n100; 0");
    assert_eq!(try_ok(&mut s).is_err(), true);
    assert!(note(&s, "f_tube_state").is_some());
    s.set_field_text("f_tube_points", "0; 0; 0\n30; 0; 0\n30; 30; 0");
    length(&mut s, "f_sweep_radius", 40.0);
    s.ok();
    assert_eq!(s.error, Some("err_rib_short_leg"));
    length(&mut s, "f_sweep_radius", 20.0);
    length(&mut s, "f_tube_inner", 20.0);
    s.ok();
    assert_eq!(s.error, Some("err_tube_wall"));
    s.cancel();
}
