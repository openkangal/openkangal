// SPDX-License-Identifier: AGPL-3.0-or-later
//! Artisan in the part (docs/design/artisan-core.md §7): a flange whose bolt
//! circle comes from a node graph that reads the part parameters `pcd` and
//! `n`; the graph's numbers as parameters formulas read; graph edits as
//! undo steps and journal steps.

use crate::artisan::{ArtisanEdit, EXPRESSION, PARAMETER};
use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::journal::Journal;
use crate::params::{ParamError, ParamKind, ParamRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec2;
use kangal_artisan::{NodeId, NodeState, OutputKind, PortRef, Value};
use std::f64::consts::{PI, TAU};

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

/// A sketch on the xy plane holding `curves`.
fn sketch_xy(s: &mut Session, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

fn circle(x: f64, y: f64, radius: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: DVec2::new(x, y),
        radius,
    }
}

fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid).unwrap().volume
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

fn constant(s: &mut Session, graph: FeatureId, node: u32, input: &str, v: f64) {
    edit(
        s,
        graph,
        ArtisanEdit::SetConstant {
            node: NodeId(node),
            port: input.into(),
            values: vec![Value::Number(v)],
        },
    );
}

fn parameter_node(s: &mut Session, graph: FeatureId, name: &str) -> u32 {
    let n = add(s, graph, PARAMETER);
    edit(
        s,
        graph,
        ArtisanEdit::SetOption {
            node: NodeId(n),
            name: "parameter".into(),
            value: Value::Text(name.into()),
        },
    );
    n
}

/// The graph of the bolt circle: `n` points on a circle of diameter `pcd`
/// about the origin, the first on +x. Publishes the points as `holes` and
/// the angle between them as `pitch`.
fn bolt_circle(s: &mut Session) -> FeatureId {
    assert!(s.run("artisan_create"));
    let g = last(s);
    assert_eq!(s.cx.doc.feature(g).unwrap().name, "Artisan.1");
    let n = parameter_node(s, g, "n");
    let pcd = parameter_node(s, g, "pcd");
    let radius = add(s, g, "math.divide@1");
    connect(s, g, (pcd, "value"), (radius, "a"));
    constant(s, g, radius, "b", 2.0);
    let pitch = add(s, g, "math.divide@1");
    constant(s, g, pitch, "a", TAU);
    connect(s, g, (n, "value"), (pitch, "b"));
    let series = add(s, g, "seq.series@1");
    constant(s, g, series, "start", 0.0);
    connect(s, g, (pitch, "result"), (series, "step"));
    connect(s, g, (n, "value"), (series, "count"));
    let cos = add(s, g, "math.cos@1");
    let sin = add(s, g, "math.sin@1");
    connect(s, g, (series, "series"), (cos, "angle"));
    connect(s, g, (series, "series"), (sin, "angle"));
    let x = add(s, g, "math.multiply@1");
    let y = add(s, g, "math.multiply@1");
    connect(s, g, (cos, "result"), (x, "a"));
    connect(s, g, (radius, "result"), (x, "b"));
    connect(s, g, (sin, "result"), (y, "a"));
    connect(s, g, (radius, "result"), (y, "b"));
    let point = add(s, g, "vector.point@1");
    connect(s, g, (x, "result"), (point, "x"));
    connect(s, g, (y, "result"), (point, "y"));
    edit(
        s,
        g,
        ArtisanEdit::Publish {
            name: "holes".into(),
            kind: OutputKind::Point,
            from: port(point, "point"),
        },
    );
    edit(
        s,
        g,
        ArtisanEdit::Publish {
            name: "pitch".into(),
            kind: OutputKind::Number,
            from: port(pitch, "result"),
        },
    );
    let results = s.artisan_results(g).unwrap();
    assert_eq!(results.error, None);
    for (node, state) in &results.states {
        assert_eq!(*state, NodeState::Ok, "node {}", node.0);
    }
    g
}

