// SPDX-License-Identifier: AGPL-3.0-or-later
//! The graph, its data rule and the executor (artisan-core.md §7).

use glam::DVec3;
use kangal_artisan::*;
use std::sync::OnceLock;

fn num(v: f64) -> Value {
    Value::Number(v)
}

fn nums(t: &Tree) -> Vec<(String, Vec<f64>)> {
    t.branches()
        .map(|(p, v)| {
            (
                p.to_string(),
                v.iter().map(|x| x.as_number().unwrap()).collect(),
            )
        })
        .collect()
}

fn port(n: NodeId, p: &str) -> PortRef {
    PortRef::new(n, p)
}

struct G {
    reg: Registry,
    g: Graph,
}

impl G {
    fn new() -> G {
        G {
            reg: Registry::standard(),
            g: Graph::default(),
        }
    }

    fn add(&mut self, ty: &str) -> NodeId {
        self.g.add_node(&self.reg, ty).unwrap()
    }

    fn set(&mut self, n: NodeId, p: &str, v: Vec<Value>) {
        self.g.set_constant(&self.reg, n, p, v).unwrap();
    }

    fn wire(&mut self, a: NodeId, ap: &str, b: NodeId, bp: &str) {
        self.g.connect(&self.reg, port(a, ap), port(b, bp)).unwrap();
    }

    fn run(&self) -> Evaluation {
        Executor::default().run(&self.reg, &self.g, &CancelToken::new())
    }
}

/// An optional input of single values with nothing on it: the node runs for
/// the others, and with a value on it for that one too.
#[test]
fn an_optional_input_without_data_does_not_hold_a_node_up() {
    use kangal_artisan::node::{Access, Group, NodeDef, PortSpec};
    let item = |name| PortSpec::new(name, ValueType::Number, Access::Item, "");
    let mut g = G::new();
    g.reg.add(NodeDef {
        id: "test.more@1",
        title: "More",
        summary: "",
        group: Group::Maths,
        inputs: vec![item("a"), item("more").optional()],
        outputs: vec![item("sum")],
        options: Vec::new(),
        run: |c| {
            let more = match c.list(1).is_empty() {
                true => 0.0,
                false => c.num(1)?,
            };
            c.set(0, Value::Number(c.num(0)? + more));
            Ok(())
        },
    });
    let n = g.add("test.more@1");
    g.set(n, "a", vec![num(1.0), num(2.0)]);
    let sums = |g: &G| nums(g.run().output(&port(n, "sum")).unwrap())[0].1.clone();
    assert_eq!(sums(&g), [1.0, 2.0]);
    g.set(n, "more", vec![num(10.0)]);
    assert_eq!(sums(&g), [11.0, 12.0]);
    // One that is needed still says that it is missing.
    let without = g.add("test.more@1");
    let ran = g.run();
    assert!(matches!(ran.state(without), Some(NodeState::Warning(_))));
}

#[test]
fn matching_by_path_broadcasts_a_single_branch() {
    let mut g = G::new();
    let a = g.add("tree.graft@1");
    let src = g.add("input.number@1");
    g.set(src, "value", vec![num(1.0), num(2.0), num(3.0)]);
    g.wire(src, "value", a, "tree");
    let add = g.add("math.add@1");
    g.wire(a, "tree", add, "a");
    g.set(add, "b", vec![num(10.0)]);
    let ev = g.run();
    // {0;0} {0;1} {0;2} each plus the one-branch constant.
    assert_eq!(
        nums(ev.output(&port(add, "result")).unwrap()),
        [
            ("{0;0}".to_string(), vec![11.0]),
            ("{0;1}".to_string(), vec![12.0]),
            ("{0;2}".to_string(), vec![13.0])
        ]
    );
}

