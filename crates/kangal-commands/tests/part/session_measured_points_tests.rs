// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points a measure gives (docs/design/small-helps.md), on a block of
//! 40 x 20 x 10.

use crate::parts::*;
use crate::reference::Resolved;
use crate::session::Session;
use glam::DVec3;

fn block() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(40.0, 20.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 10.0);
    s.click_empty();
    s
}

fn made(s: &Session) -> DVec3 {
    match s.cx.build.resolved(last(s)) {
        Some(Resolved::Point(p)) => p,
        other => panic!("no point: {other:?}"),
    }
}

#[test]
fn the_middle_of_a_face_and_of_the_body() {
    for (kind, at) in [
        ("pt_type_middle", v3(20.0, 10.0, 10.0)),
        ("pt_type_middle_body", v3(20.0, 10.0, 5.0)),
    ] {
        let mut s = block();
        run(&mut s, "ref_point");
        choose(&mut s, "f_pt_type", kind);
        activate_box(&mut s, "f_pt_face");
        click_face(&mut s, v3(20.0, 10.0, 10.0), false);
        ok(&mut s, kind);
        assert!(made(&s).distance(at) < 1e-9, "{kind}: {}", made(&s));
        assert!(made(&reopen(&s)).distance(at) < 1e-9);
    }
}

#[test]
fn the_nearest_point_of_a_face_to_a_corner() {
    let mut s = block();
    run(&mut s, "ref_point");
    choose(&mut s, "f_pt_type", "pt_type_nearest");
    activate_box(&mut s, "f_pt_on");
    click_face(&mut s, v3(20.0, 10.0, 10.0), false);
    activate_box(&mut s, "f_pt_near");
    click_vertex(&mut s, v3(40.0, 20.0, 0.0), false);
    ok(&mut s, "nearest");
    assert!(made(&s).distance(v3(40.0, 20.0, 10.0)) < 1e-9);
}

#[test]
fn level_faces_have_no_nearest_point() {
    let mut s = block();
    run(&mut s, "ref_point");
    choose(&mut s, "f_pt_type", "pt_type_nearest");
    activate_box(&mut s, "f_pt_on");
    click_face(&mut s, v3(20.0, 10.0, 10.0), false);
    activate_box(&mut s, "f_pt_near");
    click_named(&mut s, "xy plane");
    assert!(try_ok(&mut s).is_err());
}
