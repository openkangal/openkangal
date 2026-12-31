// SPDX-License-Identifier: AGPL-3.0-or-later
//! Picks on faces that only a number tells apart, when the part gets other
//! faces (docs/design/naming.md, "Picks that rest on a number"): on a bar
//! made by a graph, 80 by 20 by 20 about the origin, with a hole through its
//! middle or a hollow in it.

use super::bars::analyse;
use super::bolted_joint::{click_at, steel};
use super::static_case_tests::accepted;
use crate::analysis::Analysis;
use crate::analysis_state::{structure_warnings, Status, Warning};
use crate::artisan::ArtisanEdit;
use crate::command::FieldValue;
use crate::common::products::{id_of, pad, rectangle};
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};
use kangal_artisan::{NodeId, PortRef, Value};

pub(super) struct Bar {
    pub(super) graph: FeatureId,
    /// The box it is cut from.
    pub(super) body: NodeId,
    /// The box that is cut out of it.
    pub(super) tool: NodeId,
}

pub(super) fn edit(s: &mut Session, g: FeatureId, e: ArtisanEdit) -> Option<u32> {
    let done = s.artisan_edit(g, &e);
    done.unwrap_or_else(|err| panic!("{e:?}: {err}"))
}

pub(super) fn size(s: &mut Session, g: FeatureId, node: NodeId, port: &str, mm: f64) {
    let (port, values) = (port.into(), vec![Value::Number(mm)]);
    edit(s, g, ArtisanEdit::SetConstant { node, port, values });
}

pub(super) fn bar(s: &mut Session) -> Bar {
    assert!(s.run("artisan_create"));
    let graph = s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap();
    let types = [
        "solid.box@1",
        "solid.box@1",
        "solid.boolean@1",
        "part.output@1",
    ];
    let [body, tool, cut, out] = types.map(|ty| {
        let ty = ty.into();
        NodeId(edit(s, graph, ArtisanEdit::AddNode { ty, at: None }).unwrap())
    });
    for (port, mm) in [("x", 80.0), ("y", 20.0), ("z", 20.0)] {
        size(s, graph, body, port, mm);
    }
    let bar = Bar { graph, body, tool };
    through(s, &bar);
    let mut wire = |from: NodeId, port: &str, to: NodeId, input: &str| {
        let (from, to) = (PortRef::new(from, port), PortRef::new(to, input));
        edit(s, graph, ArtisanEdit::Connect { from, to });
    };
    wire(body, "body", cut, "body");
    wire(tool, "body", cut, "tools");
    wire(cut, "body", out, "geometry");
    bar
}

fn tool(s: &mut Session, bar: &Bar, sizes: [f64; 3]) {
    for (port, mm) in ["x", "y", "z"].into_iter().zip(sizes) {
        size(s, bar.graph, bar.tool, port, mm);
    }
}

/// A hole through it: ten faces.
fn through(s: &mut Session, bar: &Bar) {
    tool(s, bar, [10.0, 4.0, 30.0]);
}

/// A hollow in it: twelve.
fn hollow(s: &mut Session, bar: &Bar) {
    tool(s, bar, [10.0, 4.0, 10.0]);
}

fn end(x: f64) -> (DVec3, DVec3) {
    (DVec3::X * x, DVec3::X * x.signum())
}

fn load(ws: &mut Workspace, at: (DVec3, DVec3)) {
    assert!(ws.run("ana_force"));
    click_at(ws, at.0, at.1);
    ws.set_field("f_ana_force_x", FieldValue::Number(100.0));
    ws.ok();
    accepted(ws);
}

/// The bar, held at its left end and pulled at `at`; the part and the
/// analysis, which is active.
fn pulled(at: (DVec3, DVec3), shape: fn(&mut Session, &Bar)) -> (Workspace, Bar, [DocumentId; 2]) {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let bar = bar(&mut ws);
    shape(&mut ws, &bar);
    accepted(&ws);
    steel(&mut ws);
    let part = ws.active_document().unwrap();
    analyse(&mut ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::X * -40.0, DVec3::NEG_X);
    ws.ok();
    accepted(&ws);
    load(&mut ws, at);
    let analysis = ws.active_document().unwrap();
    (ws, bar, [part, analysis])
}

pub(super) fn change(ws: &mut Workspace, docs: [DocumentId; 2], change: impl FnOnce(&mut Session)) {
    ws.activate_document(docs[0]);
    change(ws);
    assert!(ws.cx.build.errors.is_empty(), "{:?}", ws.cx.build.errors);
    ws.activate_document(docs[1]);
    // As the window does after every event: the analysis gets the part anew.
    ws.sync_products();
}

