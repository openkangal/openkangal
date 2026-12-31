// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free edits of a finished shape (docs/design/ducts-and-edits.md): a raised
//! area, a tube carried by its rims, a finer cage that keeps a border.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec3;

const RAISE: usize = 10;
const CARRY: usize = 11;

fn ring(r: f64) -> Vec<SketchEntity> {
    let center = v(0.0, 0.0);
    vec![SketchEntity::Circle { center, radius: r }]
}

fn places(s: &Session, id: FeatureId) -> Vec<DVec3> {
    let mesh = kangal_kernel::tess::tessellate(sheet(s, id));
    mesh.tris.iter().flat_map(|t| t.p).collect()
}

#[test]
fn an_area_is_raised() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(-50.0, 0.0), v(50.0, 0.0)]);
    let plate = wall(&mut s, "yz plane", &line, 100.0);
    // The plate lies in z = 0 from x = 0 to 100 and y = -50 to 50.
    let outline = sketch_on(
        &mut s,
        "xy plane",
        &[SketchEntity::Circle {
            center: v(50.0, 0.0),
            radius: 30.0,
        }],
    );
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(RAISE));
    s.click(plate, false);
    into_box(&mut s, "f_deform_outline");
    s.click(outline, false);
    s.set_field("f_deform_distance", FieldValue::Length(3.0));
    s.set_field("f_deform_soft", FieldValue::Length(6.0));
    let made = ok(&mut s);
    let up = places(&s, made)
        .iter()
        .map(|p| p.z.abs())
        .fold(0.0, f64::max);
    assert!((up - 3.0).abs() < 1e-6, "{up}");
    assert_eq!(sheet(&s, made).faces.len(), 4);
    for p in places(&s, made) {
        let r = p.truncate().distance(v(50.0, 0.0));
        assert!(r < 30.0 + 1e-3 || p.z.abs() < 1e-6, "{p}");
    }
    round_trip(&mut s, made);
    s.activate(made);
    s.set_field("f_deform_soft", FieldValue::Length(40.0));
    refused(&mut s, "err_deform_raise_room");
}

#[test]
fn a_tube_is_carried_by_its_rims() {
    let mut s = Session::new();
    let tube = wall(&mut s, "xy plane", &ring(10.0), 40.0);
    // The lower rim stays, the upper one is to be 15 wide.
    let wide = wall(&mut s, "xy plane", &ring(15.0), 40.0);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(CARRY));
    s.click(tube, false);
    into_box(&mut s, "f_deform_from");
    click_edge(&mut s, tube, p3(10.0, 0.0, 0.0));
    click_edge(&mut s, tube, p3(10.0, 0.0, 40.0));
    into_box(&mut s, "f_deform_to");
    click_edge(&mut s, tube, p3(10.0, 0.0, 0.0));
    refused(&mut s, "err_deform_pairs_count");
    click_edge(&mut s, wide, p3(15.0, 0.0, 40.0));
    let made = ok(&mut s);
    let mut wide = [0.0_f64; 2];
    for p in places(&s, made) {
        for (w, z) in wide.iter_mut().zip([0.0, 40.0]) {
            if (p.z - z).abs() < 1e-3 {
                *w = w.max(p.truncate().length());
            }
        }
    }
    assert!((wide[0] - 10.0).abs() < 1e-2, "{wide:?}");
    assert!((wide[1] - 15.0).abs() < 1e-2, "{wide:?}");
    round_trip(&mut s, made);
}

#[test]
fn a_finer_cage_keeps_a_border() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 0.0), v(40.0, 0.0)]);
    let flat = wall(&mut s, "xy plane", &line, 20.0);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(9));
    s.click(flat, false);
    s.set_field("f_deform_cage_count_x", whole_number(6));
    assert_eq!(s.overlay().handles.len(), 54);
    s.set_field("f_deform_cage_local", FieldValue::Bool(true));
    into_box(&mut s, "f_deform_held");
    click_edge(&mut s, flat, p3(0.0, 0.0, 10.0));
    s.set_field("f_deform_radius", FieldValue::Length(20.0));
    // All of the end over x = 40 goes 8 along Y, and x = 0 with it if it could.
    for n in 0..54_i64 {
        s.set_field("f_deform_cage_point", whole_number(n + 1));
        s.set_field("f_deform_cage_y", FieldValue::Length(8.0));
    }
    let made = ok(&mut s);
    for p in places(&s, made) {
        let q = (p.x / 20.0).clamp(0.0, 1.0);
        let want = 8.0 * q * q * q * (10.0 - 15.0 * q + 6.0 * q * q);
        assert!((p.y - want).abs() < 0.02, "{p}: {want}");
    }
    round_trip(&mut s, made);
}
