// SPDX-License-Identifier: AGPL-3.0-or-later
//! Design graphs (docs/design/design-loop.md) on a real part with a real
//! study: a steel bar held at one end and pushed down at the other, whose
//! height a graph changes until stress and mass keep their limits.

use super::bars::{analysis_of, clamp, push_down, Made, LENGTH};
use crate::artisan::ArtisanEdit;
use crate::design_loop::{engine, LoopEdit, NUMBER, RESULT, STUDY};
use crate::workspace::Workspace;
use engine::{End, REPEAT, REQUIREMENT, SEARCH, VARIABLE};
use kangal_artisan::{NodeId, PortRef, Value};

pub(super) const FORCE: f64 = 100.0;

/// The dimension of the bar that is 10 mm: the height of its pad.
pub(super) fn height(ws: &Workspace) -> String {
    let all = ws.cx.graph.dimensions();
    let is_height =
        |d: &&crate::graph_source::Dimension| d.row.name.contains("Pad") && d.row.value == 10.0;
    all.iter().find(is_height).expect("the pad's height").name()
}

pub(super) fn edit(ws: &mut Workspace, change: ArtisanEdit) -> Option<u32> {
    let done = ws.graph_edit(&LoopEdit::Blocks { change });
    done.unwrap_or_else(|why| panic!("{why}"))
}

pub(super) fn add(ws: &mut Workspace, ty: &str) -> NodeId {
    let change = ArtisanEdit::AddNode {
        ty: ty.into(),
        at: None,
    };
    NodeId(edit(ws, change).expect("a block"))
}

pub(super) fn set(ws: &mut Workspace, node: NodeId, name: &str, value: Value) {
    let name = name.to_owned();
    edit(ws, ArtisanEdit::SetOption { node, name, value });
}

pub(super) fn text(t: &str) -> Value {
    Value::Text(t.into())
}

pub(super) fn give(ws: &mut Workspace, node: NodeId, port: &str, value: f64) {
    let change = ArtisanEdit::SetConstant {
        node,
        port: port.into(),
        values: vec![Value::Number(value)],
    };
    edit(ws, change);
}

pub(super) fn wire(ws: &mut Workspace, from: (NodeId, &str), to: (NodeId, &str)) {
    let [from, to] = [from, to].map(|(n, p)| PortRef::new(n, p));
    edit(ws, ArtisanEdit::Connect { from, to });
}

/// A new graph of the bar's analysis: the height, the largest stress and the
/// mass, with a requirement on each.
struct Graph {
    height: NodeId,
    mass: NodeId,
    limits: [NodeId; 2],
}

pub(super) fn result(ws: &mut Workspace, number: &str) -> NodeId {
    let node = add(ws, RESULT);
    set(ws, node, STUDY, text("Static.1"));
    set(ws, node, NUMBER, text(number));
    node
}

fn limited(ws: &mut Workspace, stress: f64, mass: f64) -> Graph {
    clamp(ws);
    push_down(ws, FORCE);
    assert!(ws.run("new_design_graph"));
    let variable = add(ws, VARIABLE);
    let of = height(ws);
    set(ws, variable, "of", text(&of));
    let found = ["max_von_mises", "mass"].map(|n| result(ws, n));
    let limits = [(found[0], stress), (found[1], mass)].map(|(node, limit)| {
        let own = add(ws, REQUIREMENT);
        wire(ws, (node, "value"), (own, "value"));
        give(ws, own, "limit", limit);
        own
    });
    Graph {
        height: variable,
        mass: found[1],
        limits,
    }
}

/// The rule of a user who knows bending: t' = t sqrt(stress / limit).
fn by_rule(ws: &mut Workspace, g: &Graph) {
    set(ws, g.limits[0], "tolerance", Value::Number(1.0));
    let root = add(ws, "math.sqrt@1");
    wire(ws, (g.limits[0], "use"), (root, "value"));
    let next = add(ws, "math.multiply@1");
    wire(ws, (g.height, "value"), (next, "a"));
    wire(ws, (root, "result"), (next, "b"));
    let back = LoopEdit::ConnectBack {
        from: PortRef::new(next, "result"),
        to: PortRef::new(g.height, "value"),
        start: vec![Value::Number(5.0)],
    };
    ws.graph_edit(&back).unwrap();
    let repeat = add(ws, REPEAT);
    for limit in g.limits {
        wire(ws, (limit, "kept"), (repeat, "until"));
    }
}

pub(super) fn own(ws: &Workspace) -> &crate::design_loop::DesignLoop {
    ws.design_graph().unwrap()
}

pub(super) fn height_now(ws: &Workspace) -> f64 {
    let own = own(ws).graph.graph().nodes.iter();
    let of = own
        .filter(|n| n.ty == VARIABLE)
        .map(|n| n.options["of"].to_string());
    let (doc, of) = of
        .map(|k| ws.cx.graph.dimension(&k).unwrap())
        .next()
        .unwrap();
    doc.param_value(&of.parameter).unwrap().0
}

/// Bending stress at the clamp, 6 F L / (b t^2).
fn by_hand(limit: f64) -> f64 {
    (6.0 * FORCE * LENGTH / (20.0 * limit)).sqrt()
}