#[test]
fn absent_branches_are_empty_by_path_and_repeat_by_order() {
    let mut g = G::new();
    // a: {0;0} [1] {0;1} [2]; b: {0} [10] {1} [20] {2} [30]
    let a = g.add("tree.graft@1");
    let an = g.add("input.number@1");
    g.set(an, "value", vec![num(1.0), num(2.0)]);
    g.wire(an, "value", a, "tree");
    let b = g.add("seq.series@1");
    g.set(b, "start", vec![num(10.0)]);
    g.set(b, "step", vec![num(10.0)]);
    g.set(b, "count", vec![Value::Integer(3)]);
    let bg = g.add("tree.graft@1");
    g.wire(b, "series", bg, "tree");
    let simp = g.add("tree.simplify@1");
    g.wire(bg, "tree", simp, "tree");
    let add = g.add("math.add@1");
    g.wire(a, "tree", add, "a");
    g.wire(simp, "tree", add, "b");
    let ev = g.run();
    // By path no branch is shared: every run lacks one side.
    assert_eq!(ev.output(&port(add, "result")).unwrap().item_count(), 0);
    g.g.node_mut(add).unwrap().by_order = true;
    let ev = g.run();
    // By order: three runs (b has most branches), paths of b, a's last
    // branch repeating.
    assert_eq!(
        nums(ev.output(&port(add, "result")).unwrap()),
        [
            ("{0}".to_string(), vec![11.0]),
            ("{1}".to_string(), vec![22.0]),
            ("{2}".to_string(), vec![32.0])
        ]
    );
}

#[test]
fn longest_shortest_and_cross_item_matching() {
    let mut g = G::new();
    let add = g.add("math.add@1");
    g.set(add, "a", vec![num(1.0), num(2.0), num(3.0)]);
    g.set(add, "b", vec![num(10.0), num(20.0)]);
    let out = |g: &G| {
        nums(g.run().output(&port(add, "result")).unwrap())[0]
            .1
            .clone()
    };
    assert_eq!(out(&g), [11.0, 22.0, 23.0]);
    g.g.node_mut(add).unwrap().matching = Matching::Shortest;
    assert_eq!(out(&g), [11.0, 22.0]);
    g.g.node_mut(add).unwrap().matching = Matching::Cross;
    assert_eq!(out(&g), [11.0, 21.0, 12.0, 22.0, 13.0, 23.0]);
}

#[test]
fn list_outputs_of_several_runs_go_to_sub_paths() {
    let mut g = G::new();
    let s = g.add("seq.series@1");
    g.set(s, "count", vec![Value::Integer(2), Value::Integer(3)]);
    let ev = g.run();
    assert_eq!(
        nums(ev.output(&port(s, "series")).unwrap()),
        [
            ("{0;0}".to_string(), vec![0.0, 1.0]),
            ("{0;1}".to_string(), vec![0.0, 1.0, 2.0])
        ]
    );
    g.set(s, "count", vec![Value::Integer(2)]);
    assert_eq!(
        nums(g.run().output(&port(s, "series")).unwrap()),
        [("{0}".to_string(), vec![0.0, 1.0])]
    );
}

#[test]
fn port_flags_apply_in_order() {
    let mut g = G::new();
    let src = g.add("input.number@1");
    g.set(src, "value", vec![num(1.0), num(2.0)]);
    let len = g.add("list.length@1");
    g.wire(src, "value", len, "list");
    assert_eq!(
        g.run().output(&port(len, "length")).unwrap().item_count(),
        1
    );
    g.g.node_mut(len).unwrap().flags.insert(
        "list".into(),
        PortFlags {
            graft: true,
            ..PortFlags::default()
        },
    );
    // Grafted: one item per branch, two lengths of 1.
    let ev = g.run();
    let t = ev.output(&port(len, "length")).unwrap();
    assert_eq!(t.branch_count(), 2);
    let rev = g.add("list.item@1");
    g.wire(src, "value", rev, "list");
    g.g.node_mut(rev).unwrap().flags.insert(
        "list".into(),
        PortFlags {
            reverse: true,
            ..PortFlags::default()
        },
    );
    assert_eq!(
        g.run().output(&port(rev, "item")).unwrap().values().next(),
        Some(&num(2.0))
    );
    // Flags survive a JSON round trip; unset ones are not written.
    let json = serde_json::to_string(&g.g).unwrap();
    assert!(json.contains("\"reverse\":true") && !json.contains("\"flatten\""));
    let back: Graph = serde_json::from_str(&json).unwrap();
    assert_eq!(back, g.g);
}

