// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges, joins and copies in Artisan (docs/design/artisan-core.md §13): graphs built through
//! `artisan_edit` as the canvas and agents build them.
//!
//! - A tube's face divided into cells; a hole at each cell centre.
//! - A swept handrail: lines joined, their corners rounded, piped, capped.
//! - A filleted bracket: its vertical edges chosen by a filter and rounded;
//!   a block's vertical edges chamfered.
//! - Intersections and projections with known answers.
//! - Copy and paste of nodes with their wires is one Undo step; the value
//!   viewer lists what it is given.

use crate::artisan::{ArtisanEdit, Fragment, OUTPUT};
use crate::doc::FeatureId;
use crate::session::Session;
use glam::DVec3;
use kangal_artisan::{NodeId, NodeState, OutputKind, PortFlags, PortRef, Value};
use std::f64::consts::PI;

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap()
}

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} is not {b}");
}

fn port(node: u32, port: &str) -> PortRef {
    PortRef::new(NodeId(node), port)
}

fn edit(s: &mut Session, graph: FeatureId, e: ArtisanEdit) -> Option<u32> {
    s.artisan_edit(graph, &e)
        .unwrap_or_else(|err| panic!("{e:?}: {err}"))
}

fn add(s: &mut Session, graph: FeatureId, ty: &str) -> u32 {
    edit(
        s,
        graph,
        ArtisanEdit::AddNode {
            ty: ty.into(),
            at: None,
        },
    )
    .expect("a node id")
}

fn connect(s: &mut Session, graph: FeatureId, from: (u32, &str), to: (u32, &str)) {
    edit(
        s,
        graph,
        ArtisanEdit::Connect {
            from: port(from.0, from.1),
            to: port(to.0, to.1),
        },
    );
}

fn set(s: &mut Session, graph: FeatureId, node: u32, input: &str, v: Value) {
    edit(
        s,
        graph,
        ArtisanEdit::SetConstant {
            node: NodeId(node),
            port: input.into(),
            values: vec![v],
        },
    );
}

/// Far out a canvas can no longer tell places apart: what looks for a free
/// one there would not end.
#[test]
fn a_block_is_not_put_off_the_canvas() {
    let mut s = Session::new();
    let graph = new_graph(&mut s);
    let node = NodeId(add(&mut s, graph, "input.number@1"));
    let to = |at| ArtisanEdit::Move { node, at };
    edit(&mut s, graph, to([500.0, -40.0]));
    for far in [1.0e9, f32::INFINITY, f32::NAN] {
        assert!(s.artisan_edit(graph, &to([far, 0.0])).is_err(), "{far}");
    }
    let places = &s.artisan(graph).unwrap().graph.layout.positions;
    assert_eq!(places[&node], [500.0, -40.0]);
    // The next block finds its place wherever the canvas says it looks.
    s.set_graph_place([f32::MAX, f32::INFINITY]);
    for _ in 0..6 {
        s.place_block(graph, "input.number@1").unwrap();
    }
}

fn number(s: &mut Session, graph: FeatureId, node: u32, input: &str, v: f64) {
    set(s, graph, node, input, Value::Number(v));
}

fn point(s: &mut Session, graph: FeatureId, node: u32, input: &str, p: [f64; 3]) {
    set(s, graph, node, input, Value::Point(DVec3::from_array(p)));
}

fn option(s: &mut Session, graph: FeatureId, node: u32, name: &str, v: &str) {
    edit(
        s,
        graph,
        ArtisanEdit::SetOption {
            node: NodeId(node),
            name: name.into(),
            value: Value::Text(v.into()),
        },
    );
}

fn flags(s: &mut Session, graph: FeatureId, node: u32, input: &str, f: PortFlags) {
    edit(
        s,
        graph,
        ArtisanEdit::SetFlags {
            node: NodeId(node),
            port: input.into(),
            flags: f,
        },
    );
}