/// Where the loads and the clamp stand now: the x of each face.
fn stands_at(ws: &Workspace) -> Vec<f64> {
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let study = &ws.cx.doc.analysis().unwrap().studies[0];
    let on = study.supported().flat_map(|i| i.supports.to_vec());
    let x = |s: crate::analysis::Support| {
        let solid = source.solid(Some(s.shown())).unwrap();
        let face = crate::analysis_state::face_of(solid, &s).expect("still there");
        solid.solid.faces[face].plane().unwrap().origin.x
    };
    on.map(x).collect()
}

pub(super) fn lacks(ws: &Workspace) -> String {
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        return String::new();
    };
    let told: Vec<String> = missing.iter().map(|m| m.text(ws.lang)).collect();
    told.join("; ")
}

pub(super) fn followed(ws: &Workspace) -> Vec<String> {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let told = structure_warnings(a, &a.studies[0], source);
    let item = |w: Warning| match w {
        Warning::Followed { item, .. } => Some(item),
        _ => None,
    };
    told.into_iter().filter_map(item).collect()
}

/// The right wall of the hole is face 7, and 9 of the hollow, where 7 is its
/// ceiling: by the number alone the force stood on that without a word.
#[test]
fn a_support_follows_its_face_through_other_numbers() {
    let (mut ws, bar, docs) = pulled((DVec3::X * 5.0, DVec3::NEG_X), through);
    assert_eq!(stands_at(&ws), [-40.0, 5.0]);
    assert!(followed(&ws).is_empty());
    change(&mut ws, docs, |s| hollow(s, &bar));
    assert_eq!(stands_at(&ws), [-40.0, 5.0]);
    assert_eq!(lacks(&ws), "");
    assert_eq!(followed(&ws), ["Distributed Force.1"]);
    change(&mut ws, docs, |s| through(s, &bar));
    assert_eq!(stands_at(&ws), [-40.0, 5.0]);
    assert!(followed(&ws).is_empty());
}

/// The wall of the hole is gone; one of a tiny hollow near its place is
/// another face.
#[test]
fn a_support_whose_face_is_gone_says_so_and_where_it_lay() {
    let (mut ws, bar, docs) = pulled((DVec3::X * -5.0, DVec3::X), through);
    change(&mut ws, docs, |s| tool(s, &bar, [1.0, 1.0, 1.0]));
    let told = lacks(&ws);
    assert!(
        told.contains("Force.1") && told.contains("(-5, 0, 0 mm)"),
        "{told}"
    );
}

fn forget(a: &mut Analysis) {
    a.each_support(&mut |s| s.face.seen = None);
}

/// Picks that do not say what they were: nothing says that the numbers still mean
/// the same.
#[test]
fn a_support_that_is_only_a_number_is_to_be_checked() {
    let (mut ws, _, _) = pulled(end(40.0), through);
    forget(ws.cx.doc.analysis_mut().unwrap());
    let told = lacks(&ws);
    assert!(
        told.contains("Force.1") && told.contains("Clamp.1"),
        "{told}"
    );
    // OK in its dialog says that they do, and that is a change like any other:
    // the number and the face stay the same.
    ws.cx.doc.mark_saved();
    let force = ws.cx.doc.analysis().unwrap().studies[0].loads[0].id;
    ws.cx.analysis.edit = Some(force);
    assert!(ws.run("ana_force"));
    ws.ok();
    accepted(&ws);
    let told = lacks(&ws);
    assert!(
        !told.contains("Force.1") && told.contains("Clamp.1"),
        "{told}"
    );
    assert!(ws.cx.doc.is_modified());
    assert!(ws.run("undo"));
    assert!(lacks(&ws).contains("Force.1"));
}

/// Ordinary names hold by themselves: the side of a pad is that of its line,
/// whatever lines the sketch gets.
#[test]
fn the_side_of_a_pad_is_that_of_its_line() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let corner = DVec2::new(60.0, 40.0);
    pad(&mut ws, false, rectangle(DVec2::ZERO, corner), 8.0);
    let sketch = id_of(&ws, "Sketch.1");
    let part = ws.active_document().unwrap();
    analyse(&mut ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(60.0, 10.0, 4.0), DVec3::X);
    ws.ok();
    accepted(&ws);
    let docs = [part, ws.active_document().unwrap()];
    change(&mut ws, docs, |s| {
        // The corner at (60, 40) is cut off.
        let k = s.cx.doc.sketch_mut(sketch).unwrap();
        k.constraints.clear();
        let [on_top, on_side] = [DVec2::new(40.0, 40.0), DVec2::new(60.0, 20.0)];
        for e in &mut k.elements {
            let SketchEntity::Line { a, b } = &mut e.curve else {
                continue;
            };
            let new = if a.y == b.y { on_top } else { on_side };
            for end in [a, b] {
                if *end == corner {
                    *end = new;
                }
            }
        }
        k.add(SketchEntity::Line {
            a: on_top,
            b: on_side,
        });
        s.refresh();
    });
    assert_eq!(stands_at(&ws), [60.0]);
    assert!(followed(&ws).is_empty());
}