#[test]
fn wires_are_checked_and_cycles_refused() {
    let mut g = G::new();
    let a = g.add("math.add@1");
    let b = g.add("math.add@1");
    let p = g.add("vector.point@1");
    g.wire(a, "result", b, "a");
    let e =
        g.g.connect(&g.reg, port(b, "result"), port(a, "a"))
            .unwrap_err();
    assert!(e.0.contains("cycle"), "{e}");
    let e =
        g.g.connect(&g.reg, port(a, "result"), port(b, "a"))
            .unwrap_err();
    assert!(e.0.contains("already"), "{e}");
    let e =
        g.g.connect(&g.reg, port(a, "nope"), port(b, "b"))
            .unwrap_err();
    assert!(e.0.contains("outputs: result"), "{e}");
    let e =
        g.g.connect(&g.reg, port(p, "point"), port(b, "x"))
            .unwrap_err();
    assert!(e.0.contains("inputs: a, b"), "{e}");
    let n = g.add("math.sin@1");
    let e =
        g.g.connect(&g.reg, port(p, "point"), port(n, "angle"))
            .unwrap_err();
    assert!(e.0.contains("cannot take"), "{e}");
    assert!(g.g.add_node(&g.reg, "math.nothing@1").is_err());
    assert!(g
        .g
        .set_constant(&g.reg, n, "angle", vec![Value::Point(DVec3::X)])
        .is_err());
    g.g.disconnect(&port(a, "result"), &port(b, "a")).unwrap();
    assert!(g.g.disconnect(&port(a, "result"), &port(b, "a")).is_err());
    // Removing a node takes its wires and outputs.
    g.wire(a, "result", b, "a");
    g.g.publish(&g.reg, "sum", OutputKind::Number, port(a, "result"))
        .unwrap();
    g.g.remove_node(a).unwrap();
    assert!(g.g.wires.is_empty() && g.g.outputs.is_empty());
    // Ids are never reused.
    let c = g.add("math.add@1");
    assert!(c.0 > n.0);
}

#[test]
fn a_cyclic_graph_written_by_hand_fails_its_nodes_without_panic() {
    let mut g = G::new();
    let a = g.add("math.add@1");
    let b = g.add("math.add@1");
    let c = g.add("math.add@1");
    g.wire(a, "result", b, "a");
    g.g.wires.push(Wire {
        from: port(b, "result"),
        to: port(a, "a"),
    });
    let ev = g.run();
    assert!(matches!(ev.state(a), Some(NodeState::Error(e)) if e.contains("cycle")));
    assert!(matches!(ev.state(b), Some(NodeState::Error(_))));
    assert_eq!(ev.state(c), Some(&NodeState::Ok));
}

#[test]
fn the_cache_skips_unchanged_nodes_and_cuts_off_early() {
    let mut g = G::new();
    let x = g.add("input.number@1");
    g.set(x, "value", vec![num(2.5)]);
    // round(x) feeds a chain of three nodes.
    let r = g.add("math.round@1");
    g.wire(x, "value", r, "value");
    let m = g.add("math.multiply@1");
    g.wire(r, "result", m, "a");
    g.set(m, "b", vec![num(10.0)]);
    let s = g.add("math.sin@1");
    g.wire(m, "result", s, "angle");
    let mut ex = Executor::default();
    let cancel = CancelToken::new();
    let ev = ex.run(&g.reg, &g.g, &cancel);
    assert_eq!(ev.runs, 4);
    // Nothing changed: nothing runs.
    let ev = ex.run(&g.reg, &g.g, &cancel);
    assert_eq!(ev.runs, 0);
    assert!(ev.nodes.values().all(|r| r.cached));
    // 2.5 to 2.6: the number and the round run again, but round still
    // gives 3, so multiply and sine are taken from the cache.
    g.set(x, "value", vec![num(2.6)]);
    let ev = ex.run(&g.reg, &g.g, &cancel);
    assert_eq!(ev.runs, 2);
    assert!(ev.nodes[&m].cached && ev.nodes[&s].cached);
    // A real change runs the chain.
    g.set(x, "value", vec![num(4.0)]);
    assert_eq!(ex.run(&g.reg, &g.g, &cancel).runs, 4);
    assert_eq!(ex.runs, 10);
    // Back to a value seen before: all from the cache.
    g.set(x, "value", vec![num(2.5)]);
    assert_eq!(ex.run(&g.reg, &g.g, &cancel).runs, 0);
}

#[test]
fn the_cache_keeps_the_most_recently_used_up_to_its_capacity() {
    let mut g = G::new();
    let x = g.add("input.number@1");
    let mut ex = Executor::new(3);
    let cancel = CancelToken::new();
    for k in 0..10 {
        g.set(x, "value", vec![num(f64::from(k))]);
        ex.run(&g.reg, &g.g, &cancel);
        assert!(ex.cached() <= 3);
    }
    // 9 and 8 are still there; 0 is gone.
    g.set(x, "value", vec![num(8.0)]);
    assert_eq!(ex.run(&g.reg, &g.g, &cancel).runs, 0);
    g.set(x, "value", vec![num(0.0)]);
    assert_eq!(ex.run(&g.reg, &g.g, &cancel).runs, 1);
    let mut none = Executor::new(0);
    none.run(&g.reg, &g.g, &cancel);
    assert_eq!(none.run(&g.reg, &g.g, &cancel).runs, 1);
}