fn publish(s: &mut Session, g: FeatureId, name: &str, kind: OutputKind, from: (u32, &str)) {
    edit(
        s,
        g,
        ArtisanEdit::Publish {
            name: name.into(),
            kind,
            from: port(from.0, from.1),
        },
    );
}

fn new_graph(s: &mut Session) -> FeatureId {
    assert!(s.run("artisan_create"));
    last(s)
}

fn all_ok(s: &Session, g: FeatureId) {
    let r = s.artisan_results(g).unwrap();
    let failed: Vec<_> = r
        .states
        .iter()
        .filter(|(_, st)| *st != NodeState::Ok)
        .collect();
    assert_eq!(r.error, None, "{failed:?}");
    for (node, state) in &r.states {
        assert_eq!(*state, NodeState::Ok, "node {}", node.0);
    }
}

/// The published number `name`.
fn published(s: &Session, g: FeatureId, name: &str) -> f64 {
    s.artisan_results(g)
        .unwrap()
        .numbers
        .iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("no number {name}"))
        .1
}

/// The sum of the published numbers `name` (`name.0`, `name.1`, ... when
/// it gives several).
fn published_sum(s: &Session, g: FeatureId, name: &str) -> f64 {
    let prefix = format!("{name}.");
    let found: Vec<f64> = s
        .artisan_results(g)
        .unwrap()
        .numbers
        .iter()
        .filter(|(n, _)| n == name || n.starts_with(&prefix))
        .map(|(_, v)| *v)
        .collect();
    assert!(!found.is_empty(), "no number {name}");
    found.iter().sum()
}

/// The published points `name`.
fn published_points(s: &Session, g: FeatureId, name: &str) -> Vec<DVec3> {
    s.artisan_results(g)
        .unwrap()
        .points
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no points {name}"))
        .points
        .clone()
}

/// A measure of `from`, its `what` (length, area, volume) published as
/// `name`.
fn measure(s: &mut Session, g: FeatureId, from: (u32, &str), what: &str, name: &str) -> u32 {
    let m = add(s, g, "geometry.measure@1");
    connect(s, g, from, (m, "geometry"));
    publish(s, g, name, OutputKind::Number, (m, what));
    m
}

/// The solid of the Artisan feature `g`, checked.
fn solid_of(s: &Session, g: FeatureId) -> kangal_kernel::brep::Solid {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let body = s.cx.build.body(g).expect("the graph made a body");
    assert_eq!(kangal_kernel::check_solid(&body.solid), Ok(()));
    body.solid.clone()
}

fn volume_of(s: &Session, g: FeatureId) -> f64 {
    crate::measure::solid_properties(&solid_of(s, g))
        .unwrap()
        .volume
}

fn graft() -> PortFlags {
    PortFlags {
        graft: true,
        ..PortFlags::default()
    }
}

fn flatten() -> PortFlags {
    PortFlags {
        flatten: true,
        ..PortFlags::default()
    }
}

