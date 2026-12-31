// SPDX-License-Identifier: AGPL-3.0-or-later
//! The block Macro as a graph has it.

use super::{check, EXAMPLES, INPUTS, MACRO, OUTPUTS, TEXT};
use crate::artisan::registry;
use kangal_artisan::{CancelToken, Evaluation, Executor, Graph, NodeId, NodeState, Value};

fn with(inputs: &str, outputs: &str, text: &str) -> (Graph, NodeId) {
    let mut g = Graph::default();
    let node = g.add_node(registry(), MACRO).unwrap();
    for (name, v) in [(INPUTS, inputs), (OUTPUTS, outputs), (TEXT, text)] {
        let v = Value::Text(v.into());
        g.set_option(registry(), node, name, v).unwrap();
    }
    (g, node)
}

fn run(g: &Graph) -> Evaluation {
    Executor::default().run(registry(), g, &CancelToken::new())
}

fn values(g: &Graph, node: NodeId, port: &str) -> Vec<Value> {
    let e = run(g);
    let ran = &e.nodes[&node];
    assert!(!matches!(ran.state, NodeState::Error(_)), "{:?}", ran.state);
    let tree = ran.output(port);
    tree.map_or_else(Vec::new, |t| t.values().cloned().collect())
}

fn error(g: &Graph, node: NodeId) -> String {
    match run(g).state(node) {
        Some(NodeState::Error(e)) => e.clone(),
        other => panic!("{other:?}"),
    }
}

fn numbers(of: &[f64]) -> Vec<Value> {
    of.iter().map(|v| Value::Number(*v)).collect()
}

#[test]
fn a_new_block_spaces_holes_evenly() {
    let mut g = Graph::default();
    let node = g.add_node(registry(), MACRO).unwrap();
    // 80 between the margins at most 30 apart: three gaps.
    assert_eq!(values(&g, node, "count"), numbers(&[4.0]));
    let of = |v: &Value| (v.as_number().unwrap() * 1e3).round() / 1e3;
    let places = values(&g, node, "places");
    let places: Vec<f64> = places.iter().map(of).collect();
    assert_eq!(places, [10.0, 36.667, 63.333, 90.0]);
    let wide = numbers(&[180.0]);
    g.set_constant(registry(), node, "length", wide).unwrap();
    assert_eq!(values(&g, node, "count"), numbers(&[7.0]));
}

#[test]
fn every_example_is_a_macro_of_a_block() {
    for e in EXAMPLES {
        assert_eq!(check(e.inputs, e.outputs, e.text), Ok(()), "{}", e.name);
    }
    let of = |i: usize| with(EXAMPLES[i].inputs, EXAMPLES[i].outputs, EXAMPLES[i].text);
    let (mut g, node) = of(1);
    let sizes = numbers(&[40.0, 25.0, 20.0]);
    g.set_constant(registry(), node, "sizes", sizes).unwrap();
    assert_eq!(values(&g, node, "size"), numbers(&[25.0]));
    assert_eq!(values(&g, node, "spare"), numbers(&[2.0]));
    let (g, node) = of(2);
    let points = values(&g, node, "points");
    assert_eq!(points.len(), 73);
    assert!(points.iter().all(|p| matches!(p, Value::Point(_))));
}

#[test]
fn a_command_for_the_part_is_refused_with_the_reason() {
    // (`pad` alone is a function of the language: it fills up a text.)
    let text = "let d = a * 2;\nrun(\"pad\");\nb = d;";
    let why = check("a = 1", "b", text).unwrap_err();
    assert!(
        why.starts_with("line 2: ") && why.contains("only computes"),
        "{why}"
    );
    let (g, node) = with("a = 1", "b", text);
    assert_eq!(error(&g, node), why);
}

#[test]
fn a_mistake_is_named_at_its_own_line() {
    let line = |text: &str| check("a = 1", "b", text).unwrap_err();
    assert!(line("b = a;\nb = c;").starts_with("line 2: "));
    // One that is not closed is named where it opens, not where the text ends.
    let open = line("b = 1;\nif a > 0 {\n b = 2;");
    assert!(
        open.starts_with("line 2: ") && open.contains("not closed"),
        "{open}"
    );
    let (g, node) = with("a = 0", "b", "b = 1;\nb = [1, 2][5];");
    assert!(error(&g, node).starts_with("line 2: "));
    // Names are not lines.
    assert!(check("a b", "c", "").unwrap_err().starts_with("inputs: "));
    assert!(check("a, a", "c", "").unwrap_err().contains("twice"));
    assert!(check("let", "c", "")
        .unwrap_err()
        .starts_with("inputs and outputs: "));
}

#[test]
fn an_endless_loop_is_stopped_at_its_line() {
    let (g, node) = with("", "b", "b = 0;\nloop {\n b += 1;\n}");
    let why = error(&g, node);
    assert!(why.starts_with("line ") && why.contains("stopped"), "{why}");
}

#[test]
fn an_output_without_a_value_is_said_and_one_that_is_an_input_changes_it() {
    let (g, node) = with("a = 2", "a, b", "a *= 3;");
    let e = run(&g);
    let NodeState::Warning(said) = &e.nodes[&node].state else {
        panic!("{:?}", e.nodes[&node].state)
    };
    assert!(said[0].contains("'b'"), "{said:?}");
    assert_eq!(values(&g, node, "a"), numbers(&[6.0]));
}