static STOP: OnceLock<CancelToken> = OnceLock::new();

fn stopper(c: &mut Call) -> Result<(), String> {
    STOP.get().expect("set").cancel();
    let v = c.value(0)?.clone();
    c.set(0, v);
    Ok(())
}

#[test]
fn a_cancelled_run_keeps_the_last_results_as_stale() {
    let mut reg = Registry::standard();
    let mut d = reg.get("input.number@1").unwrap().clone();
    d.id = "test.stop@1";
    d.run = stopper;
    reg.add(d);
    let mut g = Graph::default();
    let x = g.add_node(&reg, "input.number@1").unwrap();
    g.set_constant(&reg, x, "value", vec![num(1.0)]).unwrap();
    let a = g.add_node(&reg, "math.add@1").unwrap();
    g.connect(&reg, port(x, "value"), port(a, "a")).unwrap();
    let mut ex = Executor::default();
    let ok = ex.run(&reg, &g, &CancelToken::new());
    assert!(!ok.cancelled);
    assert_eq!(
        ok.output(&port(a, "result")).unwrap().values().next(),
        Some(&num(1.0))
    );
    // A cancelled token: every node is stale with what it had.
    let cancel = CancelToken::new();
    cancel.cancel();
    g.set_constant(&reg, x, "value", vec![num(5.0)]).unwrap();
    let ev = ex.run(&reg, &g, &cancel);
    assert!(ev.cancelled);
    assert_eq!(ev.state(a), Some(&NodeState::Stale));
    assert_eq!(
        ev.output(&port(a, "result")).unwrap().values().next(),
        Some(&num(1.0))
    );
    assert_eq!(
        ev.published(&g, "none").unwrap_err(),
        "no output is named 'none'"
    );
    // Cancelled part way: the node that cancels and those after it are
    // stale; nothing half-made is cached.
    let s = g.add_node(&reg, "test.stop@1").unwrap();
    g.connect(&reg, port(x, "value"), port(s, "value")).unwrap();
    let after = g.add_node(&reg, "math.negate@1").unwrap();
    g.connect(&reg, port(s, "value"), port(after, "value"))
        .unwrap();
    let token = STOP.get_or_init(CancelToken::new).clone();
    let ev = ex.run(&reg, &g, &token);
    assert!(ev.cancelled);
    assert_eq!(ev.state(x), Some(&NodeState::Ok));
    assert_eq!(ev.state(s), Some(&NodeState::Stale));
    assert_eq!(ev.state(after), Some(&NodeState::Stale));
}

#[test]
fn a_run_cancelled_before_it_starts_runs_and_caches_nothing() {
    let mut g = G::new();
    let s = g.add("seq.series@1");
    g.set(s, "count", vec![Value::Integer(1_000_000)]);
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut ex = Executor::default();
    let ev = ex.run(&g.reg, &g.g, &cancel);
    assert_eq!(ev.state(s), Some(&NodeState::Stale));
    assert_eq!(ex.cached(), 0);
}