#[test]
fn a_divided_tube_face_carries_a_hole_at_each_cell_centre() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    // The tube: a 30/25 annulus, 40 high.
    let outer = add(&mut s, g, "curve.circle@1");
    number(&mut s, g, outer, "radius", 30.0);
    let inner = add(&mut s, g, "curve.circle@1");
    number(&mut s, g, inner, "radius", 25.0);
    let tube = add(&mut s, g, "solid.extrude@1");
    connect(&mut s, g, (outer, "curve"), (tube, "profile"));
    connect(&mut s, g, (inner, "curve"), (tube, "profile"));
    number(&mut s, g, tube, "height", 40.0);
    // Its outer face, as a surface of its own, divided 6 x 2.
    let skin = add(&mut s, g, "surface.extrude@1");
    connect(&mut s, g, (outer, "curve"), (skin, "curves"));
    number(&mut s, g, skin, "height", 40.0);
    let divide = add(&mut s, g, "surface.divide@1");
    connect(&mut s, g, (skin, "surface"), (divide, "surface"));
    set(&mut s, g, divide, "u", Value::Integer(6));
    set(&mut s, g, divide, "v", Value::Integer(2));
    option(&mut s, g, divide, "at", "centres");
    publish(&mut s, g, "centres", OutputKind::Point, (divide, "points"));
    // A hole of radius 3 square to the face at each centre.
    let hole = add(&mut s, g, "curve.circle@1");
    connect(&mut s, g, (divide, "frames"), (hole, "plane"));
    number(&mut s, g, hole, "radius", 3.0);
    let pin = add(&mut s, g, "solid.extrude@1");
    connect(&mut s, g, (hole, "curve"), (pin, "profile"));
    flags(&mut s, g, pin, "profile", graft());
    number(&mut s, g, pin, "height", 20.0);
    set(&mut s, g, pin, "symmetric", Value::Bool(true));
    let cut = add(&mut s, g, "solid.boolean@1");
    option(&mut s, g, cut, "operation", "difference");
    connect(&mut s, g, (tube, "body"), (cut, "body"));
    connect(&mut s, g, (pin, "body"), (cut, "tools"));
    flags(&mut s, g, cut, "tools", flatten());
    let out = add(&mut s, g, OUTPUT);
    connect(&mut s, g, (cut, "body"), (out, "geometry"));
    all_ok(&s, g);
    // Twelve centres on the face, at heights 10 and 30.
    let centres = published_points(&s, g, "centres");
    assert_eq!(centres.len(), 12);
    for p in &centres {
        near(p.truncate().length(), 30.0, 1e-6);
        assert!(
            (p.z - 10.0).abs() < 1e-6 || (p.z - 30.0).abs() < 1e-6,
            "{p}"
        );
    }
    // Every hole goes through the 5 mm wall: about pi 3² 5 each.
    let tube_volume = PI * (900.0 - 625.0) * 40.0;
    let removed = tube_volume - volume_of(&s, g);
    let one = PI * 9.0 * 5.0;
    assert!(
        removed > 12.0 * one * 0.97 && removed < 12.0 * one * 1.1,
        "{removed} vs {}",
        12.0 * one
    );
    // The cells of the face tile it.
    measure(&mut s, g, (divide, "cells"), "area", "cells");
    near(
        published_sum(&s, g, "cells"),
        2.0 * PI * 30.0 * 40.0,
        1e-6 * 7540.0,
    );
}

/// Lines through `pts`, each its own node, all wired into `to`.
fn lines_into(s: &mut Session, g: FeatureId, pts: &[[f64; 3]], to: (u32, &str)) {
    for w in pts.windows(2) {
        let l = add(s, g, "curve.line@1");
        point(s, g, l, "start", w[0]);
        point(s, g, l, "end", w[1]);
        connect(s, g, (l, "curve"), to);
    }
}

#[test]
fn a_handrail_is_joined_rounded_and_piped() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let join = add(&mut s, g, "curve.join@1");
    // Three lines out of order are one curve all the same.
    lines_into(
        &mut s,
        g,
        &[[200.0, 0.0, 0.0], [200.0, 150.0, 0.0], [200.0, 150.0, 90.0]],
        (join, "curves"),
    );
    lines_into(
        &mut s,
        g,
        &[[0.0, 0.0, 0.0], [200.0, 0.0, 0.0]],
        (join, "curves"),
    );
    let round = add(&mut s, g, "curve.fillet@1");
    connect(&mut s, g, (join, "curve"), (round, "curve"));
    number(&mut s, g, round, "radius", 30.0);
    measure(&mut s, g, (round, "curve"), "length", "path");
    let pipe = add(&mut s, g, "surface.pipe@1");
    connect(&mut s, g, (round, "curve"), (pipe, "curve"));
    number(&mut s, g, pipe, "radius", 10.0);
    set(&mut s, g, pipe, "cap", Value::Bool(true));
    let out = add(&mut s, g, OUTPUT);
    connect(&mut s, g, (pipe, "geometry"), (out, "geometry"));
    all_ok(&s, g);
    // 440 of lines less 30 at each side of two corners, plus two quarter
    // circles of 30.
    let path = 440.0 - 4.0 * 30.0 + 2.0 * 30.0 * PI / 2.0;
    near(published(&s, g, "path"), path, 1e-6);
    // A pipe about a path that bends wider than it is: pi r² L.
    let v = volume_of(&s, g);
    near(v, PI * 100.0 * path, 2e-3 * v);
    // A sharp path cannot be piped: the error says how to go on.
    number(&mut s, g, round, "radius", 0.0);
    let r = s.artisan_results(g).unwrap();
    assert!(r
        .states
        .iter()
        .any(|(n, st)| n.0 == pipe && matches!(st, NodeState::Error(e) if e.contains("round it"))));
    // A radius too large for the 90 mm leg is refused in words.
    number(&mut s, g, round, "radius", 100.0);
    let r = s.artisan_results(g).unwrap();
    assert!(r
        .states
        .iter()
        .any(|(n, st)| n.0 == round
            && matches!(st, NodeState::Error(e) if e.contains("does not fit"))));
}

