// SPDX-License-Identifier: AGPL-3.0-or-later
//! Kept geometry (docs/design/kept-geometry.md) of parts whose shape comes
//! from a graph or is a texture: saved, they open without a feature run, and
//! what reads the expression of a texture still finds it.

use super::texture_features_tests::{filled_plate, hole_at, made, no_errors, plane_at};
use crate::artisan::{set_time_budget, ArtisanEdit, TEXTURE};
use crate::command::FieldValue;
use crate::common::plates::id_of;
use crate::doc::FeatureId;
use crate::kept_geometry::{of_another_program, KeptGeometry, MemoryStore};
use crate::params::{ParamKind, ParamRef};
use crate::session::Session;
use glam::DVec3;
use kangal_artisan::{NodeId, OutputKind, PortRef, Value};

/// `s` saved and closed, and opened by a program that starts.
fn reopened(mut s: Session) -> Session {
    let store = MemoryStore::default();
    s.set_kept_geometry(Some(KeptGeometry::of_everything(store.clone())));
    let text = s.document_text();
    s.saved("/work/part.kpart".into());
    s.set_kept_geometry(None);
    let mut s = Session::new();
    s.set_kept_geometry(Some(KeptGeometry::of_everything(store)));
    assert!(s.opened(&text, Some("/work/part.kpart".into())));
    no_errors(&s);
    s
}

fn edit(s: &mut Session, g: FeatureId, e: ArtisanEdit) -> Option<u32> {
    let done = s.artisan_edit(g, &e);
    done.unwrap_or_else(|err| panic!("{e:?}: {err}"))
}

fn add(s: &mut Session, g: FeatureId, ty: &str) -> NodeId {
    let ty = ty.into();
    NodeId(edit(s, g, ArtisanEdit::AddNode { ty, at: None }).expect("a node id"))
}

fn wire(s: &mut Session, g: FeatureId, from: (NodeId, &str), to: (NodeId, &str)) {
    let from = PortRef::new(from.0, from.1);
    let to = PortRef::new(to.0, to.1);
    edit(s, g, ArtisanEdit::Connect { from, to });
}

fn constant(s: &mut Session, g: FeatureId, node: NodeId, port: &str, v: f64) {
    let port = port.into();
    let values = vec![Value::Number(v)];
    edit(s, g, ArtisanEdit::SetConstant { node, port, values });
}

fn graph(s: &mut Session) -> FeatureId {
    assert!(s.run("artisan_create"));
    s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap()
}

/// A graph that gives a box `x` wide and publishes twice that width.
fn box_graph(s: &mut Session, x: f64) -> (FeatureId, NodeId, NodeId) {
    let g = graph(s);
    let width = add(s, g, "math.multiply@1");
    constant(s, g, width, "a", x);
    constant(s, g, width, "b", 2.0);
    let block = add(s, g, "solid.box@1");
    constant(s, g, block, "x", x);
    let out = add(s, g, "part.output@1");
    wire(s, g, (block, "body"), (out, "geometry"));
    let publish = ArtisanEdit::Publish {
        name: "twice".into(),
        kind: OutputKind::Number,
        from: PortRef::new(width, "result"),
    };
    edit(s, g, publish);
    (g, width, block)
}

fn box_width(s: &Session, g: FeatureId) -> f64 {
    let shape = s.cx.build.shape(g).expect("the box is there");
    let xs = shape.solid.vertices.iter().map(|v| v.x);
    let (lo, hi) = xs.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
    hi - lo
}

#[test]
fn a_body_of_a_graph_opens_without_a_run_and_formulas_read_its_numbers() {
    let mut s = Session::new();
    let (g, _, block) = box_graph(&mut s, 30.0);
    no_errors(&s);
    let k = s.add_parameter_value(ParamKind::Real, Some("k"), 0.0);
    let k = ParamRef::User(k.unwrap());
    s.set_formula(&k, "Artisan.1\\twice").unwrap();
    assert_eq!(s.cx.doc.param_value(&k).unwrap().0, 60.0);

    let mut s = reopened(s);
    assert_eq!(s.update_runs(), 0);
    let results = s.artisan_results(g).unwrap();
    assert!(results.from_file, "no block of it ran");
    assert_eq!(results.number("twice"), Some(60.0));
    assert_eq!(s.cx.doc.param_value(&k).unwrap().0, 60.0);
    assert!((box_width(&s, g) - 30.0).abs() < 1e-9);

    // An edit runs it.
    constant(&mut s, g, block, "x", 44.0);
    assert_eq!(s.update_runs(), 1);
    assert!(!s.artisan_results(g).unwrap().from_file);
    assert!((box_width(&s, g) - 44.0).abs() < 1e-9);
}

