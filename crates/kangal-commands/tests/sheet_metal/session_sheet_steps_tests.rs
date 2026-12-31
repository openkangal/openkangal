// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steps that keep a finished sheet a sheet (docs/design/sheetmetal-steps.md):
//! corners, copies of cutouts, a wall's own outline, both halves of a mirrored
//! part, and openings drawn in the flat. The flat pattern has them all.

use super::sheet_corner_tests::click_edge;
use super::sheet_holes_tests::angle;
use super::sheet_options_tests::sketch;
use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::parts;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

fn round(s: &mut Session, x: f64, y: f64, radius: f64) -> FeatureId {
    let center = DVec2::new(x, y);
    sketch(s, vec![SketchEntity::Circle { center, radius }])
}

fn lines(s: &mut Session, points: &[(f64, f64)]) -> FeatureId {
    let p: Vec<DVec2> = points.iter().map(|p| DVec2::new(p.0, p.1)).collect();
    let edge = |i: usize| SketchEntity::Line {
        a: p[i],
        b: p[(i + 1) % p.len()],
    };
    let edges = (0..p.len()).map(edge).collect();
    sketch(s, edges)
}

fn made(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    s.cx.committed.expect("a feature was made")
}

fn cutout(s: &mut Session, sketch: FeatureId) -> FeatureId {
    s.click_empty();
    assert!(s.run("sm_cutout"));
    s.click(sketch, false);
    made(s)
}

/// The area of the flat pattern, and its length.
fn flat(s: &Session) -> (f64, f64) {
    let body = s.cx.build.shapes[0].feature;
    let flat = s.flat_pattern(body).expect("a flat pattern");
    let holes = flat.region.holes.iter().map(|h| h.exact_area().abs());
    let area = flat.region.outer.exact_area() - holes.sum::<f64>();
    (area, flat.extent().x)
}

fn plane(s: &Session, name: &str) -> FeatureId {
    let all = &s.cx.doc.state.features;
    all.iter().find(|f| f.name == name).expect("a plane").id
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-5, "{a} vs {b}");
}

#[test]
fn corners_and_a_hole_are_in_the_flat_pattern() {
    let mut s = angle();
    let (whole, _) = flat(&s);
    let hole = round(&mut s, 40.0, 30.0, 4.0);
    cutout(&mut s, hole);
    s.click_empty();
    assert!(s.run("sm_corners"));
    s.set_field("f_sm_corners_size", FieldValue::Length(3.0));
    let corners = made(&mut s);
    let gone = |n: f64| n * (4.0 - PI) * 9.0 / 4.0 + PI * 16.0;
    close(flat(&s).0, whole - gone(4.0));
    // One corner is left as it is: an exception to the rule.
    assert!(matches!(
        s.cx.doc.feature(corners).unwrap().kind,
        FeatureKind::SmCorners(_)
    ));
    s.click_empty();
    assert!(s.run("undo"));
    s.click_empty();
    assert!(s.run("sm_corners"));
    s.set_field("f_sm_corners_size", FieldValue::Length(3.0));
    let low = DVec3::new(0.0, 0.0, 0.0);
    click_edge(&mut s, low, low + DVec3::Z * 2.0);
    made(&mut s);
    close(flat(&s).0, whole - gone(3.0));
}

#[test]
fn copies_of_a_cutout_leave_out_the_one_at_the_bend() {
    let mut s = angle();
    let (whole, _) = flat(&s);
    let hole = round(&mut s, 35.0, 30.0, 4.0);
    cutout(&mut s, hole);
    s.click_empty();
    // The cutout made last is what the pattern copies.
    assert!(s.run("rect_pattern"));
    let yz = plane(&s, "yz plane");
    s.click(yz, false);
    s.set_field(
        "f_pat_instances1",
        FieldValue::Integer {
            value: 4,
            min: 1,
            max: 100,
        },
    );
    s.set_field("f_pat_spacing1", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
    // At 35, 55 and 75; the one at 95 reaches the bend and is told.
    let pattern = s.cx.committed.expect("the pattern");
    assert_eq!(s.cx.build.error(pattern), Some("warn_sm_copies_left"));
    close(flat(&s).0, whole - 3.0 * PI * 16.0);
    // A sheet feature may follow.
    s.click_empty();
    assert!(s.run("sm_corners"));
    s.ok();
    assert_eq!(s.error, None);
}

#[test]
fn both_halves_are_one_sheet() {
    let mut s = angle();
    let hole = round(&mut s, 35.0, 30.0, 4.0);
    cutout(&mut s, hole);
    let (area, length) = flat(&s);
    s.click_empty();
    assert!(s.run("part_mirror"));
    let yz = plane(&s, "yz plane");
    s.click(yz, false);
    let mirror = made(&mut s);
    let kind = &s.cx.doc.feature(mirror).unwrap().kind;
    assert!(matches!(kind, FeatureKind::Mirror(m) if m.sheet));
    let (both, long) = flat(&s);
    close(both, 2.0 * area);
    close(long, 2.0 * length);
}

#[test]
fn a_wall_with_slanted_ends() {
    let mut s = angle();
    let (whole, _) = flat(&s);
    // The plate ends at 95, where the bend begins.
    let line = lines(
        &mut s,
        &[(95.0, 0.0), (95.0, 60.0), (0.0, 50.0), (0.0, 10.0)],
    );
    s.click_empty();
    assert!(s.run("sm_outline"));
    s.ok();
    assert_eq!(s.error, Some("err_sm_outline_no_sketch"));
    s.click(line, false);
    made(&mut s);
    close(flat(&s).0, whole - 95.0 * 10.0);
}

#[test]
fn an_opening_drawn_in_the_flat_is_folded_with_the_sheet() {
    let mut s = angle();
    let (whole, length) = flat(&s);
    let hole = round(&mut s, length - 8.0, 30.0, 3.0);
    s.click_empty();
    assert!(s.run("sm_cutout"));
    s.click(hole, false);
    s.set_field("f_sm_cutout_flat", FieldValue::Bool(true));
    made(&mut s);
    close(flat(&s).0, whole - PI * 9.0);
    // It stands in the wall: 8 below its upper edge at 20.
    let cut = s.cx.committed.unwrap();
    let shape = &s.cx.build.shapes[0];
    let face = shape.faces.iter().position(|f| f.feature == cut).unwrap();
    let e = &shape.solid.edges[shape.solid.faces[face].loops[0][0].edge];
    let z = e.eval(e.t0).z;
    assert!((9.0 - 1e-6..=15.0 + 1e-6).contains(&z), "{z}");
}

#[test]
fn an_edge_fillet_on_a_corner_is_read_back() {
    let mut s = angle();
    let (whole, _) = flat(&s);
    s.click_empty();
    let low = DVec3::new(0.0, 0.0, 0.0);
    click_edge(&mut s, low, low + DVec3::Z * 2.0);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(5.0));
    made(&mut s);
    close(flat(&s).0, whole - (4.0 - PI) * 25.0 / 4.0);
    parts::hole(&mut s, DVec3::new(40.0, 30.0, 2.0), |s| {
        s.set_field("f_hole_diameter", FieldValue::Length(8.0));
    });
    close(flat(&s).0, whole - (4.0 - PI) * 25.0 / 4.0 - PI * 16.0);
}