#[test]
fn a_planar_corner_between_a_line_and_an_arc_is_rounded() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    // A D shape: a line, a half circle tangent to it, two more lines.
    let join = add(&mut s, g, "curve.join@1");
    lines_into(
        &mut s,
        g,
        &[[0.0, 0.0, 0.0], [40.0, 0.0, 0.0]],
        (join, "curves"),
    );
    let centre = add(&mut s, g, "vector.plane@1");
    point(&mut s, g, centre, "origin", [40.0, 10.0, 0.0]);
    let arc = add(&mut s, g, "curve.arc@1");
    connect(&mut s, g, (centre, "plane"), (arc, "plane"));
    number(&mut s, g, arc, "radius", 10.0);
    number(&mut s, g, arc, "start", -PI / 2.0);
    number(&mut s, g, arc, "end", PI / 2.0);
    connect(&mut s, g, (arc, "curve"), (join, "curves"));
    lines_into(
        &mut s,
        g,
        &[[40.0, 20.0, 0.0], [0.0, 20.0, 0.0], [0.0, 0.0, 0.0]],
        (join, "curves"),
    );
    let round = add(&mut s, g, "curve.fillet@1");
    connect(&mut s, g, (join, "curve"), (round, "curve"));
    number(&mut s, g, round, "radius", 5.0);
    // Still planar: it extrudes.
    let plate = add(&mut s, g, "solid.extrude@1");
    connect(&mut s, g, (round, "curve"), (plate, "profile"));
    number(&mut s, g, plate, "height", 2.0);
    let out = add(&mut s, g, OUTPUT);
    connect(&mut s, g, (plate, "body"), (out, "geometry"));
    all_ok(&s, g);
    // The two sharp corners lose (1 - pi/4) r² each; the tangent joints
    // of the half circle stay as they are.
    let area = 800.0 + PI * 100.0 / 2.0 - 2.0 * 25.0 * (1.0 - PI / 4.0);
    near(volume_of(&s, g), 2.0 * area, 1e-6);
}

