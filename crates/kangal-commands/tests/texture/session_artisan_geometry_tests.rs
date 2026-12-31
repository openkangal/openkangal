// SPDX-License-Identifier: AGPL-3.0-or-later
//! Artisan geometry in the part (docs/design/artisan-core.md §12): graphs
//! built through `artisan_edit` as the canvas and agents build them, that
//! make real parts.
//!
//! - A plate whose hole pattern comes from its outline offset inward
//!   and divided by distance; the holes are cut by extruded circles.
//! - A grid of circles whose radii grow with the distance from an
//!   attractor point, extruded into pins.
//! - A loft through circles on frames of a divided line, their radii
//!   from a graph mapper.
//! - A part geometry node that reads a Pad's face follows the Pad through
//!   an edit; its reference is remapped like any other; a divide past its
//!   limit is a node error.

use crate::artisan::{ArtisanEdit, OUTPUT, REFERENCE};
use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::naming::{Role, SubName};
use crate::params::ParamRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_artisan::{Domain, NodeId, NodeState, OutputKind, PortFlags, PortRef, Value};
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

thread_local! {
    /// The edits wait for `artisan_update`, as the canvas's do.
    static DEFER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn edit(s: &mut Session, graph: FeatureId, e: ArtisanEdit) -> Option<u32> {
    let out = if DEFER.with(std::cell::Cell::get) {
        s.artisan_edit_deferred(graph, &e)
    } else {
        s.artisan_edit(graph, &e)
    };
    out.unwrap_or_else(|err| panic!("{e:?}: {err}"))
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

fn number(s: &mut Session, graph: FeatureId, node: u32, input: &str, v: f64) {
    set(s, graph, node, input, Value::Number(v));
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

fn new_graph(s: &mut Session) -> FeatureId {
    assert!(s.run("artisan_create"));
    last(s)
}

/// The solid of the Artisan feature `g`, checked.
fn solid_of(s: &Session, g: FeatureId) -> kangal_kernel::brep::Solid {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let body = s.cx.build.body(g).expect("the graph made a body");
    assert_eq!(kangal_kernel::check_solid(&body.solid), Ok(()));
    body.solid.clone()
}

/// The volume of what the graph `g` published; 0 for nothing or an
/// empty result.
fn solid_volume(s: &Session, g: FeatureId) -> f64 {
    s.cx.build
        .body(g)
        .and_then(|b| crate::measure::solid_properties(&b.solid))
        .map_or(0.0, |p| p.volume)
}

fn volume_of(s: &Session, g: FeatureId) -> f64 {
    crate::measure::solid_properties(&solid_of(s, g))
        .unwrap()
        .volume
}

fn all_ok(s: &Session, g: FeatureId) {
    let r = s.artisan_results(g).unwrap();
    assert_eq!(r.error, None);
    for (node, state) in &r.states {
        assert_eq!(*state, NodeState::Ok, "node {}", node.0);
    }
}

/// A plate of `w` x `h` x 5 on the xy plane; its outline offset inward by 10
/// and divided every `spacing` mm gives the hole centres; circles of radius 3
/// there, extruded through the plate, are cut from it. Returns the graph, the
/// rectangle node and the divide node.
fn plate(s: &mut Session, w: f64, h: f64, spacing: f64) -> (FeatureId, u32, u32) {
    let g = new_graph(s);
    let outline = add(s, g, "curve.rectangle@1");
    number(s, g, outline, "width", w);
    number(s, g, outline, "height", h);
    let slab = add(s, g, "solid.extrude@1");
    connect(s, g, (outline, "curve"), (slab, "profile"));
    number(s, g, slab, "height", 5.0);
    let inner = add(s, g, "curve.offset@1");
    connect(s, g, (outline, "curve"), (inner, "curve"));
    number(s, g, inner, "distance", -10.0);
    let divide = add(s, g, "curve.divide@1");
    connect(s, g, (inner, "curve"), (divide, "curve"));
    option(s, g, divide, "mode", "distance");
    number(s, g, divide, "distance", spacing);
    let centre = add(s, g, "vector.plane@1");
    connect(s, g, (divide, "points"), (centre, "origin"));
    let hole = add(s, g, "curve.circle@1");
    connect(s, g, (centre, "plane"), (hole, "plane"));
    number(s, g, hole, "radius", 3.0);
    // All circles in one profile: one tool of many lumps, through the
    // plate on both sides.
    let tool = add(s, g, "solid.extrude@1");
    connect(s, g, (hole, "curve"), (tool, "profile"));
    number(s, g, tool, "height", 20.0);
    set(s, g, tool, "symmetric", Value::Bool(true));
    let cut = add(s, g, "solid.boolean@1");
    option(s, g, cut, "operation", "difference");
    connect(s, g, (slab, "body"), (cut, "body"));
    connect(s, g, (tool, "body"), (cut, "tools"));
    let out = add(s, g, OUTPUT);
    connect(s, g, (cut, "body"), (out, "geometry"));
    (g, outline, divide)
}

fn plate_volume(w: f64, h: f64, holes: f64) -> f64 {
    w * h * 5.0 - holes * PI * 9.0 * 5.0
}

#[test]
fn a_plate_hole_pattern_comes_from_its_offset_outline() {
    let mut s = Session::new();
    // Inner outline 80 x 40: 240 mm round, a hole every 20 mm: 12 holes,
    // one at each corner.
    let (g, _, divide) = plate(&mut s, 100.0, 60.0, 20.0);
    all_ok(&s, g);
    let v = volume_of(&s, g);
    near(v, plate_volume(100.0, 60.0, 12.0), 1e-6 * v);
    // The divide gives 12 points (the closed outline's end is its start).
    let r = s.artisan_results(g).unwrap();
    assert!(r
        .previews
        .iter()
        .any(|p| p.port == "body" && p.items == 1 && p.summaries[0].starts_with("body:")));
    // A wider spacing: 6 holes. The body follows the same edit.
    number(&mut s, g, divide, "distance", 40.0);
    all_ok(&s, g);
    near(
        volume_of(&s, g),
        plate_volume(100.0, 60.0, 6.0),
        1e-6 * plate_volume(100.0, 60.0, 6.0),
    );
    // Undo brings the 12 holes back.
    assert!(s.run("undo"));
    near(
        volume_of(&s, g),
        plate_volume(100.0, 60.0, 12.0),
        1e-6 * plate_volume(100.0, 60.0, 12.0),
    );
}

#[test]
fn a_larger_plate_keeps_its_hole_spacing() {
    let mut s = Session::new();
    let (g, outline, _) = plate(&mut s, 100.0, 60.0, 20.0);
    // 140 x 60: inner 120 x 40, 320 mm round: 16 holes 20 mm apart.
    number(&mut s, g, outline, "width", 140.0);
    all_ok(&s, g);
    near(
        volume_of(&s, g),
        plate_volume(140.0, 60.0, 16.0),
        1e-6 * plate_volume(140.0, 60.0, 16.0),
    );
}

#[test]
fn circle_radii_grow_with_the_distance_from_an_attractor() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let grid = add(&mut s, g, "vector.grid@1");
    let attractor = add(&mut s, g, "vector.point@1");
    number(&mut s, g, attractor, "x", -20.0);
    let distance = add(&mut s, g, "vector.distance@1");
    connect(&mut s, g, (grid, "points"), (distance, "a"));
    connect(&mut s, g, (attractor, "point"), (distance, "b"));
    let bounds = add(&mut s, g, "seq.bounds@1");
    connect(&mut s, g, (distance, "distance"), (bounds, "numbers"));
    edit(
        &mut s,
        g,
        ArtisanEdit::SetFlags {
            node: NodeId(bounds),
            port: "numbers".into(),
            flags: PortFlags {
                flatten: true,
                ..PortFlags::default()
            },
        },
    );
    let remap = add(&mut s, g, "seq.remap@1");
    connect(&mut s, g, (distance, "distance"), (remap, "value"));
    connect(&mut s, g, (bounds, "domain"), (remap, "source"));
    set(
        &mut s,
        g,
        remap,
        "target",
        Value::Domain(Domain {
            start: 1.0,
            end: 4.0,
        }),
    );
    let plane = add(&mut s, g, "vector.plane@1");
    connect(&mut s, g, (grid, "points"), (plane, "origin"));
    let circle = add(&mut s, g, "curve.circle@1");
    connect(&mut s, g, (plane, "plane"), (circle, "plane"));
    connect(&mut s, g, (remap, "result"), (circle, "radius"));
    let pins = add(&mut s, g, "solid.extrude@1");
    connect(&mut s, g, (circle, "curve"), (pins, "profile"));
    number(&mut s, g, pins, "height", 2.0);
    let out = add(&mut s, g, OUTPUT);
    connect(&mut s, g, (pins, "body"), (out, "geometry"));
    all_ok(&s, g);
    // 25 pins on a 10 mm grid from the origin; the attractor at (-20, 0).
    let a = DVec3::new(-20.0, 0.0, 0.0);
    let ds: Vec<f64> = (0..5)
        .flat_map(|i| (0..5).map(move |j| DVec3::new(10.0 * i as f64, 10.0 * j as f64, 0.0)))
        .map(|p| p.distance(a))
        .collect();
    let (lo, hi) = ds
        .iter()
        .fold((f64::MAX, f64::MIN), |(l, h), d| (l.min(*d), h.max(*d)));
    let expected: f64 = ds
        .iter()
        .map(|d| 1.0 + (d - lo) / (hi - lo) * 3.0)
        .map(|r| PI * r * r * 2.0)
        .sum();
    let solid = solid_of(&s, g);
    assert_eq!(solid.lumps.len(), 25);
    let v = volume_of(&s, g);
    near(v, expected, 1e-6 * expected);
}

#[test]
fn a_loft_through_circles_on_a_divided_line() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let path = add(&mut s, g, "curve.line@1");
    set(
        &mut s,
        g,
        path,
        "end",
        Value::Point(DVec3::new(0.0, 0.0, 50.0)),
    );
    let divide = add(&mut s, g, "curve.divide@1");
    connect(&mut s, g, (path, "curve"), (divide, "curve"));
    set(&mut s, g, divide, "count", Value::Integer(4));
    let shape = add(&mut s, g, "seq.graph_map@1");
    connect(&mut s, g, (divide, "t"), (shape, "value"));
    option(&mut s, g, shape, "curve", "sine");
    set(
        &mut s,
        g,
        shape,
        "target",
        Value::Domain(Domain {
            start: 4.0,
            end: 8.0,
        }),
    );
    let circle = add(&mut s, g, "curve.circle@1");
    connect(&mut s, g, (divide, "frames"), (circle, "plane"));
    connect(&mut s, g, (shape, "result"), (circle, "radius"));
    let loft = add(&mut s, g, "solid.loft@1");
    connect(&mut s, g, (circle, "curve"), (loft, "sections"));
    let out = add(&mut s, g, OUTPUT);
    connect(&mut s, g, (loft, "body"), (out, "geometry"));
    all_ok(&s, g);
    // Radius 4 at the ends, 8 in the middle: between the two cylinders.
    let v = volume_of(&s, g);
    assert!(v > PI * 16.0 * 50.0 && v < PI * 64.0 * 50.0, "{v}");
    // One section only: a warning, no crash, no body.
    set(&mut s, g, divide, "count", Value::Integer(0));
    let r = s.artisan_results(g).unwrap();
    assert!(r
        .states
        .iter()
        .any(|(_, st)| matches!(st, NodeState::Warning(_))));
}

/// A disc pad of radius 10 and length 10 on the xy plane.
fn disc(s: &mut Session) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    s.cx.doc.sketch_mut(id).unwrap().add(SketchEntity::Circle {
        center: DVec2::ZERO,
        radius: 10.0,
    });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// The graph that reads the face `face` and publishes the height of its
/// centroid as `z` and its area as `area`. Returns the graph and the
/// reference node.
fn face_reader(s: &mut Session, face: Reference) -> (FeatureId, u32) {
    let g = new_graph(s);
    let read = add(s, g, REFERENCE);
    edit(
        s,
        g,
        ArtisanEdit::SetReference {
            node: NodeId(read),
            reference: face,
        },
    );
    let m = add(s, g, "geometry.measure@1");
    connect(s, g, (read, "geometry"), (m, "geometry"));
    let xyz = add(s, g, "vector.deconstruct@1");
    connect(s, g, (m, "centroid"), (xyz, "point"));
    for (name, from) in [("z", port(xyz, "z")), ("area", port(m, "area"))] {
        edit(
            s,
            g,
            ArtisanEdit::Publish {
                name: name.into(),
                kind: OutputKind::Number,
                from,
            },
        );
    }
    (g, read)
}

/// The name of the pad's top face.
fn top_face(s: &Session, pad: FeatureId) -> Reference {
    let body = s.cx.doc.body_of(pad).unwrap();
    let b = s.cx.build.body(body).unwrap();
    let name = b
        .faces
        .iter()
        .find(|f| f.feature == pad && f.role == Role::EndCap)
        .expect("a top face")
        .clone();
    Reference::Sub(SubName::Face(name))
}

#[test]
fn a_reference_to_a_face_follows_the_pad_through_an_edit() {
    let mut s = Session::new();
    let pad = disc(&mut s);
    let top = top_face(&s, pad);
    let (g, _) = face_reader(&mut s, top);
    all_ok(&s, g);
    let r = s.artisan_results(g).unwrap();
    near(r.number("z").unwrap(), 10.0, 1e-9);
    near(r.number("area").unwrap(), PI * 100.0, 1e-6);
    // The pad grows: the same face, now at 25.
    s.set_parameter_value(&ParamRef::feature(pad, "FirstLimit\\Length"), 25.0)
        .unwrap();
    let r = s.artisan_results(g).unwrap();
    assert_eq!(r.error, None);
    near(r.number("z").unwrap(), 25.0, 1e-9);
    // The graph reads the pad: it is updated after it.
    let kind = &s.cx.doc.feature(g).unwrap().kind;
    assert!(kind.depends_on().contains(&pad));
}

#[test]
fn a_reference_by_feature_name_reads_the_whole_body() {
    let mut s = Session::new();
    disc(&mut s);
    let g = new_graph(&mut s);
    let read = add(&mut s, g, REFERENCE);
    option(&mut s, g, read, "reference", "Pad.1");
    let m = add(&mut s, g, "geometry.measure@1");
    connect(&mut s, g, (read, "geometry"), (m, "geometry"));
    edit(
        &mut s,
        g,
        ArtisanEdit::Publish {
            name: "volume".into(),
            kind: OutputKind::Number,
            from: port(m, "volume"),
        },
    );
    all_ok(&s, g);
    let v = s.artisan_results(g).unwrap().number("volume").unwrap();
    near(v, PI * 100.0 * 10.0, 1e-6 * v);
    // A feature after the graph cannot be read (a cycle), nor the graph.
    let me = g;
    assert!(s
        .artisan_edit(
            me,
            &ArtisanEdit::SetReference {
                node: NodeId(read),
                reference: Reference::Plane(me),
            }
        )
        .is_err());
}

#[test]
fn a_part_geometry_reference_is_remapped_on_paste() {
    let mut s = Session::new();
    let pad = disc(&mut s);
    let top = top_face(&s, pad);
    let (g, read) = face_reader(&mut s, top);
    let mut kind = s.cx.doc.feature(g).unwrap().kind.clone();
    let moved = FeatureId(pad.0 + 1000);
    kind.remap_ids(&mut |id| if id == pad { moved } else { id });
    assert!(kind.depends_on().contains(&moved));
    assert!(!kind.depends_on().contains(&pad));
    let FeatureKind::Artisan(a) = &kind else {
        panic!()
    };
    let node = a.graph.graph.node(NodeId(read)).unwrap();
    let Some(Reference::Sub(SubName::Face(f))) = crate::artisan_part::reference_of(node) else {
        panic!("a face reference")
    };
    assert_eq!(f.feature, moved);
}

#[test]
fn a_divide_past_its_limit_is_a_node_error_not_a_hang() {
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let line = add(&mut s, g, "curve.line@1");
    let divide = add(&mut s, g, "curve.divide@1");
    connect(&mut s, g, (line, "curve"), (divide, "curve"));
    set(&mut s, g, divide, "count", Value::Integer(5_000_000));
    let r = s.artisan_results(g).unwrap();
    let state = &r
        .states
        .iter()
        .find(|(n, _)| n.0 == divide)
        .expect("the divide ran")
        .1;
    let NodeState::Error(e) = state else {
        panic!("{state:?}")
    };
    assert!(e.contains("limit"), "{e}");
    // A distance that would give too many points is refused the same way.
    option(&mut s, g, divide, "mode", "distance");
    number(&mut s, g, divide, "distance", 1e-5);
    let r = s.artisan_results(g).unwrap();
    assert!(r
        .states
        .iter()
        .any(|(n, st)| n.0 == divide && matches!(st, NodeState::Error(e) if e.contains("limit"))));
}

#[test]
fn every_geometry_node_has_help_for_each_port() {
    let reg = crate::artisan::registry();
    for d in crate::artisan_nodes::geometry_nodes()
        .iter()
        .chain(&crate::artisan_part::part_geometry_nodes())
    {
        let def = reg.get(d.id).expect("registered");
        assert!(!def.summary.is_empty(), "{}", d.id);
        for p in def.inputs.iter().chain(&def.outputs) {
            assert!(!p.summary.is_empty(), "{} {}", d.id, p.name);
        }
    }
}

/// A graph's solid lives in a geometrical set: Copy of the Artisan feature
/// takes its solid, and Paste Special pastes it As Result into a body as a dead
/// solid. Pasting it As specified says only As Result fits.
#[test]
fn an_artisan_solid_is_copied_and_pasted_as_result_into_a_body() {
    use crate::command::SelItem;
    let mut s = Session::new();
    let g = new_graph(&mut s);
    let outline = add(&mut s, g, "curve.rectangle@1");
    number(&mut s, g, outline, "width", 40.0);
    number(&mut s, g, outline, "height", 20.0);
    let slab = add(&mut s, g, "solid.extrude@1");
    connect(&mut s, g, (outline, "curve"), (slab, "profile"));
    number(&mut s, g, slab, "height", 5.0);
    let out = add(&mut s, g, OUTPUT);
    connect(&mut s, g, (slab, "body"), (out, "geometry"));
    all_ok(&s, g);
    near(volume_of(&s, g), 4000.0, 1e-6);

    s.cx.selection = vec![SelItem::Feature(g)];
    assert!(s.enabled("copy"), "a graph's solid can be copied");
    assert!(s.run("copy"));
    assert_eq!(s.cx.clipboard.results.len(), 1);

    let body = id_of(&s, "PartBody");
    s.cx.selection = vec![SelItem::Feature(body)];
    assert!(s.enabled("paste_special"));
    // As specified has no features to paste: it says so.
    assert!(s.run("paste_special"));
    s.set_field(
        "f_ps_mode",
        FieldValue::Choice {
            options: &[],
            selected: 0,
        },
    );
    s.ok();
    assert_eq!(s.error, Some("err_paste_special_result_only"));
    s.cancel();
    // As Result (proposed for a solid alone) pastes the dead solid.
    s.cx.selection = vec![SelItem::Feature(body)];
    assert!(s.run("paste_special"));
    s.ok();
    assert_eq!(s.error, None);
    let pasted =
        s.cx.doc
            .members(body)
            .into_iter()
            .find(|&m| {
                matches!(
                    s.cx.doc.feature(m).map(|f| &f.kind),
                    Some(FeatureKind::DatumSolid(_))
                )
            })
            .expect("a pasted solid in PartBody");
    assert!(s.cx.doc.feature(pasted).is_some());
    let solid = s.cx.build.body(body).expect("PartBody has a solid");
    near(
        crate::measure::solid_properties(&solid.solid)
            .unwrap()
            .volume,
        4000.0,
        1e-6,
    );
}

/// Twelve rods round a circle (shrunk): a circle of radius 4 moved out by
/// `out`, extruded 10, turned round twelve times, to the part. Built with the
/// edits deferred, as the canvas makes them.
fn rods(s: &mut Session, out: f64) -> FeatureId {
    DEFER.with(|d| d.set(true));
    let g = new_graph(s);
    let circle = add(s, g, "curve.circle@1");
    number(s, g, circle, "radius", 4.0);
    let rod = add(s, g, "solid.extrude@1");
    number(s, g, rod, "height", 10.0);
    let shift = add(s, g, "transform.move@1");
    set(
        s,
        g,
        shift,
        "vector",
        Value::Vector(DVec3::new(out, 0.0, 0.0)),
    );
    let angles = add(s, g, "seq.series@1");
    number(s, g, angles, "start", 0.0);
    number(s, g, angles, "step", PI / 6.0);
    number(s, g, angles, "count", 12.0);
    let turn = add(s, g, "transform.rotate@1");
    let output = add(s, g, OUTPUT);
    for (a, b) in [
        ((circle, "curve"), (rod, "profile")),
        ((rod, "body"), (shift, "geometry")),
        ((shift, "geometry"), (turn, "geometry")),
        ((angles, "series"), (turn, "angle")),
        ((turn, "geometry"), (output, "geometry")),
    ] {
        connect(s, g, a, b);
    }
    DEFER.with(|d| d.set(false));
    g
}

/// The canvas's edits wait for one update, which runs on a worker (as the
/// window's long operations do), and the canvas's report reads what it ran:
/// every node comes from the shared cache.
#[test]
fn canvas_edits_update_once_on_a_worker_and_the_report_reuses_its_runs() {
    let mut s = Session::new();
    // A distance of its own: no other test has run these nodes.
    let g = rods(&mut s, 23.25);
    // The graph's body is still the empty graph's: the edits wait.
    assert!(
        solid_volume(&s, g) < 1.0,
        "deferred edits wait for the update"
    );
    assert!(s.cx.doc.can_undo());
    let s = std::thread::spawn(move || {
        let mut s = s;
        s.artisan_update();
        s
    })
    .join()
    .unwrap();
    assert_eq!(s.artisan_results(g).unwrap().error, None);
    let volume = crate::measure::solid_properties(&s.cx.build.body(g).expect("a body").solid)
        .unwrap()
        .volume;
    assert!((volume - 12.0 * PI * 16.0 * 10.0).abs() < 1.0, "{volume}");
    let report = s.artisan_report(g, false).unwrap();
    assert!(!report.nodes.is_empty());
    for n in &report.nodes {
        assert!(n.cached, "node {} ran again: {:?}", n.node.0, n.state);
    }
}

/// Cancel in the progress dialog while a graph runs stops it at its next
/// node (the graph runs to publish its numbers before the features walk):
/// it publishes nothing, the feature is not updated, and Update (the
/// command) finishes it.
#[test]
fn cancel_stops_a_graph_and_update_finishes_it() {
    use crate::progress::{install, Progress};
    use std::sync::Arc;
    let mut s = Session::new();
    let g = rods(&mut s, 27.75);
    // Cancel lands before the graph's first node that is not cached.
    let progress = Arc::new(Progress::new());
    progress.cancel();
    {
        let _installed = install(progress.clone());
        s.artisan_update();
    }
    assert!(progress.interrupted());
    assert!(s.update_interrupted());
    assert!(s.not_updated_features().contains(&g));
    assert!(solid_volume(&s, g) < 1.0);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.artisan_results(g).unwrap().error, None);
    assert!(s.run("update"));
    assert!(!s.update_interrupted());
    assert!(solid_volume(&s, g) > 1000.0);
}