/// The program closed, and `text` opened by one that starts.
fn started_with(store: &MemoryStore, mut before: Session, text: &str) -> Session {
    before.set_kept_geometry(None);
    let mut s = Session::new();
    s.set_kept_geometry(Some(KeptGeometry::of_everything(store.clone())));
    assert!(s.opened(text, Some("/work/part.kpart".into())));
    no_errors(&s);
    s
}

/// What changes no shape throws none away: another colour, saved or changed
/// in the file by something else.
#[test]
fn a_graph_does_not_run_again_after_a_change_of_colour() {
    let store = MemoryStore::default();
    let mut s = Session::new();
    s.set_kept_geometry(Some(KeptGeometry::of_everything(store.clone())));
    let (g, _, _) = box_graph(&mut s, 30.0);
    let k = s.add_parameter_value(ParamKind::Real, Some("k"), 0.0);
    let k = ParamRef::User(k.unwrap());
    s.set_formula(&k, "Artisan.1\\twice").unwrap();
    let save = |s: &mut Session| {
        let text = s.document_text();
        s.saved("/work/part.kpart".into());
        text
    };
    let kept = |s: &Session| {
        assert_eq!(s.update_runs(), 0);
        let results = s.artisan_results(g).unwrap();
        assert!(results.from_file, "no block of it ran");
        assert_eq!(results.number("twice"), Some(60.0));
        assert_eq!(s.cx.doc.param_value(&k).unwrap().0, 60.0);
        assert!((box_width(s, g) - 30.0).abs() < 1e-9);
    };
    let paint = |s: &mut Session, blue: u8| {
        let colour = crate::graphics::Graphics {
            fill: Some([20, 120, blue]),
            ..Default::default()
        };
        s.cx.doc.state.graphics.set(g, colour);
    };
    let plain = save(&mut s);
    let mut s = started_with(&store, s, &plain);
    kept(&s);
    // Painted and saved here.
    paint(&mut s, 90);
    let painted = save(&mut s);
    let mut s = started_with(&store, s, &painted);
    kept(&s);
    // Painted, and never saved by this program: only the keys tell.
    paint(&mut s, 200);
    let elsewhere = s.document_text();
    let s = started_with(&store, s, &elsewhere);
    kept(&s);
    // A graph changed elsewhere does run.
    let wider = elsewhere.replace("30.0", "31.0");
    assert_ne!(wider, elsewhere);
    let s = started_with(&store, s, &wider);
    assert!(!s.artisan_results(g).unwrap().from_file);
    assert!((box_width(&s, g) - 31.0).abs() < 1e-9);
    assert_eq!(s.cx.doc.param_value(&k).unwrap().0, 62.0);
}

/// What a graph published by an earlier version of the program goes on
/// without its feature: it says itself whose it is, until the graph runs.
#[test]
fn the_numbers_of_a_graph_say_that_an_earlier_version_made_them() {
    let mut s = Session::new();
    let (g, _, block) = box_graph(&mut s, 30.0);
    let store = MemoryStore::default();
    s.set_kept_geometry(Some(KeptGeometry::of_everything(store.clone())));
    let text = s.document_text();
    s.saved("/work/part.kpart".into());
    s.set_kept_geometry(None);
    let foreign = |bytes: &mut Vec<u8>| *bytes = of_another_program(bytes).unwrap();
    store.held().values_mut().for_each(|v| foreign(&mut v.1));
    store.beside().values_mut().for_each(foreign);
    let mut s = Session::new();
    s.set_kept_geometry(Some(KeptGeometry::of_everything(store)));
    assert!(s.opened(&text, Some("/work/part.kpart".into())));
    assert_eq!((s.update_runs(), s.made_earlier()), (0, 1));
    let results = s.artisan_results(g).unwrap();
    assert!(results.earlier && results.number("twice") == Some(60.0));
    constant(&mut s, g, block, "x", 44.0);
    assert!(!s.artisan_results(g).unwrap().earlier);
    assert_eq!(s.made_earlier(), 0);
}