#[test]
fn a_bracket_has_its_vertical_edges_filleted_and_a_block_chamfered() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let outline = add(&mut s, g, "curve.polyline@1");
    let pts = [
        [0.0, 0.0, 0.0],
        [60.0, 0.0, 0.0],
        [60.0, 10.0, 0.0],
        [10.0, 10.0, 0.0],
        [10.0, 50.0, 0.0],
        [0.0, 50.0, 0.0],
    ];
    edit(
        &mut s,
        g,
        ArtisanEdit::SetConstant {
            node: NodeId(outline),
            port: "points".into(),
            values: pts
                .iter()
                .map(|p| Value::Point(DVec3::from_array(*p)))
                .collect(),
        },
    );
    set(&mut s, g, outline, "closed", Value::Bool(true));
    let bracket = add(&mut s, g, "solid.extrude@1");
    connect(&mut s, g, (outline, "curve"), (bracket, "profile"));
    number(&mut s, g, bracket, "height", 30.0);
    // The edges along Z, by a filter: the six corners of the L.
    let edges = add(&mut s, g, "body.edges@1");
    connect(&mut s, g, (bracket, "body"), (edges, "geometry"));
    set(&mut s, g, edges, "parallel", Value::Vector(DVec3::Z));
    option(&mut s, g, edges, "type", "line");
    let count = add(&mut s, g, "list.length@1");
    connect(&mut s, g, (edges, "indices"), (count, "list"));
    publish(&mut s, g, "edges", OutputKind::Number, (count, "length"));
    let round = add(&mut s, g, "solid.fillet@1");
    connect(&mut s, g, (bracket, "body"), (round, "body"));
    connect(&mut s, g, (edges, "indices"), (round, "edges"));
    number(&mut s, g, round, "radius", 2.0);
    let out = add(&mut s, g, OUTPUT);
    connect(&mut s, g, (round, "body"), (out, "geometry"));
    all_ok(&s, g);
    near(published(&s, g, "edges"), 6.0, 0.0);
    // Five outer corners lose (1 - pi/4) r² h each, the inner one gains it.
    let corner = (1.0 - PI / 4.0) * 4.0 * 30.0;
    near(volume_of(&s, g), 30000.0 - 4.0 * corner, 1e-6 * 30000.0);
    // An edge index past the body's is an error in words (the wire taken
    // off first: a wired input does not read its constant).
    edit(
        &mut s,
        g,
        ArtisanEdit::Disconnect {
            from: port(edges, "indices"),
            to: port(round, "edges"),
        },
    );
    set(&mut s, g, round, "edges", Value::Integer(999));
    let r = s.artisan_results(g).unwrap();
    assert!(r
        .states
        .iter()
        .any(|(n, st)| n.0 == round
            && matches!(st, NodeState::Error(e) if e.contains("no edge 999"))));
    // Wired again, the graph builds once more (and the part has no error).
    connect(&mut s, g, (edges, "indices"), (round, "edges"));
    all_ok(&s, g);

    // A 20 mm block with its four vertical edges chamfered by 2.
    let g = new_graph(&mut s);
    let block = add(&mut s, g, "solid.box@1");
    number(&mut s, g, block, "x", 20.0);
    number(&mut s, g, block, "y", 20.0);
    number(&mut s, g, block, "z", 20.0);
    let edges = add(&mut s, g, "body.edges@1");
    connect(&mut s, g, (block, "body"), (edges, "geometry"));
    set(&mut s, g, edges, "parallel", Value::Vector(DVec3::Z));
    let bevel = add(&mut s, g, "solid.chamfer@1");
    connect(&mut s, g, (block, "body"), (bevel, "body"));
    connect(&mut s, g, (edges, "indices"), (bevel, "edges"));
    number(&mut s, g, bevel, "length", 2.0);
    let out = add(&mut s, g, OUTPUT);
    connect(&mut s, g, (bevel, "body"), (out, "geometry"));
    all_ok(&s, g);
    near(volume_of(&s, g), 8000.0 - 4.0 * 2.0 * 20.0, 1e-6 * 8000.0);
}