/// A disc of radius 60 and thickness 10 on the xy plane, the user
/// parameters `pcd` = 80 and `n` = 6, one bolt hole of radius 4 at
/// (40, 0) pocketed through it, and the graph of the bolt circle.
fn flange() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    sketch_xy(&mut s, &[circle(0.0, 0.0, 60.0)]);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    s.add_parameter_value(ParamKind::Length, Some("pcd"), 80.0)
        .unwrap();
    s.add_parameter_value(ParamKind::Integer, Some("n"), 6.0)
        .unwrap();
    sketch_xy(&mut s, &[circle(40.0, 0.0, 4.0)]);
    // The sketch is on the disc's bottom face: the pocket goes up into it.
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let hole = last(&s);
    near(volume(&s), holes_volume(1.0), 1e-3 * holes_volume(1.0));
    let graph = bolt_circle(&mut s);
    (s, hole, graph)
}

fn holes_volume(n: f64) -> f64 {
    PI * 60.0 * 60.0 * 10.0 - n * PI * 4.0 * 4.0 * 10.0
}

#[test]
fn a_flange_bolt_circle_follows_the_hole_count() {
    let (mut s, hole, graph) = flange();
    let points = crate::artisan::points_of(&s.cx.doc, None, graph)
        .expect("an Artisan feature")
        .unwrap();
    assert_eq!(points.len(), 6);
    near(points[1].x, 40.0 * (TAU / 6.0).cos(), 1e-9);
    near(points[1].y, 40.0 * (TAU / 6.0).sin(), 1e-9);
    // The points are a point body of the part.
    let shape = s.cx.build.shape(graph).expect("a point body");
    assert_eq!(shape.solid.vertices.len(), 6);

    // A user pattern of the hole on the graph's points: the first point
    // is where the hole is, so five copies.
    s.click_empty();
    s.click(hole, false);
    s.click(graph, true);
    assert!(s.run("user_pattern"));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    // Numbers 2 to 7 by point; number 2 (the original's point) is unused,
    // so six instances, the original included.
    assert_eq!(s.cx.doc.user_pattern_count(pattern), Some(7));
    assert_eq!(
        crate::pattern::user_instance_count(&s.cx.doc, &s.cx.build, pattern),
        Some(6)
    );
    near(volume(&s), holes_volume(6.0), 1e-3 * holes_volume(6.0));

    // n from 6 to 8: the graph, then the pattern, follow.
    let n = s.cx.doc.resolve_param("n").unwrap();
    s.set_parameter_value(&n, 8.0).unwrap();
    assert_eq!(
        crate::artisan::points_of(&s.cx.doc, None, graph)
            .unwrap()
            .unwrap()
            .len(),
        8
    );
    near(volume(&s), holes_volume(8.0), 1e-3 * holes_volume(8.0));

    // One undo brings the six holes back; the file keeps the graph.
    assert!(s.run("undo"));
    near(volume(&s), holes_volume(6.0), 1e-3 * holes_volume(6.0));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    near(volume(&t), holes_volume(6.0), 1e-3 * holes_volume(6.0));
    assert_eq!(
        t.artisan(id_of(&t, "Artisan.1")).unwrap().graph,
        s.artisan(graph).unwrap().graph
    );
}

