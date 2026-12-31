// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a graph gives the part (docs/design/artisan-core.md §9): it is made
//! ready with what it reads, run, and what it publishes taken out.

use super::running::{run_bounded, BUDGET};
use super::*;
use kangal_artisan::ValueType;
use std::cell::Cell;

/// Evaluates the graph of `a`, the feature `me`, against the parameters of the part as they
/// are now; its reference nodes read what the last update read
/// (`Results::inputs`). The update reads the part's geometry afresh
/// ([`ready_in`]).
pub fn evaluate(doc: &Document, me: FeatureId, a: &Artisan) -> Results {
    let (graph, inputs) = prepared_with(doc, a, &|n| stored_inputs(a, n));
    let ready = Ready { graph, inputs };
    ready.run(doc, me, a)
}

/// The graph of an Artisan feature ready to run: with the parameters and
/// the geometry it reads.
pub struct Ready {
    graph: kangal_artisan::Graph,
    /// What its reference nodes read, by node.
    pub inputs: BTreeMap<NodeId, Vec<Value>>,
}

impl Ready {
    /// Runs it.
    pub fn run(&self, doc: &Document, me: FeatureId, a: &Artisan) -> Results {
        let ev = run_bounded(&self.graph);
        let mut r = results(doc, me, a, &self.graph, &ev, self.inputs.clone());
        r.took = ev.nodes.values().filter_map(|n| n.data.millis).sum();
        r.stamp = (!ev.cancelled).then(|| stamp(doc, me, a));
        r
    }

    /// A hash of the geometry it reads.
    pub fn inputs_key(&self) -> u64 {
        let mut h = kangal_artisan::hash::Fnv::new();
        for (node, values) in &self.inputs {
            h.u64(u64::from(node.0));
            values.iter().for_each(|v| v.hash(&mut h));
        }
        h.finish()
    }
}

/// What a run of the graph of `a` depends on, but for the geometry its
/// reference nodes read: its blocks and wires, the numbers it reads of the
/// part, and whether the part lets it write what it drives.
pub fn stamp(doc: &Document, me: FeatureId, a: &Artisan) -> u64 {
    let graph = with_numbers(doc, a);
    let mut h = crate::update::KeyHasher::new("graph");
    h.str(&format!("{graph:?}"));
    for (node, target) in crate::artisan_dimension::driven(&a.graph.graph) {
        let refused = crate::artisan_dimension::refusal(doc, me, &a.graph.graph, node, &target);
        let kind = doc.param_value(&target).map(|p| p.1);
        h.str(&format!("{refused:?} {kind:?}"));
    }
    h.finish().0 as u64
}

/// The results of `a` if a run would give them again.
pub(super) fn still_valid(doc: &Document, me: FeatureId, a: &Artisan) -> bool {
    let limits = |w: &crate::artisan_dimension::Write| {
        doc.check_param_value(&w.target, w.value)
            .is_ok_and(|v| v == w.value)
    };
    a.results.stamp.is_some_and(|s| s == stamp(doc, me, a)) && a.results.writes.iter().all(limits)
}

/// What a reference node is given between updates: what the last update
/// read.
fn stored_inputs(a: &Artisan, n: &kangal_artisan::Node) -> Vec<Value> {
    a.results.inputs.get(&n.id).cloned().unwrap_or_else(|| {
        vec![Value::Text(
            "the part's geometry is read at the next update".into(),
        )]
    })
}

/// The graph of `a` with the values of the part parameters it reads, and
/// what its reference nodes read at the last update, filled in, ready to
/// run.
pub fn prepared(doc: &Document, a: &Artisan) -> kangal_artisan::Graph {
    prepared_with(doc, a, &|n| stored_inputs(a, n)).0
}

/// The graph of `a` within an update: its reference nodes read the part as
/// it is built so far (`built`, `body_of`).
pub fn ready_in(
    doc: &Document,
    built: &crate::build::Build,
    body_of: crate::wireframe::BodyOf,
    a: &Artisan,
) -> Ready {
    let (graph, inputs) = prepared_with(doc, a, &|n| {
        let r = match crate::artisan_part::reference_of(n) {
            Some(r) => crate::artisan_part::resolve(doc, built, body_of, &r),
            None => Err("no reference is chosen".into()),
        };
        r.unwrap_or_else(|e| vec![Value::Text(e)])
    });
    Ready { graph, inputs }
}

