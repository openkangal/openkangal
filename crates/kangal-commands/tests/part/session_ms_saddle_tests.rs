// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bicycle saddle (multi_sections.md): a seat post, a clamp, two rails and a
//! shell as a Multi-sections Solid through four slots (Elongated Holes on
//! planes across x), Ratio coupling. The same input must always give the same
//! solid. The saddle is built here with different mouse paths in the sketches
//! (the solver starts from other points: other rounding in the solved slots),
//! in fresh sessions and after other geometry (other kernel cache contents),
//! and every run must give the very same shell.

use super::rib_tests::{circle, last, sketch, v, XY, YZ, ZX};
use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use glam::DVec2;

/// A plane parallel to yz at `x`.
fn plane_x(s: &mut Session, x: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_plane"));
    let yz = s.cx.doc.state.features[YZ].id;
    s.click(yz, false);
    s.set_field("f_pl_offset", FieldValue::Length(x));
    s.ok();
    assert_eq!(s.error, None, "the plane at {x} was refused");
    last(s)
}

/// A slot (Elongated Hole) with centres (±`half`, `z`) and radius `r` on
/// a plane parallel to yz at `x`, drawn with the tool: the centres are
/// clicked, the radius is typed after the mouse went to `wander` (another
/// mouse path leaves other rounding in the solved geometry).
fn slot(s: &mut Session, x: f64, half: f64, r: f64, z: f64, wander: DVec2) -> FeatureId {
    let plane = plane_x(s, x);
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(plane, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    assert!(s.run("elongated_hole"));
    s.hover(v(-half, z) + wander * 0.37, 0.0);
    s.point(v(-half, z), 0.0);
    s.hover(v(half, z) - wander, 0.0);
    s.point(v(half, z), 0.0);
    s.hover(v(half, z + r) + wander, 0.0);
    s.set_live("lf_radius", Some(FieldValue::Length(r)));
    assert_eq!(s.active_id(), None, "the slot is finished");
    assert!(s.run("exit_sketch"));
    id
}

/// Pads the last sketch by `length` on both sides.
fn pad_mirrored(s: &mut Session, length: f64) {
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
}

/// What a run of the saddle gives: the body's volume, faces and edges and
/// the exact bits of its vertices near the saddle (the pad built first, if
/// any, left out), in order.
#[derive(Debug, PartialEq)]
struct Outcome {
    volume: u64,
    faces: usize,
    edges: usize,
    vertices: Vec<[u64; 3]>,
}

/// The saddle; `wander` moves the mouse path, `before` builds other
/// geometry first (a pad off to the side: other contents of the kernel's
/// caches when the shell is made).
fn saddle(wander: DVec2, before: bool) -> Outcome {
    let mut s = Session::new();
    if before {
        sketch(&mut s, XY, &[circle(300.0, 0.0, 30.0)]);
        assert!(s.run("pad"));
        s.set_field("f_length", FieldValue::Length(40.0));
        s.ok();
        assert_eq!(s.error, None);
    }
    // The post: a circle R13 on xy padded both ways.
    sketch(&mut s, XY, &[circle(0.0, 0.0, 13.0)]);
    pad_mirrored(&mut s, 60.0);
    // The clamp: a cylinder R12 across y at z 12 (zx sketch: u is z).
    sketch(&mut s, ZX, &[circle(12.0, 0.0, 12.0)]);
    pad_mirrored(&mut s, 25.0);
    // The rails: R3.5 along x at y ±20, z 26 (yz sketch: u is y, v is z).
    sketch(
        &mut s,
        YZ,
        &[circle(20.0, 26.0, 3.5), circle(-20.0, 26.0, 3.5)],
    );
    pad_mirrored(&mut s, 70.0);
    let sections: Vec<FeatureId> = [
        (-120.0, 55.0, 20.0, 45.0),
        (-50.0, 42.0, 18.0, 44.0),
        (60.0, 16.0, 14.0, 42.0),
        (140.0, 5.0, 12.0, 44.0),
    ]
    .iter()
    .map(|&(x, half, r, z)| slot(&mut s, x, half, r, z, wander))
    .collect();
    s.click_empty();
    assert!(s.run("multi_sections"));
    for &id in &sections {
        s.click(id, false);
    }
    s.ok();
    assert_eq!(s.error, None, "the shell was refused (mouse path {wander})");
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let shape = s.cx.build.shapes.first().expect("the body has material");
    let mut vertices: Vec<[u64; 3]> = shape
        .solid
        .vertices
        .iter()
        .filter(|p| p.x < 250.0)
        .map(|p| p.to_array().map(f64::to_bits))
        .collect();
    vertices.sort_unstable();
    Outcome {
        volume: shape.mesh.volume().to_bits(),
        faces: shape.solid.faces.len(),
        edges: shape.solid.edges.len(),
        vertices,
    }
}

#[test]
fn the_saddle_shell_is_the_same_every_time() {
    let first = saddle(DVec2::new(3.0, 2.0), false);
    // Post, clamp, rails and the shell's two sides and two ends, cut by
    // each other.
    assert!(first.faces >= 12, "{first:?}");
    assert_eq!(
        saddle(DVec2::new(-7.0, 11.0), false),
        first,
        "another mouse path"
    );
    // The pad built first only adds its own faces and vertices.
    let after = saddle(DVec2::new(0.5, -4.0), true);
    assert_eq!(
        after.vertices, first.vertices,
        "another mouse path, other geometry first"
    );
}
