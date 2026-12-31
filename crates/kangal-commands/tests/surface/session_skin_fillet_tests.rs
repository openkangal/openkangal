// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rounds on skins (docs/design/fillet-options.md §11, §12): over several
//! faces, growing, in the place of a third surface, along edges of one skin.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec3;
use kangal_kernel::measure::sheet_properties;
use std::f64::consts::PI;

fn area(s: &Session, f: FeatureId) -> f64 {
    sheet_properties(sheet(s, f)).unwrap().area
}

fn hidden(s: &Session, f: FeatureId) -> bool {
    s.cx.doc.feature(f).unwrap().hidden
}

fn has_vertex(s: &Session, f: FeatureId, p: DVec3) -> bool {
    let sheet = sheet(s, f);
    sheet.vertices.iter().any(|v| v.distance(p) < 1e-4)
}

fn fold(s: &mut Session) -> FeatureId {
    let lines = run_of_lines(&[v(0.0, 0.0), v(40.0, 0.0), v(40.0, 30.0)]);
    wall(s, "xy plane", &lines, 50.0)
}

#[test]
fn a_folded_skin_is_rounded_and_grows_at_a_point() {
    let mut s = Session::new();
    let skin = fold(&mut s);
    assert!(s.run("gsd_edge_fillet"));
    refused(&mut s, "err_gsd_missing");
    click_edge(&mut s, skin, p3(40.0, 0.0, 25.0));
    s.set_field("f_sfillet_radius", FieldValue::Length(6.0));
    let round = ok(&mut s);
    assert!(hidden(&s, skin));
    let whole = 50.0 * (34.0 + 24.0 + 0.5 * PI * 6.0);
    assert!((area(&s, round) - whole).abs() < 1e-3);
    let mut t = round_trip(&mut s, round);
    // One end larger.
    t.activate(round);
    into_box(&mut t, "f_skinf_points");
    t.set_field("f_skinf_at_point", FieldValue::Length(10.0));
    let corner = {
        let solid = &t.cx.build.shape(skin).unwrap().solid;
        let at = p3(40.0, 0.0, 50.0);
        solid.vertices.iter().position(|v| v.distance(at) < 1e-6)
    };
    t.click_sub(skin, SubRef::Vertex(corner.unwrap()), false);
    t.ok();
    assert_eq!(t.error, None);
    assert_eq!(t.cx.build.error(round), None);
    assert_eq!(sheet(&t, round).faces.len(), 3);
    for (r, z) in [(6.0, 0.0), (10.0, 50.0)] {
        assert!(has_vertex(&t, round, p3(40.0 - r, 0.0, z)));
        assert!(has_vertex(&t, round, p3(40.0, r, z)));
    }
}

#[test]
fn an_edge_of_another_skin_is_not_taken() {
    let mut s = Session::new();
    let one = fold(&mut s);
    let lines = run_of_lines(&[v(80.0, 0.0), v(120.0, 0.0), v(120.0, 30.0)]);
    let two = wall(&mut s, "xy plane", &lines, 50.0);
    assert!(s.run("gsd_edge_fillet"));
    click_edge(&mut s, one, p3(40.0, 0.0, 25.0));
    click_edge(&mut s, two, p3(120.0, 0.0, 25.0));
    assert_eq!(s.error, Some("err_skinf_other"));
    let round = ok(&mut s);
    assert!(hidden(&s, one) && !hidden(&s, two));
    assert_eq!(sheet(&s, round).faces.len(), 3);
}

