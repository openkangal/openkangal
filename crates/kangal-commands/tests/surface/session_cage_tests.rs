// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cage Skin (docs/design/cage.md): a smooth surface shaped by a coarse cage.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::steps::*;
use glam::DVec3;

const WHAT: &str = "f_cage_what";
const PICKED: &str = "f_cage_picked";
const ACT: &str = "f_cage_act";
const APPLY: &str = "f_cage_apply";
const EDGES: usize = 1;
const FACES: usize = 2;
const PUSH: usize = 1;
const SHARPEN: usize = 3;
const DELETE: usize = 8;

/// The highest and the lowest place of a surface along a way.
fn reach(s: &Session, id: FeatureId, way: DVec3) -> [f64; 2] {
    let mesh = kangal_kernel::tess::tessellate(sheet(s, id));
    let all = mesh.tris.iter().flat_map(|t| t.p).map(|p| p.dot(way));
    all.fold([f64::MAX, f64::MIN], |[a, b], x| [a.min(x), b.max(x)])
}

#[track_caller]
fn press(s: &mut Session, key: &str) {
    s.press(key);
    assert_eq!(s.error, None);
}

#[test]
fn a_face_is_pushed_out_and_the_skin_becomes_a_body() {
    let mut s = Session::new();
    assert!(s.run("gsd_cage"));
    // The box of 100 mm is there at once.
    s.set_field(WHAT, choice(FACES));
    s.set_field(ACT, choice(PUSH));
    s.press(APPLY);
    assert_eq!(s.error, Some("err_cage_pick"));
    // The four faces of its top.
    s.set_field_text(PICKED, "21, 22, 23, 24");
    s.set_field("f_cage_distance", FieldValue::Length(40.0));
    press(&mut s, APPLY);
    let made = ok(&mut s);
    assert!(sheet(&s, made).free_edges().is_empty());
    let [low, high] = reach(&s, made, DVec3::Z);
    // Flat round the middle of a side, the skin touches the cage there.
    near(low, -50.0);
    near(high, 90.0);
    round_trip(&mut s, made);

    // A pull more, taken back again.
    s.activate(made);
    s.set_field(WHAT, choice(FACES));
    s.drag_handle(20, DVec3::Z * 30.0);
    press(&mut s, "f_cage_back");
    let again = ok(&mut s);
    assert_eq!(again, made);
    let [_, same] = reach(&s, made, DVec3::Z);
    near(same, high);

    let part = s.cx.doc.main_body().unwrap();
    s.cx.doc.set_in_work(part);
    assert!(s.run("pd_close_surface"));
    s.click(made, false);
    s.ok();
    assert_eq!(s.error, None);
    let shapes = s.cx.build.shapes.iter();
    let volume: f64 = (shapes.filter(|b| !b.solid.lumps.is_empty()))
        .filter_map(|b| kangal_kernel::measure::solid_properties(&b.solid))
        .map(|p| p.volume)
        .sum();
    // The volume of the same cage refined four times, points on the skin.
    assert!((volume / 1.16545e6 - 1.0).abs() < 0.01, "{volume}");
}

/// A scan of a ball: 64 triangles round, 32 from pole to pole.
fn ball_of_triangles(radius: f64, open: bool) -> Vec<u8> {
    use std::f64::consts::{PI, TAU};
    let at = |i: usize, j: usize| {
        let (a, b) = ((i % 64) as f64 / 64.0 * TAU, j as f64 / 32.0 * PI);
        let round = if j % 32 == 0 { 0.0 } else { b.sin() };
        radius * DVec3::new(round * a.cos(), round * a.sin(), -b.cos())
    };
    let mut triangles = Vec::new();
    for j in 0..32 {
        for i in 0..64 {
            let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            if j > 0 {
                triangles.push([a, b, c]);
            }
            if j < 31 {
                triangles.push([a, c, d]);
            }
        }
    }
    if open {
        triangles.truncate(triangles.len() - 100);
    }
    let mut out = vec![0u8; 80];
    out.extend((triangles.len() as u32).to_le_bytes());
    for t in triangles {
        out.extend([0u8; 12]);
        for v in t.iter().flat_map(|p| p.to_array()) {
            out.extend((v as f32).to_le_bytes());
        }
        out.extend([0u8; 2]);
    }
    out
}

