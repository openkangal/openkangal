// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets that run over each other and round a corner of both kinds
//! (docs/design/fillet.md §8, fillet-corners.md §5a).

use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

fn padded(outline: &[(f64, f64)], height: f64) -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    let corners: Vec<_> = outline.iter().map(|&(x, y)| v2(x, y)).collect();
    polygon(&mut s, &corners);
    let sketch = exit(&mut s);
    pad(&mut s, sketch, height);
    s.click_empty();
    s
}

fn part_volume(s: &Session) -> f64 {
    let body = id(s, "PartBody");
    assert_valid(s, body);
    volume(s, body)
}

fn near(got: f64, expected: f64) {
    assert!(rel_close(got, expected, 1e-6), "{got} vs {expected}");
}

#[test]
fn two_rounds_over_a_narrow_web_meet_in_a_ridge_when_asked() {
    let mut s = padded(&[(0.0, 0.0), (10.0, 0.0), (10.0, 30.0), (0.0, 30.0)], 20.0);
    run(&mut s, "edge_fillet");
    click_edge(&mut s, v3(0.0, 15.0, 20.0), true);
    click_edge(&mut s, v3(10.0, 15.0, 20.0), true);
    length(&mut s, "f_fillet_radius", 6.0);
    assert!(try_ok(&mut s).is_err());
    flag(&mut s, "f_fillet_ridge", true);
    // With a radius of their own for hollow edges the choice has no effect.
    length(&mut s, "f_fillet_hollow", 2.0);
    assert!(!has_row(&s, "f_fillet_ridge"));
    length(&mut s, "f_fillet_hollow", 0.0);
    assert!(has_row(&s, "f_fillet_ridge"));
    ok(&mut s, "a ridge");
    near(part_volume(&s), 6000.0 - 15.395543 * 30.0);

    let mut again = Session::new();
    assert!(again.opened(&s.document_text(), None));
    near(part_volume(&again), part_volume(&s));
    let rounds = last(&again);
    again.activate(rounds);
    flag(&mut again, "f_fillet_ridge", false);
    assert!(try_ok(&mut again).is_err());
}

#[test]
fn the_corner_of_a_step_has_one_ring() {
    let step = [
        (0.0, 0.0),
        (60.0, 0.0),
        (60.0, 20.0),
        (20.0, 20.0),
        (20.0, 60.0),
        (0.0, 60.0),
    ];
    let mut s = padded(&step, 20.0);
    let sharp = part_volume(&s);
    run(&mut s, "edge_fillet");
    for p in [
        v3(20.0, 20.0, 10.0),
        v3(40.0, 20.0, 20.0),
        v3(20.0, 40.0, 20.0),
    ] {
        click_edge(&mut s, p, true);
    }
    length(&mut s, "f_fillet_radius", 5.0);
    length(&mut s, "f_fillet_hollow", 3.0);
    ok(&mut s, "a corner of both kinds");
    let filled = 9.0 * (1.0 - PI / 4.0) * 20.0;
    near(part_volume(&s), sharp + filled - 431.70763);
}
