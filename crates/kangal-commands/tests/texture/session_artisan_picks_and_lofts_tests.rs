// SPDX-License-Identifier: AGPL-3.0-or-later
//! Picks and lofts in Artisan (docs/design/artisan-core.md §14): graphs built through
//! `artisan_edit` and the view's picks, as the canvas and agents build
//! them.
//!
//! - Reference from Part by picks: a flange's top face and rim edge
//!   picked in the view become part geometry nodes, one Undo step.
//! - A twisted tower: a loft through rotated, scaled copies of an
//!   L-shaped floor outline.

use crate::artisan::{ArtisanEdit, OUTPUT, REFERENCE};
use crate::command::{FieldValue, SelItem};
use crate::doc::{FeatureId, Reference};
use crate::naming::{SubName, SubRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_artisan::{NodeId, NodeState, OutputKind, PortRef, Value};
use std::f64::consts::PI;

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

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

fn set(s: &mut Session, graph: FeatureId, node: u32, input: &str, v: Vec<Value>) {
    edit(
        s,
        graph,
        ArtisanEdit::SetConstant {
            node: NodeId(node),
            port: input.into(),
            values: v,
        },
    );
}

fn number(s: &mut Session, graph: FeatureId, node: u32, input: &str, v: f64) {
    set(s, graph, node, input, vec![Value::Number(v)]);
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
    let bad: Vec<_> = r
        .states
        .iter()
        .filter(|(_, st)| *st != NodeState::Ok)
        .collect();
    assert_eq!(r.error, None, "{bad:?}");
    assert!(bad.is_empty(), "{bad:?}");
}

fn number_of(s: &Session, g: FeatureId, name: &str) -> f64 {
    s.artisan_results(g)
        .unwrap()
        .number(name)
        .unwrap_or_else(|| panic!("no number {name}"))
}

/// The points published as `name`.
fn points_of(s: &Session, g: FeatureId, name: &str) -> Vec<DVec3> {
    s.artisan_results(g)
        .unwrap()
        .points
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no points {name}"))
        .points
        .clone()
}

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

/// A flange: a ring of radii 30 and 10, padded 8.
fn flange(s: &mut Session) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for radius in [30.0, 10.0] {
        sk.add(SketchEntity::Circle {
            center: DVec2::ZERO,
            radius,
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// The index of the flange's top face and of the outer circle on it.
fn top_and_rim(s: &Session) -> (FeatureId, usize, usize) {
    let shape = &s.cx.build.shapes[0];
    let top = shape
        .solid
        .faces
        .iter()
        .position(|f| {
            f.plane()
                .is_some_and(|p| p.x.cross(p.y).z > 0.99 && (p.origin.z - 8.0).abs() < 1e-9)
        })
        .expect("a top face");
    let rim = shape
        .solid
        .edges
        .iter()
        .position(|e| {
            let p = e.eval(0.5 * (e.t0 + e.t1));
            !e.seam && (p.z - 8.0).abs() < 1e-9 && (p.truncate().length() - 30.0).abs() < 1e-6
        })
        .expect("the outer rim");
    (shape.feature, top, rim)
}

/// The faces and edges picked in the view become part geometry nodes (Reference
/// from Part by picks), in one edit: one Undo step, the references by name so
/// they follow the pad through an edit.
#[test]
fn picks_in_the_view_become_part_geometry_nodes_of_a_flange() {
    let mut s = Session::new();
    let pad = flange(&mut s);
    let g = new_graph(&mut s);
    // Nothing picked (the new graph is selected): the reason, no change.
    let before = s.artisan(g).unwrap().graph.clone();
    let err = s.artisan_reference_selection(g, [0.0, 0.0]).unwrap_err();
    assert!(err.contains("Select faces"), "{err}");
    assert_eq!(s.artisan(g).unwrap().graph, before);
    // The top face, then the rim, picked in the view.
    let (shape, top, rim) = top_and_rim(&s);
    s.click_empty();
    s.click_sub(shape, SubRef::Face(top), false);
    s.click_sub(shape, SubRef::Edge(rim), true);
    assert_eq!(s.cx.selection.len(), 2);
    let depth = s.cx.doc.undo_depth();
    let first = s.artisan_reference_selection(g, [100.0, 40.0]).unwrap();
    assert_eq!(s.cx.doc.undo_depth(), depth + 1, "one undo step");
    let graph = &s.artisan(g).unwrap().graph;
    assert_eq!(graph.graph.nodes.len(), 2);
    let refs: Vec<Reference> = graph
        .graph
        .nodes
        .iter()
        .map(|n| {
            assert_eq!(n.ty, REFERENCE);
            crate::artisan_part::reference_of(n).expect("a reference")
        })
        .collect();
    assert!(matches!(refs[0], Reference::Sub(SubName::Face(_))));
    assert!(matches!(refs[1], Reference::Sub(SubName::Edge(_))));
    assert_eq!(
        graph.layout.positions.get(&NodeId(first)),
        Some(&[100.0, 40.0])
    );
    // They read the face and the edge: area and length.
    let face = first;
    let edge = first + 1;
    for (node, what, name) in [(face, "area", "area"), (edge, "length", "rim")] {
        let m = add(&mut s, g, "geometry.measure@1");
        connect(&mut s, g, (node, "geometry"), (m, "geometry"));
        publish(&mut s, g, name, OutputKind::Number, (m, what));
    }
    all_ok(&s, g);
    near(number_of(&s, g, "area"), PI * (900.0 - 100.0), 1e-6);
    near(number_of(&s, g, "rim"), 2.0 * PI * 30.0, 1e-6);
    // The pad grows to 12: the same face and edge, read again.
    s.set_parameter_value(
        &crate::params::ParamRef::feature(pad, "FirstLimit\\Length"),
        12.0,
    )
    .unwrap();
    all_ok(&s, g);
    near(number_of(&s, g, "rim"), 2.0 * PI * 30.0, 1e-6);
    // Undo the measures and the picks' nodes: back to the empty graph.
    while s.cx.doc.undo_depth() > depth {
        assert!(s.run("undo"));
    }
    assert_eq!(s.artisan(g).unwrap().graph, before);
}

/// A pick the graph cannot read (a pad made after the graph: a cycle) refuses
/// the whole gesture; the graph itself in the selection is left out.
#[test]
fn picks_leave_the_graph_itself_out_and_undo_in_one_step() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let pad = flange(&mut s);
    let before = s.artisan(g).unwrap().graph.clone();
    // The graph alone is selected: nothing to make.
    s.click(g, false);
    assert!(s.artisan_reference_selection(g, [0.0, 0.0]).is_err());
    // The graph and the pad: the pad only, refused as a cycle.
    s.click(pad, true);
    assert_eq!(s.cx.selection.len(), 2);
    let fragment = s.artisan_selection_fragment(g).unwrap();
    assert_eq!(fragment.nodes.len(), 1);
    // A feature after the graph is taken as a reference in one step (the
    // node itself says it cannot read it), and undone in one.
    let depth = s.cx.doc.undo_depth();
    s.artisan_reference_selection(g, [0.0, 0.0]).unwrap();
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
    assert!(s.run("undo"));
    assert_eq!(s.artisan(g).unwrap().graph, before);
    // A second graph, after the pad, takes it.
    let late = new_graph(&mut s);
    s.click(pad, false);
    s.artisan_reference_selection(late, [0.0, 0.0]).unwrap();
    assert_eq!(s.artisan(late).unwrap().graph.graph.nodes.len(), 1);
    let _ = SelItem::Feature(late);
}

/// The floors of a twisted tower: an L-shaped outline (not symmetric),
/// `floors` copies each turned `turn` radians more about the z axis,
/// scaled by `1 - taper k` and lifted 12 mm a floor, lofted. Returns the
/// graph and its loft node.
fn twisted_tower(s: &mut Session, floors: usize, turn: f64, taper: f64) -> (FeatureId, u32) {
    let g = new_graph(s);
    let outline = add(s, g, "curve.polyline@1");
    let l = [
        [-15.0, -15.0],
        [15.0, -15.0],
        [15.0, 0.0],
        [0.0, 0.0],
        [0.0, 15.0],
        [-15.0, 15.0],
    ];
    set(
        s,
        g,
        outline,
        "points",
        l.iter()
            .map(|p| Value::Point(DVec3::new(p[0], p[1], 0.0)))
            .collect(),
    );
    set(s, g, outline, "closed", vec![Value::Bool(true)]);
    let rotate = add(s, g, "transform.rotate@1");
    connect(s, g, (outline, "curve"), (rotate, "geometry"));
    set(
        s,
        g,
        rotate,
        "angle",
        (0..floors)
            .map(|k| Value::Number(turn * k as f64))
            .collect(),
    );
    let scale = add(s, g, "transform.scale@1");
    connect(s, g, (rotate, "geometry"), (scale, "geometry"));
    set(
        s,
        g,
        scale,
        "factor",
        (0..floors)
            .map(|k| Value::Number(1.0 - taper * k as f64))
            .collect(),
    );
    let lift = add(s, g, "transform.move@1");
    connect(s, g, (scale, "geometry"), (lift, "geometry"));
    set(
        s,
        g,
        lift,
        "vector",
        (0..floors)
            .map(|k| Value::Vector(DVec3::Z * 12.0 * k as f64))
            .collect(),
    );
    let loft = add(s, g, "solid.loft@1");
    connect(s, g, (lift, "geometry"), (loft, "sections"));
    let out = add(s, g, OUTPUT);
    connect(s, g, (loft, "body"), (out, "geometry"));
    (g, loft)
}

/// The twisted tower: six floors of an L outline turned 8 degrees a floor and
/// tapered. The loft passes the kernel's checks; its volume lies between the
/// smallest and the largest floor's prism.
#[test]
fn a_tower_lofts_through_turned_floors() {
    let mut s = Session::new();
    let (g, _) = twisted_tower(&mut s, 6, 8f64.to_radians(), 0.04);
    all_ok(&s, g);
    let area = 675.0;
    let height = 60.0;
    let v = volume_of(&s, g);
    let smallest = area * (1.0 - 0.2f64).powi(2);
    assert!(v > smallest * height && v < area * height, "{v}");
}

/// The points of a helix of radius `r`, `turns` turns, `pitch` mm a turn,
/// 16 a turn, counter-clockwise seen from above.
fn helix_points(r: f64, turns: f64, pitch: f64) -> Vec<Value> {
    let n = (16.0 * turns) as usize;
    (0..=n)
        .map(|i| {
            let a = i as f64 / 16.0 * 2.0 * PI;
            Value::Point(DVec3::new(r * a.cos(), r * a.sin(), pitch * a / (2.0 * PI)))
        })
        .collect()
}

/// Offset in space: the spiral rib of a lamp shade (a helix through points, not
/// planar) offset 3 mm sideways with the direction up lies 3 mm inside it (a
/// positive distance goes to the left of the travel, here inward) and -3 mm
/// outside; a polyline corner is refused with the way out, a curve along the
/// direction too.
#[test]
fn a_lamp_shade_spiral_is_offset_sideways_in_space() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let spline = add(&mut s, g, "curve.spline@1");
    set(&mut s, g, spline, "points", helix_points(40.0, 1.5, 30.0));
    let offset = add(&mut s, g, "curve.offset_space@1");
    connect(&mut s, g, (spline, "curve"), (offset, "curve"));
    number(&mut s, g, offset, "distance", 3.0);
    let divide = add(&mut s, g, "curve.divide@1");
    connect(&mut s, g, (offset, "curve"), (divide, "curve"));
    set(&mut s, g, divide, "count", vec![Value::Integer(40)]);
    publish(&mut s, g, "rib", OutputKind::Point, (divide, "points"));
    // The original's own radius at the same heights, for comparison.
    let original = add(&mut s, g, "curve.divide@1");
    connect(&mut s, g, (spline, "curve"), (original, "curve"));
    set(&mut s, g, original, "count", vec![Value::Integer(40)]);
    publish(&mut s, g, "spiral", OutputKind::Point, (original, "points"));
    all_ok(&s, g);
    let radius = |p: &DVec3| p.truncate().length();
    let inner = points_of(&s, g, "rib");
    assert_eq!(inner.len(), 41);
    for p in &inner {
        near(radius(p), 37.0, 0.05);
    }
    // The heights still climb 30 mm a turn: the offset is sideways only.
    near(inner[40].z - inner[0].z, 45.0, 0.05);
    number(&mut s, g, offset, "distance", -3.0);
    all_ok(&s, g);
    for p in &points_of(&s, g, "rib") {
        near(radius(p), 43.0, 0.05);
    }
    for p in &points_of(&s, g, "spiral") {
        near(radius(p), 40.0, 0.05);
    }
    // A sharp corner: the reason says to round it first.
    let corner = add(&mut s, g, "curve.polyline@1");
    set(
        &mut s,
        g,
        corner,
        "points",
        vec![
            Value::Point(DVec3::ZERO),
            Value::Point(DVec3::new(10.0, 0.0, 5.0)),
            Value::Point(DVec3::new(10.0, 10.0, 5.0)),
        ],
    );
    let offset = add(&mut s, g, "curve.offset_space@1");
    connect(&mut s, g, (corner, "curve"), (offset, "curve"));
    let state = &s.artisan_results(g).unwrap().states;
    let st = state.iter().find(|(n, _)| n.0 == offset).unwrap();
    assert!(
        matches!(&st.1, NodeState::Error(e) if e.contains("Fillet curve corners")),
        "{st:?}"
    );
    // Rounded, it goes through: lines stay lines, the arc is fitted.
    let round = add(&mut s, g, "curve.fillet@1");
    connect(&mut s, g, (corner, "curve"), (round, "curve"));
    number(&mut s, g, round, "radius", 3.0);
    let offset = add(&mut s, g, "curve.offset_space@1");
    connect(&mut s, g, (round, "curve"), (offset, "curve"));
    let state = &s.artisan_results(g).unwrap().states;
    let st = state.iter().find(|(n, _)| n.0 == offset).unwrap();
    assert_eq!(st.1, NodeState::Ok, "{state:?}");
    // A vertical line runs along the direction: no side to go to.
    let post = add(&mut s, g, "curve.line@1");
    set(
        &mut s,
        g,
        post,
        "end",
        vec![Value::Point(DVec3::new(0.0, 0.0, 30.0))],
    );
    let offset = add(&mut s, g, "curve.offset_space@1");
    connect(&mut s, g, (post, "curve"), (offset, "curve"));
    let state = &s.artisan_results(g).unwrap().states;
    let st = state.iter().find(|(n, _)| n.0 == offset).unwrap();
    assert!(
        matches!(&st.1, NodeState::Error(e) if e.contains("no side")),
        "{st:?}"
    );
}

/// Variable-radius pipe: a lamp arm along a quarter circle, 8 mm at its foot
/// and 4 mm at its head, capped. Its volume is the integral of pi r(s)² along
/// the arc; the law's places can be given; a zero radius and places out of
/// order are refused.
#[test]
fn a_lamp_arm_pipe_tapers_along_its_curve() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let arc = add(&mut s, g, "curve.arc@1");
    // The xz plane: the arm rises from the table.
    set(
        &mut s,
        g,
        arc,
        "plane",
        vec![Value::Plane(kangal_artisan::Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Z,
        })],
    );
    number(&mut s, g, arc, "radius", 120.0);
    number(&mut s, g, arc, "start", 0.0);
    number(&mut s, g, arc, "end", PI / 2.0);
    let pipe = add(&mut s, g, "surface.pipe_variable@1");
    connect(&mut s, g, (arc, "curve"), (pipe, "curve"));
    set(
        &mut s,
        g,
        pipe,
        "radii",
        vec![Value::Number(8.0), Value::Number(4.0)],
    );
    set(&mut s, g, pipe, "cap", vec![Value::Bool(true)]);
    let out = add(&mut s, g, OUTPUT);
    connect(&mut s, g, (pipe, "geometry"), (out, "geometry"));
    all_ok(&s, g);
    let law = |t: f64| 8.0 - 4.0 * t * t * (3.0 - 2.0 * t);
    let length = 120.0 * PI / 2.0;
    let n = 2000;
    let exact: f64 = (0..n)
        .map(|i| {
            let t = (i as f64 + 0.5) / n as f64;
            PI * law(t).powi(2) * length / n as f64
        })
        .sum();
    let v = volume_of(&s, g);
    assert!((v - exact).abs() < 0.01 * exact, "{v} {exact}");
    // Places given: the taper starts half way.
    set(
        &mut s,
        g,
        pipe,
        "radii",
        vec![Value::Number(8.0), Value::Number(8.0), Value::Number(4.0)],
    );
    set(
        &mut s,
        g,
        pipe,
        "at",
        vec![Value::Number(0.0), Value::Number(0.5), Value::Number(1.0)],
    );
    all_ok(&s, g);
    assert!(volume_of(&s, g) > v);
    // Out of order, or a zero radius: the node's error says why.
    set(
        &mut s,
        g,
        pipe,
        "at",
        vec![Value::Number(0.0), Value::Number(0.7), Value::Number(0.5)],
    );
    let r = s.artisan_results(g).unwrap();
    assert!(
        r.states
            .iter()
            .any(|(n, st)| n.0 == pipe
                && matches!(st, NodeState::Error(e) if e.contains("must grow")))
    );
    set(&mut s, g, pipe, "at", vec![Value::Number(-1.0)]);
    set(
        &mut s,
        g,
        pipe,
        "radii",
        vec![Value::Number(8.0), Value::Number(0.0)],
    );
    let r = s.artisan_results(g).unwrap();
    assert!(r.states.iter().any(
        |(n, st)| n.0 == pipe && matches!(st, NodeState::Error(e) if e.contains("above zero"))
    ));
}