#[test]
fn published_numbers_are_parameters_formulas_read() {
    let (mut s, _, graph) = flange();
    let pitch = ParamRef::feature(graph, "pitch");
    assert_eq!(s.cx.doc.param_value(&pitch).map(|p| p.0), Some(TAU / 6.0));
    let k = s
        .add_parameter_value(ParamKind::Real, Some("k"), 0.0)
        .unwrap();
    s.set_formula(&ParamRef::User(k), "Artisan.1\\pitch * 2")
        .unwrap();
    near(
        s.cx.doc.param_value(&ParamRef::User(k)).unwrap().0,
        TAU / 3.0,
        1e-12,
    );
    let n = s.cx.doc.resolve_param("n").unwrap();
    s.set_parameter_value(&n, 8.0).unwrap();
    near(
        s.cx.doc.param_value(&ParamRef::User(k)).unwrap().0,
        TAU / 4.0,
        1e-12,
    );
    // What the graph gives takes no value and no formula.
    assert!(matches!(
        s.set_parameter_value(&pitch, 1.0),
        Err(ParamError::ReadOnly(_))
    ));
    assert!(matches!(
        s.set_formula(&pitch, "k"),
        Err(ParamError::ReadOnly(_))
    ));
    // An expression node reads the graph's inputs in the formula language.
    let e = add(&mut s, graph, EXPRESSION);
    edit(
        &mut s,
        graph,
        ArtisanEdit::SetOption {
            node: NodeId(e),
            name: "expression".into(),
            value: Value::Text("sqrt(a^2 + b^2)".into()),
        },
    );
    constant(&mut s, graph, e, "a", 3.0);
    constant(&mut s, graph, e, "b", 4.0);
    edit(
        &mut s,
        graph,
        ArtisanEdit::Publish {
            name: "hyp".into(),
            kind: OutputKind::Number,
            from: port(e, "result"),
        },
    );
    let hyp = ParamRef::feature(graph, "hyp");
    near(s.cx.doc.param_value(&hyp).unwrap().0, 5.0, 1e-12);
}

#[test]
fn graph_edits_undo_and_replay_from_the_journal() {
    let mut s = Session::new();
    s.add_parameter_value(ParamKind::Length, Some("pcd"), 50.0)
        .unwrap();
    s.add_parameter_value(ParamKind::Integer, Some("n"), 3.0)
        .unwrap();
    let graph = bolt_circle(&mut s);
    let before = s.artisan(graph).unwrap().graph.clone();
    let nodes = before.graph.nodes.len();
    // Each edit is one undo step.
    let extra = add(&mut s, graph, "math.add@1");
    assert_eq!(s.artisan(graph).unwrap().graph.graph.nodes.len(), nodes + 1);
    assert!(s.run("undo"));
    assert_eq!(s.artisan(graph).unwrap().graph, before);
    assert!(s.run("redo"));
    assert!(s
        .artisan(graph)
        .unwrap()
        .graph
        .graph
        .node(NodeId(extra))
        .is_some());
    // A refused edit changes nothing and is no step.
    let steps = s.journal().steps.len();
    assert!(s
        .artisan_edit(
            graph,
            &ArtisanEdit::Connect {
                from: port(extra, "result"),
                to: port(extra, "a"),
            },
        )
        .is_err());
    assert_eq!(s.journal().steps.len(), steps);
    // The same edits, replayed from the journal's text, make the same graph.
    let journal = Journal::parse(&s.journal().text()).expect("the journal reads back");
    let mut t = Session::new();
    let result = t.replay(&journal);
    assert_eq!(result.failure, None);
    assert_eq!(
        t.artisan(id_of(&t, "Artisan.1")).unwrap().graph,
        s.artisan(graph).unwrap().graph
    );
    // A pad made later in the body still updates before a geometrical
    // set's graph that reads it (a set's members follow what they read).
    sketch_xy(&mut s, &[circle(0.0, 0.0, 10.0)]);
    assert!(s.run("pad"));
    s.ok();
    let pad = last(&s);
    let reader = add(&mut s, graph, PARAMETER);
    let read = |s: &mut Session, name: String| {
        s.artisan_edit(
            graph,
            &ArtisanEdit::SetOption {
                node: NodeId(reader),
                name: "parameter".into(),
                value: Value::Text(name),
            },
        )
    };
    let pad_name = s.cx.doc.feature(pad).unwrap().name.clone();
    read(&mut s, format!("{pad_name}\\FirstLimit\\Length")).unwrap();
    assert!(s.cx.doc.precedes(pad, graph));
    // Its own outputs, and those of a graph that reads it, make a cycle.
    assert!(read(&mut s, "Artisan.1\\pitch".into())
        .unwrap_err()
        .contains("own"));
    assert!(s.run("artisan_create"));
    let second = last(&s);
    let n2 = add(&mut s, second, PARAMETER);
    edit(
        &mut s,
        second,
        ArtisanEdit::SetOption {
            node: NodeId(n2),
            name: "parameter".into(),
            value: Value::Text("Artisan.1\\pitch".into()),
        },
    );
    edit(
        &mut s,
        second,
        ArtisanEdit::Publish {
            name: "v".into(),
            kind: OutputKind::Number,
            from: port(n2, "value"),
        },
    );
    assert!(read(&mut s, "Artisan.2\\v".into())
        .unwrap_err()
        .contains("cycle"));
}