/// The graph of `a` with its part parameters and what `read` gives its
/// reference nodes filled in, and those reference values by node.
fn prepared_with(
    doc: &Document,
    a: &Artisan,
    read: &dyn Fn(&kangal_artisan::Node) -> Vec<Value>,
) -> (kangal_artisan::Graph, BTreeMap<NodeId, Vec<Value>>) {
    let mut graph = with_numbers(doc, a);
    let mut inputs = BTreeMap::new();
    for n in graph.nodes.iter_mut().filter(|n| n.ty == REFERENCE) {
        let values = read(n);
        inputs.insert(n.id, values.clone());
        n.constants.insert("value".into(), values);
    }
    (crate::artisan_cluster::expanded(graph), inputs)
}

/// The graph of `a` with the values of the part parameters it reads.
fn with_numbers(doc: &Document, a: &Artisan) -> kangal_artisan::Graph {
    let mut graph = a.graph.graph.clone();
    for n in graph.nodes.iter_mut().filter(|n| n.ty == PARAMETER) {
        let v = match parameter_of(n) {
            Some(r) => match doc.param_value(&r) {
                Some(_) if doc.follows_cost(&r) => {
                    Value::Text(crate::artisan_dimension::cost_refusal(doc, &r))
                }
                Some((_, kind)) if kind.is_words() => {
                    Value::Text(format!("{} is no number", doc.param_label(&r)))
                }
                Some((v, _)) => Value::Number(v),
                None => Value::Text(format!(
                    "the parameter {} is not in the part",
                    doc.param_label(&r)
                )),
            },
            None => Value::Text("no parameter is chosen".into()),
        };
        n.constants.insert("value".into(), vec![v]);
    }
    for n in graph.nodes.iter_mut().filter(|n| n.ty == DIMENSION) {
        if !crate::artisan_dimension::drives(&a.graph.graph, n) {
            crate::artisan_dimension::fill(doc, n);
        }
    }
    graph
}

/// Adds a warning to the state of `node`.
fn warn(states: &mut [(NodeId, NodeState)], node: NodeId, text: String) {
    match states.iter_mut().find(|s| s.0 == node).map(|s| &mut s.1) {
        Some(NodeState::Warning(all)) => all.push(text),
        Some(state @ NodeState::Ok) => *state = NodeState::Warning(vec![text]),
        _ => {}
    }
}