/// The wall of two flats and the quarter of a tube between them on a floor.
#[test]
fn a_shape_fillet_follows_a_bent_wall_and_grows() {
    let mut s = Session::new();
    let mut lines = run_of_lines(&[v(0.0, 0.0), v(50.0, 0.0)]);
    lines.push(SketchEntity::Arc {
        center: v(50.0, 20.0),
        start: v(50.0, 0.0),
        end: v(70.0, 20.0),
    });
    lines.extend(run_of_lines(&[v(70.0, 20.0), v(70.0, 50.0)]));
    let side = wall(&mut s, "xy plane", &lines, 30.0);
    let floor = run_of_lines(&[v(-30.0, 0.0), v(50.0, 0.0)]);
    let floor = wall(&mut s, "yz plane", &floor, 110.0);
    assert!(s.run("gsd_shape_fillet"));
    s.click_sub(floor, SubRef::Face(0), false);
    s.click_sub(side, SubRef::Face(0), false);
    s.set_field("f_sfillet_radius", FieldValue::Length(5.0));
    s.set_field("f_sfillet_trim", choice(3));
    // Of the four corners two lie above the floor: outside and inside.
    let mut found = Vec::new();
    for (one, two) in [(false, false), (false, true), (true, false), (true, true)] {
        s.set_field("f_sfillet_flip1", FieldValue::Bool(one));
        s.set_field("f_sfillet_flip2", FieldValue::Bool(two));
        if s.ok_ready() == Some(Ok(())) {
            found.push([one, two]);
        }
    }
    assert_eq!(found.len(), 2);
    s.cancel();
    let mut areas = Vec::new();
    for [one, two] in found {
        assert!(s.run("gsd_shape_fillet"));
        s.click_sub(floor, SubRef::Face(0), false);
        s.click_sub(side, SubRef::Face(0), false);
        s.set_field("f_sfillet_radius", FieldValue::Length(5.0));
        s.set_field("f_sfillet_trim", choice(3));
        s.set_field("f_sfillet_flip1", FieldValue::Bool(one));
        s.set_field("f_sfillet_flip2", FieldValue::Bool(two));
        let round = ok(&mut s);
        assert_eq!(sheet(&s, round).faces.len(), 3);
        let even = area(&s, round);
        areas.push(even);
        s.activate(round);
        s.set_field("f_sfillet_size", choice(1));
        s.set_field("f_sfillet_end_radius", FieldValue::Length(8.0));
        s.ok();
        assert_eq!(s.error, None);
        assert_eq!(s.cx.build.error(round), None);
        assert!(area(&s, round) > even);
        s.click_empty();
    }
    areas.sort_by(f64::total_cmp);
    for (is, was) in areas.iter().zip([852.643521, 897.473760]) {
        assert!((is - was).abs() < 1e-2, "{is} for {was}");
    }
}

#[test]
fn a_rib_gets_a_round_for_its_top() {
    let mut s = Session::new();
    let flat = |s: &mut Session, a: [f64; 2], b: [f64; 2]| {
        let line = run_of_lines(&[v(a[0], a[1]), v(b[0], b[1])]);
        wall(s, "yz plane", &line, 40.0)
    };
    let left = flat(&mut s, [-5.0, -30.0], [-5.0, 0.0]);
    let right = flat(&mut s, [5.0, -30.0], [5.0, 0.0]);
    let top = flat(&mut s, [-5.0, 0.0], [5.0, 0.0]);
    assert!(s.run("gsd_shape_fillet"));
    s.click(left, false);
    s.click(right, false);
    s.click(top, false);
    let turns = [false, true];
    let mut good = Vec::new();
    for bits in 0..8 {
        let on = |k: usize| turns[(bits >> k) & 1];
        for (k, key) in ["f_sfillet_flip1", "f_sfillet_flip2", "f_sfillet_flip3"]
            .iter()
            .enumerate()
        {
            s.set_field(key, FieldValue::Bool(on(k)));
        }
        if s.ok_ready() == Some(Ok(())) {
            good.push(bits);
        }
    }
    // The ball inside the rib only.
    assert_eq!(good.len(), 1);
    for (k, key) in ["f_sfillet_flip1", "f_sfillet_flip2", "f_sfillet_flip3"]
        .iter()
        .enumerate()
    {
        s.set_field(key, FieldValue::Bool((good[0] >> k) & 1 == 1));
    }
    let round = ok(&mut s);
    assert!([left, right, top].iter().all(|&f| hidden(&s, f)));
    let whole = 40.0 * (PI * 5.0 + 2.0 * 25.0);
    assert!((area(&s, round) - whole).abs() < 1e-3);
    round_trip(&mut s, round);
}