/// A graph `Artisan.N` that publishes the constant `v` as the number `v`,
/// through an expression node.
fn number_graph(s: &mut Session, v: f64) -> (FeatureId, u32) {
    assert!(s.run("artisan_create"));
    let g = last(s);
    let e = add(s, g, EXPRESSION);
    constant(s, g, e, "a", v);
    edit(
        s,
        g,
        ArtisanEdit::Publish {
            name: "v".into(),
            kind: OutputKind::Number,
            from: port(e, "result"),
        },
    );
    (g, e)
}

/// A graph that reads another's number follows it in the same update wherever
/// the two are in the tree, with no formula in the part (the rounds stopped
/// when there was none, and ran in tree order).
#[test]
fn a_graph_that_reads_another_follows_it_in_one_update() {
    let mut s = Session::new();
    let (a, a_node) = number_graph(&mut s, 3.0);
    assert!(s.run("artisan_create"));
    let b = last(&s);
    let reader = parameter_node(&mut s, b, "Artisan.1\\v");
    let twice = add(&mut s, b, EXPRESSION);
    edit(
        &mut s,
        b,
        ArtisanEdit::SetOption {
            node: NodeId(twice),
            name: "expression".into(),
            value: Value::Text("a * 2".into()),
        },
    );
    connect(&mut s, b, (reader, "value"), (twice, "a"));
    edit(
        &mut s,
        b,
        ArtisanEdit::Publish {
            name: "w".into(),
            kind: OutputKind::Number,
            from: port(twice, "result"),
        },
    );
    let w = ParamRef::feature(b, "w");
    assert_eq!(s.cx.doc.param_value(&w).map(|p| p.0), Some(6.0));
    // The reader before the graph it reads in the list of features.
    let features = &mut s.cx.doc.state.features;
    let ia = features.iter().position(|f| f.id == a).unwrap();
    let ib = features.iter().position(|f| f.id == b).unwrap();
    features.swap(ia, ib);
    constant(&mut s, a, a_node, "a", 5.0);
    assert_eq!(s.cx.doc.param_value(&w).map(|p| p.0), Some(10.0));
}

/// A paste maps the features a part parameter node reads.
#[test]
fn a_graph_reading_a_feature_is_remapped_like_any_reference() {
    let (s, hole, graph) = flange();
    let mut kind = s.cx.doc.feature(graph).unwrap().kind.clone();
    let crate::doc::FeatureKind::Artisan(a) = &mut kind else {
        panic!()
    };
    let reader = a
        .graph
        .graph
        .add_node(crate::artisan::registry(), PARAMETER)
        .unwrap();
    let stored = crate::params::expr::stored_ref(&ParamRef::feature(hole, "FirstLimit\\Length"));
    a.graph
        .graph
        .nodes
        .iter_mut()
        .find(|n| n.id == reader)
        .unwrap()
        .options
        .insert("parameter".into(), Value::Text(stored));
    assert!(kind.depends_on().contains(&hole));
    let moved = FeatureId(hole.0 + 1000);
    kind.remap_ids(&mut |id| if id == hole { moved } else { id });
    assert!(kind.depends_on().contains(&moved));
    assert!(!kind.depends_on().contains(&hole));
}

/// A number that is not finite never reaches the part: the feature fails and
/// publishes no parameter.
#[test]
fn a_number_that_is_not_finite_fails_the_graph() {
    let mut s = Session::new();
    let (g, e) = number_graph(&mut s, 1e300);
    edit(
        &mut s,
        g,
        ArtisanEdit::SetOption {
            node: NodeId(e),
            name: "expression".into(),
            value: Value::Text("a * a".into()),
        },
    );
    let r = s.artisan_results(g).unwrap();
    assert!(r.error.is_some());
    assert!(r.numbers.is_empty());
    assert_eq!(s.cx.doc.param_value(&ParamRef::feature(g, "v")), None);
    assert_eq!(s.cx.build.error(g), Some("err_artisan"));
}