/// What the run `ev` of `graph` (the graph of `a`, the feature `me`, made
/// ready to run) publishes; `inputs` are what its reference nodes were
/// given.
fn results(
    doc: &Document,
    me: FeatureId,
    a: &Artisan,
    graph: &kangal_artisan::Graph,
    ev: &kangal_artisan::Evaluation,
    inputs: BTreeMap<NodeId, Vec<Value>>,
) -> Results {
    let mut out = Results {
        states: ev
            .nodes
            .iter()
            .map(|(id, r)| (*id, r.state.clone()))
            .collect(),
        inputs,
        ..Results::default()
    };
    // A stopped run publishes nothing: its stale nodes may still hold what
    // an earlier run gave (review, cancellation).
    if ev.cancelled {
        out.error = Some(if crate::progress::cancelled() {
            INTERRUPTED.to_owned()
        } else {
            format!(
                "the graph took longer than {} s and was stopped",
                BUDGET.with(Cell::get) / 1000.0
            )
        });
        return out;
    }
    out.bought = crate::item::bought::bought(graph, ev);
    match crate::artisan_dimension::writes(doc, me, &a.graph.graph, ev) {
        Ok(w) => out.writes = w,
        Err((_, e)) => out.error = Some(e),
    }
    for (id, r) in &ev.nodes {
        for (port, tree) in &r.data.outputs {
            let shapes: Vec<&kangal_artisan::Geometry> =
                tree.values().filter_map(Value::geometry).collect();
            if shapes.is_empty() {
                continue;
            }
            let bounds = shapes
                .iter()
                .filter_map(|g| g.bounds())
                .reduce(|(a0, a1), (b0, b1)| (a0.min(b0), a1.max(b1)));
            out.previews.push(Preview {
                node: *id,
                port: port.clone(),
                items: shapes.len(),
                summaries: shapes
                    .iter()
                    .take(PREVIEW_LINES)
                    .map(|g| g.summary())
                    .collect(),
                bounds,
            });
        }
    }
    for n in graph.nodes.iter().filter(|n| n.ty == OUTPUT) {
        let Some(r) = ev.nodes.get(&n.id) else {
            continue;
        };
        if let NodeState::Error(e) = &r.state {
            out.error
                .get_or_insert(format!("output to part (node {}): {e}", n.id));
            continue;
        }
        let values: Vec<Value> = r
            .output("geometry")
            .map(|t| t.values().cloned().collect())
            .unwrap_or_default();
        out.geometry.push((n.id.0, values));
    }
    for (node, text) in crate::artisan_part::left_out(&out.geometry) {
        warn(&mut out.states, NodeId(node), text);
    }
    for n in graph.nodes.iter().filter(|n| n.ty == TEXTURE) {
        let Some(r) = ev.nodes.get(&n.id) else {
            continue;
        };
        if let NodeState::Error(e) = &r.state {
            out.error
                .get_or_insert(format!("texture to part (node {}): {e}", n.id));
            continue;
        }
        let list = |port| r.output(port).map(|t| t.values().cloned().collect());
        let values: Vec<Value> = list("texture").unwrap_or_default();
        let triangle = r
            .output("triangle")
            .and_then(|t| t.values().next().and_then(Value::as_number));
        out.texture.add(values, triangle.unwrap_or(0.0));
    }
    for o in &graph.outputs {
        let tree = match ev.published(graph, &o.name) {
            Ok(t) => t,
            Err(e) => {
                out.error.get_or_insert(e);
                continue;
            }
        };
        match o.kind {
            OutputKind::Number => {
                let values: Vec<f64> = tree.values().filter_map(Value::as_number).collect();
                // A value that is not finite never becomes a parameter: the
                // output fails (the engine fails such nodes already; this
                // holds whatever a node does).
                if values.iter().any(|v| !v.is_finite()) {
                    out.error
                        .get_or_insert(format!("output '{}': a value is not finite", o.name));
                    continue;
                }
                out.numbers
                    .extend(number_paths(&o.name, values.len()).into_iter().zip(values));
            }
            OutputKind::Point => {
                let points: Vec<DVec3> = tree
                    .values()
                    .filter_map(|v| match kangal_artisan::convert(v, ValueType::Point) {
                        Ok(Value::Point(p)) => Some(p),
                        _ => None,
                    })
                    .collect();
                if points.iter().any(|p| !p.is_finite()) {
                    out.error
                        .get_or_insert(format!("output '{}': a point is not finite", o.name));
                    continue;
                }
                out.points.push(PointOutput {
                    id: o.id,
                    name: o.name.clone(),
                    points,
                });
            }
        }
    }
    out
}

/// The published points of the Artisan feature `id`: as the update being
/// made evaluated it, else evaluated now; None when `id` is no Artisan
/// feature.
pub fn points_of(
    doc: &Document,
    built: Option<&crate::build::Build>,
    id: FeatureId,
) -> Option<Result<Vec<DVec3>, String>> {
    let Some(FeatureKind::Artisan(a)) = doc.feature(id).map(|f| &f.kind) else {
        return None;
    };
    let r = match built.and_then(|b| b.artisan.iter().find(|x| x.0 == id)) {
        Some((_, r)) => (**r).clone(),
        None if still_valid(doc, id, a) => (*a.results).clone(),
        None => evaluate(doc, id, a),
    };
    Some(match r.error {
        Some(e) => Err(e),
        None => Ok(r.all_points()),
    })
}