#[test]
fn a_missing_node_type_keeps_its_data_and_fails_only_downstream() {
    let mut g = G::new();
    let x = g.add("input.number@1");
    g.set(x, "value", vec![num(3.0)]);
    let a = g.add("math.add@1");
    g.wire(x, "value", a, "a");
    let ok =
        g.g.publish(&g.reg, "kept", OutputKind::Number, port(x, "value"))
            .unwrap();
    g.g.publish(&g.reg, "lost", OutputKind::Number, port(a, "result"))
        .unwrap();
    // A newer program's node, as a file would carry it.
    let mut doc = GraphDoc {
        graph: g.g.clone(),
        layout: Layout::default(),
    };
    doc.layout.positions.insert(a, [10.0, 20.0]);
    let mut json: serde_json::Value = serde_json::to_value(&doc).unwrap();
    let node = json["graph"]["nodes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|n| n["id"] == a.0)
        .unwrap();
    node["type"] = "math.future_add@3".into();
    node["options"] = serde_json::json!({"mode": {"Text": "fast"}});
    let text = serde_json::to_string(&json).unwrap();
    let back: GraphDoc = serde_json::from_str(&text).unwrap();
    // Written back unchanged.
    assert_eq!(serde_json::to_value(&back).unwrap(), json);
    let ev = Executor::default().run(&g.reg, &back.graph, &CancelToken::new());
    assert!(
        matches!(ev.state(a), Some(NodeState::Error(e)) if e.contains("missing node") && e.contains("math.future_add@3"))
    );
    assert_eq!(ev.state(x), Some(&NodeState::Ok));
    assert_eq!(
        nums(&ev.published(&back.graph, "kept").unwrap())[0].1,
        [3.0]
    );
    let e = ev.published(&back.graph, "lost").unwrap_err();
    assert!(e.contains("output 'lost'"), "{e}");
    let _ = ok;
}

#[test]
fn errors_pass_downstream_and_warnings_do_not() {
    let mut g = G::new();
    let c = g.add("math.compare@1");
    g.g.set_option(&g.reg, c, "operator", Value::Text("~".into()))
        .unwrap();
    let not = g.add("math.not@1");
    g.wire(c, "result", not, "value");
    let d = g.add("math.divide@1");
    g.set(d, "b", vec![num(0.0), num(2.0)]);
    g.set(d, "a", vec![num(4.0)]);
    let ev = g.run();
    assert!(matches!(ev.state(c), Some(NodeState::Error(_))));
    assert!(matches!(ev.state(not), Some(NodeState::Error(e)) if e.contains("node 1")));
    assert!(matches!(ev.state(d), Some(NodeState::Warning(w)) if w[0].contains("zero")));
    assert_eq!(nums(ev.output(&port(d, "result")).unwrap())[0].1, [2.0]);
    // A text that does not read as a number is a warning, not a panic.
    let s = g.add("math.sin@1");
    g.set(s, "angle", vec![Value::Text("abc".into()), num(0.0)]);
    let ev = g.run();
    assert!(matches!(ev.state(s), Some(NodeState::Warning(w)) if w[0].contains("cannot convert")));
    // An input with no data and no default warns and gives nothing.
    let p = g.add("output.number@1");
    let ev = g.run();
    assert!(matches!(ev.state(p), Some(NodeState::Warning(w)) if w[0].contains("no data")));
    assert!(g.g.set_option(&g.reg, c, "nothing", num(1.0)).is_err());
}

/// The flange in the engine alone: n points on a circle of diameter pcd.
fn bolt_circle(g: &mut G, pcd: f64, n: i64) -> (NodeId, NodeId) {
    let count = g.add("input.integer@1");
    g.set(count, "value", vec![Value::Integer(n)]);
    let dia = g.add("input.number@1");
    g.set(dia, "value", vec![num(pcd)]);
    let step = g.add("math.divide@1");
    g.set(step, "a", vec![num(std::f64::consts::TAU)]);
    g.wire(count, "value", step, "b");
    let series = g.add("seq.series@1");
    g.wire(step, "result", series, "step");
    g.wire(count, "value", series, "count");
    let radius = g.add("math.divide@1");
    g.wire(dia, "value", radius, "a");
    g.set(radius, "b", vec![num(2.0)]);
    let cos = g.add("math.cos@1");
    let sin = g.add("math.sin@1");
    g.wire(series, "series", cos, "angle");
    g.wire(series, "series", sin, "angle");
    let x = g.add("math.multiply@1");
    let y = g.add("math.multiply@1");
    g.wire(cos, "result", x, "a");
    g.wire(radius, "result", x, "b");
    g.wire(sin, "result", y, "a");
    g.wire(radius, "result", y, "b");
    let pt = g.add("vector.point@1");
    g.wire(x, "result", pt, "x");
    g.wire(y, "result", pt, "y");
    let publish = g.add("output.point@1");
    g.wire(pt, "point", publish, "point");
    g.g.publish(&g.reg, "holes", OutputKind::Point, port(publish, "point"))
        .unwrap();
    (count, dia)
}

#[test]
fn bolt_circle_points_follow_the_count() {
    let mut g = G::new();
    let (count, _) = bolt_circle(&mut g, 100.0, 6);
    let mut ex = Executor::default();
    let cancel = CancelToken::new();
    let points = |ex: &mut Executor, g: &G| -> Vec<DVec3> {
        let ev = ex.run(&g.reg, &g.g, &cancel);
        ev.published(&g.g, "holes")
            .unwrap()
            .values()
            .map(|v| match v {
                Value::Point(p) => *p,
                other => panic!("{other:?}"),
            })
            .collect()
    };
    let six = points(&mut ex, &g);
    assert_eq!(six.len(), 6);
    assert!((six[0] - DVec3::new(50.0, 0.0, 0.0)).length() < 1e-12);
    assert!(
        (six[1] - DVec3::new(25.0, 50.0 * (std::f64::consts::PI / 3.0).sin(), 0.0)).length() < 1e-9
    );
    g.set(count, "value", vec![Value::Integer(8)]);
    let eight = points(&mut ex, &g);
    assert_eq!(eight.len(), 8);
    assert!((eight[2] - DVec3::new(0.0, 50.0, 0.0)).length() < 1e-9);
    // Bit for bit the same in a new executor.
    let again = points(&mut Executor::default(), &g);
    assert_eq!(
        eight
            .iter()
            .map(|p| p.to_array().map(f64::to_bits))
            .collect::<Vec<_>>(),
        again
            .iter()
            .map(|p| p.to_array().map(f64::to_bits))
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_semantic_layer_alone_evaluates_and_layout_is_separate() {
    let mut g = G::new();
    bolt_circle(&mut g, 80.0, 4);
    let mut doc = GraphDoc {
        graph: g.g.clone(),
        layout: Layout::default(),
    };
    doc.layout.positions.insert(NodeId(1), [0.0, 0.0]);
    doc.layout.groups.push(graph::Group {
        name: "inputs".into(),
        nodes: vec![NodeId(1), NodeId(2)],
        colour: Some([200, 120, 40]),
    });
    let json = serde_json::to_string(&doc).unwrap();
    let back: GraphDoc = serde_json::from_str(&json).unwrap();
    assert_eq!(back, doc);
    // No layout at all: the same results.
    let only: GraphDoc = serde_json::from_value(
        serde_json::json!({ "graph": serde_json::to_value(&doc.graph).unwrap() }),
    )
    .unwrap();
    let cancel = CancelToken::new();
    let a = Executor::default().run(&g.reg, &doc.graph, &cancel);
    let b = Executor::default().run(&g.reg, &only.graph, &cancel);
    assert_eq!(
        a.published(&doc.graph, "holes"),
        b.published(&only.graph, "holes")
    );
    // Removing node 2 tidies the layout.
    doc.graph.remove_node(NodeId(2)).unwrap();
    doc.tidy_layout();
    assert_eq!(doc.layout.groups[0].nodes, [NodeId(1)]);
}

#[test]
fn publish_checks_names_and_types() {
    let mut g = G::new();
    let x = g.add("input.number@1");
    let p = g.add("vector.point@1");
    g.g.publish(&g.reg, "r", OutputKind::Number, port(x, "value"))
        .unwrap();
    assert!(g
        .g
        .publish(&g.reg, "r", OutputKind::Number, port(x, "value"))
        .is_err());
    assert!(g
        .g
        .publish(&g.reg, " ", OutputKind::Number, port(x, "value"))
        .is_err());
    assert!(g
        .g
        .publish(&g.reg, "a\\b", OutputKind::Number, port(x, "value"))
        .is_err());
    assert!(g
        .g
        .publish(&g.reg, "q", OutputKind::Number, port(p, "point"))
        .is_err());
    let id =
        g.g.publish(&g.reg, "q", OutputKind::Point, port(p, "point"))
            .unwrap();
    assert!(id > p.0);
    g.g.unpublish("q").unwrap();
    assert!(g.g.unpublish("q").is_err());
}

/// A layout keyed by node ids survives being read through a flattened
/// container, where map keys arrive as text (the part feature stores the
/// graph that way).
#[test]
fn a_layout_reads_back_through_a_flattened_container() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Holder {
        #[serde(flatten)]
        doc: GraphDoc,
    }
    let mut doc = GraphDoc::default();
    doc.layout.positions.insert(NodeId(2), [10.0, 20.0]);
    doc.layout.colours.insert(NodeId(7), [1, 2, 3]);
    let text = serde_json::to_string(&Holder { doc }).unwrap();
    let back: Holder = serde_json::from_str(&text).unwrap();
    assert_eq!(back.doc.layout.positions[&NodeId(2)], [10.0, 20.0]);
    assert_eq!(back.doc.layout.colours[&NodeId(7)], [1, 2, 3]);
    let id: NodeId = serde_json::from_str("5").unwrap();
    assert_eq!(id, NodeId(5));
    assert!(serde_json::from_str::<NodeId>("\"x\"").is_err());
}

// A one-branch input is broadcast without adding its own path.
#[test]
fn a_single_branch_pattern_broadcasts_without_a_phantom_branch() {
    for ty in ["list.cull@1", "list.dispatch@1"] {
        let mut g = G::new();
        // {0;0} [1 2 3] and {0;1} [4 5 6]: two series grafted by count.
        let s = g.add("seq.series@1");
        g.set(s, "start", vec![num(1.0), num(4.0)]);
        g.set(s, "count", vec![Value::Integer(3)]);
        let node = g.add(ty);
        g.wire(s, "series", node, "list");
        // The pattern is one branch {0}.
        g.set(node, "pattern", vec![Value::Bool(true), Value::Bool(false)]);
        let ev = g.run();
        assert_eq!(ev.state(node), Some(&NodeState::Ok), "{ty}");
        let first = if ty == "list.cull@1" { "list" } else { "a" };
        assert_eq!(
            nums(ev.output(&port(node, first)).unwrap()),
            [
                ("{0;0}".to_string(), vec![1.0, 3.0]),
                ("{0;1}".to_string(), vec![4.0, 6.0])
            ],
            "{ty}"
        );
    }
    // The other way round: a one-branch list with a grafted pattern {0;0}
    // [true] {0;1} [false]. There is no {0} branch with an empty pattern.
    let mut g = G::new();
    let flags = g.add("input.boolean@1");
    g.set(flags, "value", vec![Value::Bool(true), Value::Bool(false)]);
    let graft = g.add("tree.graft@1");
    g.wire(flags, "value", graft, "tree");
    let cull = g.add("list.cull@1");
    g.set(cull, "list", vec![num(1.0), num(2.0), num(3.0)]);
    g.wire(graft, "tree", cull, "pattern");
    let ev = g.run();
    assert_eq!(ev.state(cull), Some(&NodeState::Ok));
    assert_eq!(
        nums(ev.output(&port(cull, "list")).unwrap()),
        [
            ("{0;0}".to_string(), vec![1.0, 2.0, 3.0]),
            ("{0;1}".to_string(), vec![])
        ]
    );
    // Two one-branch inputs on different paths still pair over both.
    let mut g = G::new();
    let a = g.add("input.number@1");
    g.set(a, "value", vec![num(1.0)]);
    let add = g.add("math.add@1");
    g.wire(a, "value", add, "a");
    g.set(add, "b", vec![num(2.0)]);
    assert_eq!(
        nums(g.run().output(&port(add, "result")).unwrap()),
        [("{0}".to_string(), vec![3.0])]
    );
}

// Two different failures never share a cached result.
#[test]
fn different_upstream_failures_do_not_share_a_cache_entry() {
    let mut g = G::new();
    let bad = |g: &mut G, op: &str| {
        let c = g.add("math.compare@1");
        g.g.set_option(&g.reg, c, "operator", Value::Text(op.into()))
            .unwrap();
        let not = g.add("math.not@1");
        g.wire(c, "result", not, "value");
        (c, not)
    };
    let (c1, n1) = bad(&mut g, "~");
    let (c2, n2) = bad(&mut g, "?");
    let mut ex = Executor::default();
    let ev = ex.run(&g.reg, &g.g, &CancelToken::new());
    let text = |n| match ev.state(n) {
        Some(NodeState::Error(e)) => e.clone(),
        other => panic!("{other:?}"),
    };
    assert!(text(n1).contains(&format!("node {c1}")), "{}", text(n1));
    assert!(text(n2).contains(&format!("node {c2}")), "{}", text(n2));
    assert_ne!(ev.nodes[&n1].key, ev.nodes[&n2].key);
}

// Limits turn into node errors, not exhausted memory.
#[test]
fn a_cross_reference_above_the_run_limit_is_a_node_error() {
    let mut g = G::new();
    let s = g.add("seq.series@1");
    g.set(s, "count", vec![Value::Integer(10_000)]);
    let p = g.add("vector.point@1");
    for i in ["x", "y", "z"] {
        g.wire(s, "series", p, i);
    }
    g.g.node_mut(p).unwrap().matching = Matching::Cross;
    let ev = g.run();
    assert!(
        matches!(ev.state(p), Some(NodeState::Error(e)) if e.contains("limit of 1000000")),
        "{:?}",
        ev.state(p)
    );
    // Shortest of the same lists is fine.
    g.g.node_mut(p).unwrap().matching = Matching::Shortest;
    let ev = g.run();
    assert_eq!(ev.output(&port(p, "point")).unwrap().item_count(), 10_000);
}

#[test]
fn a_doubling_diamond_graph_stops_at_the_value_limits() {
    let mut g = G::new();
    let src = g.add("input.number@1");
    g.set(src, "value", vec![num(1.0)]);
    // Each level's two nodes read both nodes of the level before, so the
    // values double per level: 2^60 at the end without limits.
    let (mut a, mut b) = ((src, "value"), (src, "value"));
    let mut last = src;
    for _ in 0..60 {
        let na = g.add("list.reverse@1");
        let nb = g.add("list.reverse@1");
        for n in [na, nb] {
            g.wire(a.0, a.1, n, "list");
            if b.0 != a.0 {
                g.wire(b.0, b.1, n, "list");
            }
        }
        (a, b, last) = ((na, "list"), (nb, "list"), nb);
    }
    let ev = g.run();
    assert!(
        matches!(ev.state(last), Some(NodeState::Error(_))),
        "{:?}",
        ev.state(last)
    );
    let total: usize = ev
        .nodes
        .values()
        .flat_map(|r| r.data.outputs.values())
        .map(Tree::item_count)
        .sum();
    assert!(total <= Limits::DEFAULT.max_total_items, "{total}");
    assert!(ev
        .nodes
        .values()
        .any(|r| matches!(&r.state, NodeState::Error(e) if e.contains("limit"))));
}

#[test]
fn a_graph_above_the_node_limit_fails_every_node() {
    let mut g = G::new();
    for _ in 0..3 {
        g.add("input.number@1");
    }
    let mut ex = Executor::default();
    ex.limits.max_nodes = 2;
    let ev = ex.run(&g.reg, &g.g, &CancelToken::new());
    assert_eq!(ev.nodes.len(), 3);
    assert!(ev
        .nodes
        .values()
        .all(|r| matches!(&r.state, NodeState::Error(e) if e.contains("limit of 2 nodes"))));
}

#[test]
fn a_graph_with_the_last_node_id_refuses_new_nodes_without_overflow() {
    let reg = Registry::standard();
    let mut g = Graph::default();
    g.nodes.push(Node::new(NodeId(u32::MAX), "input.number@1"));
    let e = g.add_node(&reg, "input.number@1").unwrap_err();
    assert!(e.0.contains("every node id"), "{e}");
    let e = g
        .publish(
            &reg,
            "x",
            OutputKind::Number,
            port(NodeId(u32::MAX), "value"),
        )
        .unwrap_err();
    assert!(e.0.contains("every node id"), "{e}");
    // `next_id` at the end with a free id: that id is given once.
    let mut g = Graph {
        next_id: u32::MAX,
        ..Graph::default()
    };
    assert_eq!(
        g.add_node(&reg, "input.number@1").unwrap(),
        NodeId(u32::MAX)
    );
    assert!(g.add_node(&reg, "input.number@1").is_err());
}

// Numbers that are not finite never leave a node.
#[test]
fn an_overflowing_result_is_a_node_error_not_an_infinite_value() {
    let mut g = G::new();
    let m = g.add("math.multiply@1");
    g.set(m, "a", vec![num(1e300)]);
    g.set(m, "b", vec![num(1e300)]);
    let pt = g.add("vector.point@1");
    g.wire(m, "result", pt, "x");
    let amp = g.add("math.add@1");
    g.set(amp, "a", vec![Value::Point(DVec3::new(1e308, 0.0, 0.0))]);
    g.set(amp, "b", vec![Value::Vector(DVec3::new(1e308, 0.0, 0.0))]);
    let pass = g.add("input.number@1");
    g.set(pass, "value", vec![num(f64::NAN)]);
    let ev = g.run();
    for n in [m, amp, pass] {
        assert!(
            matches!(ev.state(n), Some(NodeState::Error(e)) if e.contains("not a finite number")),
            "{:?}",
            ev.state(n)
        );
    }
    assert!(matches!(ev.state(pt), Some(NodeState::Error(_))));
    assert!(ev
        .nodes
        .values()
        .flat_map(|r| r.data.outputs.values())
        .flat_map(Tree::values)
        .all(|v| !matches!(v, Value::Number(x) if !x.is_finite())));
}