#[test]
fn intersections_and_projections_give_known_answers() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    // Two circles of 10, their centres 10 apart: they cross at x = 5.
    let a = add(&mut s, g, "curve.circle@1");
    number(&mut s, g, a, "radius", 10.0);
    let moved = add(&mut s, g, "vector.plane@1");
    point(&mut s, g, moved, "origin", [10.0, 0.0, 0.0]);
    let b = add(&mut s, g, "curve.circle@1");
    connect(&mut s, g, (moved, "plane"), (b, "plane"));
    number(&mut s, g, b, "radius", 10.0);
    let cc = add(&mut s, g, "intersect.curve_curve@1");
    connect(&mut s, g, (a, "curve"), (cc, "a"));
    connect(&mut s, g, (b, "curve"), (cc, "b"));
    publish(&mut s, g, "cc", OutputKind::Point, (cc, "points"));
    // A vertical line through a 20 mm block centred on the origin.
    let block = add(&mut s, g, "solid.box@1");
    number(&mut s, g, block, "x", 20.0);
    number(&mut s, g, block, "y", 20.0);
    number(&mut s, g, block, "z", 20.0);
    set(&mut s, g, block, "centred", Value::Bool(true));
    let pole = add(&mut s, g, "curve.line@1");
    point(&mut s, g, pole, "start", [1.0, 2.0, -30.0]);
    point(&mut s, g, pole, "end", [1.0, 2.0, 30.0]);
    let cs = add(&mut s, g, "intersect.curve_surface@1");
    connect(&mut s, g, (pole, "curve"), (cs, "curve"));
    connect(&mut s, g, (block, "body"), (cs, "surface"));
    publish(&mut s, g, "cs", OutputKind::Point, (cs, "points"));
    // A flat strip through the block's middle: a square of 20.
    let edge = add(&mut s, g, "curve.line@1");
    point(&mut s, g, edge, "start", [-50.0, 0.0, 0.0]);
    point(&mut s, g, edge, "end", [50.0, 0.0, 0.0]);
    let strip = add(&mut s, g, "surface.extrude@1");
    connect(&mut s, g, (edge, "curve"), (strip, "curves"));
    set(&mut s, g, strip, "direction", Value::Vector(DVec3::Z));
    number(&mut s, g, strip, "height", 100.0);
    set(&mut s, g, strip, "symmetric", Value::Bool(true));
    let ss = add(&mut s, g, "intersect.surface_surface@1");
    connect(&mut s, g, (strip, "surface"), (ss, "a"));
    connect(&mut s, g, (block, "body"), (ss, "b"));
    measure(&mut s, g, (ss, "curve"), "length", "ss");
    // A slanted segment projected onto the xy plane: its run, 10.
    let slant = add(&mut s, g, "curve.line@1");
    point(&mut s, g, slant, "start", [0.0, 5.0, 5.0]);
    point(&mut s, g, slant, "end", [10.0, 5.0, 15.0]);
    let flat = add(&mut s, g, "curve.project_plane@1");
    connect(&mut s, g, (slant, "curve"), (flat, "curve"));
    measure(&mut s, g, (flat, "curve"), "length", "flat");
    // The same segment projected square onto the strip (y = 0): it keeps
    // its length.
    let on = add(&mut s, g, "curve.project@1");
    connect(&mut s, g, (slant, "curve"), (on, "curve"));
    connect(&mut s, g, (strip, "surface"), (on, "onto"));
    measure(&mut s, g, (on, "curve"), "length", "on_strip");
    all_ok(&s, g);
    let cc = published_points(&s, g, "cc");
    assert_eq!(cc.len(), 2, "{cc:?}");
    for p in &cc {
        near(p.x, 5.0, 1e-6);
        near(p.y.abs(), 75f64.sqrt(), 1e-6);
    }
    let mut cs = published_points(&s, g, "cs");
    cs.sort_by(|a, b| a.z.total_cmp(&b.z));
    assert_eq!(cs.len(), 2, "{cs:?}");
    near(cs[0].z, -10.0, 1e-6);
    near(cs[1].z, 10.0, 1e-6);
    near(published(&s, g, "ss"), 80.0, 1e-6);
    near(published(&s, g, "flat"), 10.0, 1e-6);
    near(published(&s, g, "on_strip"), 200f64.sqrt(), 1e-6);
}

#[test]
fn faces_and_vertices_of_a_block_are_listed() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let block = add(&mut s, g, "solid.box@1");
    let faces = add(&mut s, g, "body.faces@1");
    connect(&mut s, g, (block, "body"), (faces, "geometry"));
    publish(&mut s, g, "area", OutputKind::Number, (faces, "areas"));
    publish(&mut s, g, "normals", OutputKind::Point, (faces, "normals"));
    let corners = add(&mut s, g, "body.vertices@1");
    connect(&mut s, g, (block, "body"), (corners, "geometry"));
    publish(&mut s, g, "corners", OutputKind::Point, (corners, "points"));
    all_ok(&s, g);
    near(published_sum(&s, g, "area"), 600.0, 1e-9);
    let normals = published_points(&s, g, "normals");
    assert_eq!(normals.len(), 6);
    for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
        for n in [axis, -axis] {
            assert!(normals.iter().any(|m| m.distance(n) < 1e-9), "{n}");
        }
    }
    assert_eq!(published_points(&s, g, "corners").len(), 8);
}