#[test]
fn a_thickness_is_found_for_stress_and_mass() {
    let mut ws = analysis_of(Made::OneBody);
    let g = limited(&mut ws, 60.0, 0.17);
    by_rule(&mut ws, &g);
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    println!("{:?}", ws.status_text);
    let history = own(&ws).history.clone();
    for r in &history.rounds {
        println!("{:?} {:?} {:?}", r.design, r.holds, r.troubles);
    }
    assert_eq!(history.end, Some(End::Holds));
    let found = history.rounds.last().unwrap().design[0].1;
    // The clamp makes the largest stress of the model higher than the
    // formula has it: the bar comes out thicker, but not by much.
    let hand = by_hand(60.0);
    assert!(found > 0.95 * hand && found < 1.35 * hand, "{found} {hand}");
    // Whether the last one stands just inside or just outside its limit
    // depends on the last digits; the text says which.
    let told = ws.status_text.clone().unwrap();
    let kept = ["requirements hold", "requirements are kept"];
    assert!(kept.iter().any(|k| told.contains(k)), "{told}");
    // The model is as it was, until the design is given to it.
    assert_eq!(height_now(&ws), 10.0);
    assert!(ws.run("graph_apply"));
    assert!(ws.field_text("f_graph_changes").contains("10"));
    ws.ok();
    ws.sync_products();
    assert_eq!(ws.error, None);
    assert!((height_now(&ws) - found).abs() < 1e-9);
    // The rounds still hold: nothing is computed again.
    assert!(ws.run("graph_run"));
    assert_eq!(own(&ws).history.rounds, history.rounds);
    // One undo takes the design back.
    assert!(ws.run("undo"));
    ws.sync_products();
    assert_eq!(height_now(&ws), 10.0);
}

#[test]
fn the_example_runs_once_its_dimension_is_chosen() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    assert!(ws.run("new_design_graph"));
    assert!(ws.run("graph_example"));
    assert!(!ws.enabled("graph_example"));
    let variable = own(&ws).graph.graph().nodes[0].id;
    let of = height(&ws);
    set(&mut ws, variable, "of", text(&of));
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    let history = &own(&ws).history;
    assert_eq!(history.end, Some(End::Holds), "{:?}", ws.status_text);
    let found = history.rounds.last().unwrap().design[0].1;
    let hand = by_hand(150.0);
    assert!(found > 0.9 * hand && found < 1.5 * hand, "{found} {hand}");
}

#[test]
fn a_design_that_cannot_be_made_is_told_and_the_search_goes_on() {
    let mut ws = analysis_of(Made::OneBody);
    let g = limited(&mut ws, 60.0, 1.0);
    // Below nothing there is no pad.
    set(&mut ws, g.height, "low", Value::Number(-4.0));
    set(&mut ws, g.height, "high", Value::Number(20.0));
    let search = add(&mut ws, SEARCH);
    set(&mut ws, search, "most", Value::Integer(12));
    wire(&mut ws, (g.mass, "value"), (search, "least"));
    wire(&mut ws, (g.limits[0], "use"), (search, "limits"));
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    println!("{:?}", ws.status_text);
    let history = own(&ws).history.clone();
    for r in &history.rounds {
        println!("{:?} {:?} {:?}", r.design, r.holds, r.troubles);
    }
    assert!(history.rounds.iter().any(|r| !r.troubles.is_empty()));
    let best = history.best.as_ref().unwrap();
    assert!(best.allowed);
    let found = history.series()[best.rounds[0]].design[0].1;
    let hand = by_hand(60.0);
    assert!(found > 0.95 * hand && found < 1.4 * hand, "{found} {hand}");
    // One that was not computed is no design that does not hold.
    let mut failed = history.rounds.iter().filter(|r| !r.troubles.is_empty());
    assert!(failed.all(|r| r.holds.is_none()));
    let said = ws.status_text.clone().unwrap_or_default();
    assert!(said.contains("could not be computed"), "{said}");
    // The table has the best marked, and names what was varied.
    assert!(ws.run("graph_compare"));
    let rows = ws.list_rows("f_graph_table");
    assert_eq!(rows.len(), history.rounds.len());
    let best = |i: &usize| ws.list_sign("f_graph_table", *i) == Some(crate::command::RowSign::Best);
    assert_eq!((0..rows.len()).filter(best).count(), 1);
    assert!(!ws.chart("f_graph_chart").series.is_empty());
}

#[test]
fn a_graph_is_saved_and_opened_with_its_rounds() {
    let mut ws = analysis_of(Made::OneBody);
    let g = limited(&mut ws, 60.0, 0.2);
    assert!(ws.run("graph_run"));
    assert_eq!(own(&ws).history.end, Some(End::Once));
    give(&mut ws, g.height, "value", 12.0);
    assert!(ws.run("graph_run_once"));
    assert_eq!(own(&ws).history.rounds.len(), 2);
    let kept = own(&ws).clone();
    let saved = ws.document_text();
    // Alone: it opens, computes nothing and says what is missing.
    let mut alone = Workspace::empty();
    assert!(alone.opened(&saved, Some("/work/Graph1.kgraph".into())));
    assert_eq!(own(&alone), &kept);
    assert!(!alone.enabled("graph_run"));
    let of_height = |ws: &Workspace| {
        let report = ws.design_graph_report();
        report.node(g.height).unwrap().state.clone()
    };
    let kangal_artisan::NodeState::Error(why) = of_height(&alone) else {
        panic!("{:?}", of_height(&alone));
    };
    assert!(why.contains("is not open"), "{why}");
    // As the window does after every event.
    alone.sync_products();
    assert!(!alone.enabled("graph_run"));
}