/// A graph is a feature of the part: not made while a sketch is edited.
#[test]
fn artisan_create_waits_for_the_sketch_to_be_left() {
    let mut s = Session::new();
    assert!(s.enabled("artisan_create"));
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    assert!(!s.enabled("artisan_create"));
    let count = s.cx.doc.state.features.len();
    assert!(!s.run("artisan_create"));
    assert_eq!(s.cx.doc.state.features.len(), count);
}

/// Cancellation (artisan-core.md §10): a graph that runs past the time
/// budget stops; its feature fails and publishes nothing.
#[test]
fn a_graph_past_its_time_budget_stops_and_fails() {
    let mut s = Session::new();
    let old = crate::artisan::set_time_budget(0.0);
    let (g, e) = number_graph(&mut s, 7.0);
    let r = s.artisan_results(g).unwrap().clone();
    crate::artisan::set_time_budget(old);
    if crate::platform::now_ms().is_some() {
        assert!(
            r.error.as_deref().is_some_and(|e| e.contains("stopped")),
            "{r:?}"
        );
        assert!(r.numbers.is_empty());
    }
    // With the budget back, the next update publishes.
    constant(&mut s, g, e, "a", 8.0);
    let r = s.artisan_results(g).unwrap();
    assert_eq!(r.error, None);
    assert_eq!(r.number("v"), Some(8.0));
}

/// Opening a graph says what it holds; an empty graph is no solid.
#[test]
fn opening_a_graph_says_what_it_holds() {
    let mut s = Session::new();
    assert!(s.run("artisan_create"));
    let g = last(&s);
    assert!(
        s.cx.build.shape(g).is_none(),
        "an empty graph shows nothing"
    );
    s.click_empty();
    s.activate(g);
    assert_eq!(s.cx.selected_features().collect::<Vec<_>>(), vec![g]);
    let text = s.status_text.clone().expect("a status");
    assert!(
        text.contains("Artisan.1") && text.contains("empty"),
        "{text}"
    );
    let e = add(&mut s, g, EXPRESSION);
    edit(
        &mut s,
        g,
        ArtisanEdit::Publish {
            name: "v".into(),
            kind: OutputKind::Number,
            from: port(e, "result"),
        },
    );
    s.activate(g);
    let text = s.status_text.clone().expect("a status");
    assert!(
        text.contains("1 node(s)") && text.contains("1 number(s)"),
        "{text}"
    );
}

/// The edits of one opening of the canvas are one undo step; after it closes,
/// each edit is its own again. The journal keeps every edit.
#[test]
fn the_edits_of_one_canvas_session_are_one_undo_step() {
    let mut s = Session::new();
    assert!(s.run("artisan_create"));
    let g = last(&s);
    let empty = s.artisan(g).unwrap().graph.clone();
    let steps = s.journal().steps.len();
    s.begin_artisan_edits(g);
    let a = add(&mut s, g, "math.add@1");
    constant(&mut s, g, a, "a", 1.0);
    constant(&mut s, g, a, "b", 2.0);
    s.end_artisan_edits();
    assert_eq!(s.journal().steps.len(), steps + 3);
    let three = s.artisan(g).unwrap().graph.clone();
    let b = add(&mut s, g, "math.add@1");
    assert!(s.artisan(g).unwrap().graph.graph.node(NodeId(b)).is_some());
    assert!(s.run("undo"));
    assert_eq!(
        s.artisan(g).unwrap().graph,
        three,
        "the edit after it alone"
    );
    assert!(s.run("undo"));
    assert_eq!(
        s.artisan(g).unwrap().graph,
        empty,
        "the canvas session at once"
    );
    assert!(s.run("redo"));
    assert_eq!(s.artisan(g).unwrap().graph, three);
}