#[test]
fn copied_nodes_paste_with_their_wires_in_one_undo_step() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let a = add(&mut s, g, "curve.circle@1");
    number(&mut s, g, a, "radius", 4.0);
    let b = add(&mut s, g, "solid.extrude@1");
    connect(&mut s, g, (a, "curve"), (b, "profile"));
    number(&mut s, g, b, "height", 3.0);
    // A third node outside the copy, wired to it: that wire stays behind.
    let out = add(&mut s, g, OUTPUT);
    connect(&mut s, g, (b, "body"), (out, "geometry"));
    let graph = s.artisan(g).unwrap().graph.clone();
    let fragment = Fragment::of(&graph, &[NodeId(a), NodeId(b)]);
    assert_eq!((fragment.nodes.len(), fragment.wires.len()), (2, 1));
    let (nodes, wires) = (graph.graph.nodes.len(), graph.graph.wires.len());
    let first = edit(
        &mut s,
        g,
        ArtisanEdit::Paste {
            fragment: fragment.clone(),
            offset: [40.0, 40.0],
        },
    )
    .expect("the first new node");
    let after = s.artisan(g).unwrap().graph.clone();
    assert_eq!(after.graph.nodes.len(), nodes + 2);
    assert_eq!(after.graph.wires.len(), wires + 1);
    // The copies keep their values and are wired to each other.
    let (na, nb) = (NodeId(first), NodeId(first + 1));
    assert_eq!(
        after.graph.node(na).unwrap().constants.get("radius"),
        Some(&vec![Value::Number(4.0)])
    );
    assert!(after
        .graph
        .wires
        .iter()
        .any(|w| w.from == PortRef::new(na, "curve") && w.to == PortRef::new(nb, "profile")));
    assert!(!after.graph.wires.iter().any(|w| w.from.node == nb));
    all_ok(&s, g);
    // One Undo takes the whole paste back.
    assert!(s.run("undo"));
    let undone = s.artisan(g).unwrap().graph.clone();
    assert_eq!(undone.graph.nodes.len(), nodes);
    assert_eq!(undone.graph.wires.len(), wires);
    // A paste of nothing is refused, and changes nothing.
    assert!(s
        .artisan_edit(
            g,
            &ArtisanEdit::Paste {
                fragment: Fragment::default(),
                offset: [0.0, 0.0],
            },
        )
        .is_err());
    // The copy goes into another graph as well.
    let other = new_graph(&mut s);
    edit(
        &mut s,
        other,
        ArtisanEdit::Paste {
            fragment,
            offset: [0.0, 0.0],
        },
    );
    assert_eq!(s.artisan(other).unwrap().graph.graph.nodes.len(), 2);
    all_ok(&s, other);
}

#[test]
fn the_value_viewer_lists_branches_and_values() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let grid = add(&mut s, g, "vector.grid@1");
    set(&mut s, g, grid, "count_x", Value::Integer(3));
    set(&mut s, g, grid, "count_y", Value::Integer(2));
    let view = add(&mut s, g, kangal_artisan::nodes::VIEWER);
    connect(&mut s, g, (grid, "points"), (view, "data"));
    all_ok(&s, g);
    let report = s.artisan_report(g, false).unwrap();
    let listing = &report.node(NodeId(view)).unwrap().listing;
    // Three branches of two points: a path line and two value lines each.
    assert_eq!(listing.len(), 9, "{listing:?}");
    assert!(listing[0].starts_with("{0}"), "{listing:?}");
    assert!(listing[1].starts_with("  0  {"), "{listing:?}");
    // Other nodes list nothing.
    assert!(report.node(NodeId(grid)).unwrap().listing.is_empty());
}