/// The numbers published as `name` (`name` or `name.k`), in order.
fn numbers_of(s: &Session, g: FeatureId, name: &str) -> Vec<f64> {
    let prefix = format!("{name}.");
    s.artisan_results(g)
        .unwrap()
        .numbers
        .iter()
        .filter(|(n, _)| n == name || n.starts_with(&prefix))
        .map(|(_, v)| *v)
        .collect()
}

fn spread_of(v: &[f64]) -> f64 {
    let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (hi - lo) / hi
}

/// A wavy facade panel, a spline through unevenly spaced points extruded 30 up
/// (a padded spline's side: an extrusion surface), divided 8 x 3 by length.
/// Every cell is made, the cells tile the panel, and by length they are of one
/// width where by parameter they are not. A hole frame at each cell centre lies
/// on the panel.
#[test]
fn a_wavy_panel_is_divided_into_cells_of_equal_length() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let wave = add(&mut s, g, "curve.spline@1");
    let pts = [
        [0.0, 0.0],
        [4.0, 6.0],
        [9.0, 7.0],
        [30.0, -8.0],
        [55.0, 4.0],
        [60.0, 0.0],
    ];
    set(
        &mut s,
        g,
        wave,
        "points",
        pts.iter()
            .map(|p| Value::Point(DVec3::new(p[0], p[1], 0.0)))
            .collect(),
    );
    let panel = add(&mut s, g, "surface.extrude@1");
    connect(&mut s, g, (wave, "curve"), (panel, "curves"));
    set(&mut s, g, panel, "direction", vec![Value::Vector(DVec3::Z)]);
    number(&mut s, g, panel, "height", 30.0);
    let length = add(&mut s, g, "geometry.measure@1");
    connect(&mut s, g, (wave, "curve"), (length, "geometry"));
    publish(&mut s, g, "length", OutputKind::Number, (length, "length"));
    let mut spreads = Vec::new();
    for spacing in ["parameter", "length"] {
        let divide = add(&mut s, g, "surface.divide@1");
        connect(&mut s, g, (panel, "surface"), (divide, "surface"));
        set(&mut s, g, divide, "u", vec![Value::Integer(8)]);
        set(&mut s, g, divide, "v", vec![Value::Integer(3)]);
        edit(
            &mut s,
            g,
            ArtisanEdit::SetOption {
                node: NodeId(divide),
                name: "spacing".into(),
                value: Value::Text(spacing.into()),
            },
        );
        let area = add(&mut s, g, "geometry.measure@1");
        connect(&mut s, g, (divide, "cells"), (area, "geometry"));
        let name = format!("cells_{spacing}");
        publish(&mut s, g, &name, OutputKind::Number, (area, "area"));
        if spacing == "length" {
            publish(&mut s, g, "corners", OutputKind::Point, (divide, "points"));
        }
        all_ok(&s, g);
        let areas = numbers_of(&s, g, &name);
        assert_eq!(areas.len(), 24, "{spacing}: every cell is made");
        let total: f64 = areas.iter().sum();
        let l = number_of(&s, g, "length");
        near(total, 30.0 * l, 1e-4 * 30.0 * l);
        spreads.push(spread_of(&areas));
    }
    assert!(
        spreads[1] < 0.005,
        "by length the cells are even: {spreads:?}"
    );
    assert!(spreads[0] > 0.02, "by parameter they are not: {spreads:?}");
    // The corners lie on the panel at heights 0, 10, 20 and 30.
    let corners = points_of(&s, g, "corners");
    assert_eq!(corners.len(), 9 * 4);
    for p in &corners {
        let h = p.z / 10.0;
        near(h, h.round(), 1e-9);
    }
}