/// A graph stopped for the time it took leaves what it gave before, marked
/// and with the reason; Update runs it to its end.
#[test]
fn a_stopped_graph_keeps_its_last_body() {
    let mut s = Session::new();
    let (g, width, block) = box_graph(&mut s, 30.0);
    no_errors(&s);
    if crate::platform::now_ms().is_none() {
        return;
    }
    let before = set_time_budget(0.0);
    constant(&mut s, g, block, "x", 71.5);
    constant(&mut s, g, width, "a", 71.5);
    set_time_budget(before);
    assert!((box_width(&s, g) - 30.0).abs() < 1e-9, "the last good body");
    assert_eq!(s.artisan_results(g).unwrap().number("twice"), Some(60.0));
    let why = s.first_failure().expect("it says so");
    assert!(
        why.contains("Artisan.1") && why.contains("stopped"),
        "{why}"
    );
    assert!(s.run("update"));
    no_errors(&s);
    assert!((box_width(&s, g) - 71.5).abs() < 1e-9);
    assert_eq!(s.artisan_results(g).unwrap().number("twice"), Some(143.0));
}

#[test]
fn a_texture_and_what_acts_on_it_open_without_a_run() {
    let (mut s, fill) = filled_plate();
    let top = plane_at(&mut s, 10.0);
    let hole = hole_at(&mut s, top, DVec3::new(30.0, 15.0, 10.0));
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    s.click(hole, false);
    s.set_field("f_gt_tolerance", FieldValue::Length(0.4));
    s.ok();
    no_errors(&s);
    let mesh = id_of(&s, "Mesh Conversion.1");
    let before = [fill, hole, mesh].map(|id| made(&s, id));

    let mut s = reopened(s);
    assert_eq!(s.update_runs(), 0);
    for (id, was) in [fill, hole, mesh].into_iter().zip(&before) {
        let now = made(&s, id);
        assert!(now.unbound, "the file holds no expression");
        assert_eq!(now.mesh, was.mesh);
        assert_eq!(now.topology, was.topology);
        assert_eq!((now.cell, now.deviation), (was.cell, was.deviation));
        assert_eq!((now.chained, now.mesh_only), (was.chained, was.mesh_only));
    }

    // A second hole reads the field of the first: only it, and the
    // conversion if it now stands after it, is computed.
    let second = hole_at(&mut s, top, DVec3::new(10.0, 15.0, 10.0));
    let now = made(&s, second);
    assert!(!now.unbound && now.chained);
    assert!(now.volume() < before[1].volume());
    assert!(!made(&s, hole).unbound);
    assert_eq!(
        made(&s, hole).mesh,
        before[1].mesh,
        "it was not meshed again"
    );
}

/// The dialog of Convert to Mesh reads the field too.
#[test]
fn a_dialog_finds_the_expression_of_a_texture_from_a_file() {
    let (s, fill) = filled_plate();
    let mut s = reopened(s);
    assert!(made(&s, fill).unbound);
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    s.click(fill, false);
    s.set_field("f_gt_tolerance", FieldValue::Length(0.4));
    s.ok();
    no_errors(&s);
    let converted = made(&s, id_of(&s, "Mesh Conversion.1")).volume();
    let whole = made(&s, fill).volume();
    assert!(
        (converted - whole).abs() < 0.2 * whole,
        "{converted} {whole}"
    );
}

#[test]
fn a_texture_of_a_graph_and_the_solid_made_of_it_open_without_a_run() {
    let mut s = Session::new();
    let g = graph(&mut s);
    let block = add(&mut s, g, "solid.box@1");
    let shell = add(&mut s, g, "field.shell@1");
    let out = add(&mut s, g, TEXTURE);
    wire(&mut s, g, (block, "body"), (shell, "field"));
    wire(&mut s, g, (shell, "field"), (out, "texture"));
    let convert = |s: &mut Session, tolerance: f64| {
        s.click_empty();
        assert!(s.run("gt_convert_solid"));
        s.click(g, false);
        s.set_field(
            "f_gt_convert_solid_tolerance",
            FieldValue::Length(tolerance),
        );
        s.ok();
        no_errors(s);
    };
    convert(&mut s, 0.2);
    let mesh = made(&s, g).mesh.clone();
    let solids = s.cx.build.shapes.iter().map(|x| x.solid.faces.len());
    let faces: Vec<usize> = solids.collect();

    let mut s = reopened(s);
    assert_eq!(s.update_runs(), 0);
    assert_eq!(made(&s, g).mesh, mesh);
    let solids = s.cx.build.shapes.iter().map(|x| x.solid.faces.len());
    assert_eq!(solids.collect::<Vec<_>>(), faces);
    // Another conversion of it: the graph's field, not the box it stands in.
    convert(&mut s, 0.25);
    assert!(!made(&s, g).unbound);
}