fn read(s: &Session, key: &str) -> f64 {
    match s.dialog_row(key).map(|f| f.value) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

#[test]
fn a_cage_goes_round_a_scan() {
    for open in [true, false] {
        let mut s = Session::new();
        assert!(s.import_file("scan.stl", &ball_of_triangles(20.0, open)));
        s.ok();
        assert_eq!(s.error, None);
        s.click_empty();
        let scan = id_of(&s, "Mesh.1");
        assert!(s.run("gsd_cage"));
        s.set_field("f_cage_from", choice(4));
        refused(&mut s, "err_cage_round_pick");
        s.click(scan, false);
        refused(&mut s, "err_cage_round_press");
        s.set_field("f_cage_face", FieldValue::Length(8.0));
        s.press("f_cage_lay");
        if open {
            assert_eq!(s.error, Some("err_cage_round_open"));
            continue;
        }
        assert_eq!(s.error, None);
        // Half as much again as worked out for the ball itself, and the
        // triangles lie up to 0.05 within it.
        assert!(read(&s, "f_cage_laid_mean") < 0.05);
        assert!(read(&s, "f_cage_laid_worst") < 0.14);
        near(read(&s, "f_cage_laid_size"), 8.0);
        let made = ok(&mut s);
        assert!(sheet(&s, made).free_edges().is_empty());
        for (end, wanted) in reach(&s, made, DVec3::Z).into_iter().zip([-20.0, 20.0]) {
            assert!((end - wanted).abs() < 0.2, "{end}");
        }
        round_trip(&mut s, made);
    }
}

/// Half of the box and its picture are the box.
#[test]
fn half_a_cage_and_its_picture() {
    let mut s = Session::new();
    assert!(s.run("gsd_cage"));
    let whole = ok(&mut s);
    let faces = sheet(&s, whole).faces.len();
    let long = reach(&s, whole, DVec3::X);

    assert!(s.run("gsd_cage"));
    into_box(&mut s, "f_cage_mirror");
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    refused(&mut s, "err_cage_across");
    s.set_field(WHAT, choice(FACES));
    s.set_field(ACT, choice(DELETE));
    s.set_field_text(PICKED, "1, 2, 3, 4, 9, 11, 13, 15, 17, 18, 21, 22");
    press(&mut s, APPLY);
    let half = ok(&mut s);
    assert_eq!(sheet(&s, half).faces.len(), faces);
    assert!(sheet(&s, half).free_edges().is_empty());
    for (a, b) in reach(&s, half, DVec3::X).into_iter().zip(long) {
        assert!((a - b).abs() < 1e-6, "{a} {b}");
    }
    round_trip(&mut s, half);
}

#[test]
fn an_outline_of_lines_begins_a_cage() {
    let mut s = Session::new();
    let corners = [
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 10.0],
        [10.0, 10.0],
        [10.0, 30.0],
        [0.0, 30.0],
    ];
    let mut round: Vec<_> = corners.iter().map(|[x, y]| v(*x, *y)).collect();
    round.push(round[0]);
    let sketch = sketch_on(&mut s, "xy plane", &run_of_lines(&round));
    assert!(s.run("gsd_cage"));
    s.set_field("f_cage_from", choice(3));
    refused(&mut s, "err_cage_outline");
    s.click(sketch, false);
    let made = ok(&mut s);
    let flat = sheet(&s, made);
    assert_eq!((flat.faces.len(), flat.edges.len()), (1, 6));

    // Pushed out with all its edges sharp it is a block of planes.
    s.activate(made);
    s.set_field(WHAT, choice(FACES));
    press(&mut s, "f_cage_all");
    s.set_field(ACT, choice(PUSH));
    s.set_field("f_cage_distance", FieldValue::Length(10.0));
    press(&mut s, APPLY);
    s.set_field(WHAT, choice(EDGES));
    press(&mut s, "f_cage_all");
    s.set_field(ACT, choice(SHARPEN));
    press(&mut s, APPLY);
    ok(&mut s);
    let block = sheet(&s, made);
    assert_eq!((block.faces.len(), block.edges.len()), (8, 18));
    assert_eq!(block.vertices.len(), 12);
    let Some(FeatureKind::CageSkin(x)) = s.cx.doc.feature(made).map(|f| &f.kind) else {
        panic!("a cage skin");
    };
    assert_eq!(x.cage.creases.len(), 18);
}
