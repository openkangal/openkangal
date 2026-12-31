// SPDX-License-Identifier: AGPL-3.0-or-later
//! The executor (artisan-core.md §4).
//!
//! Nodes run in topological order (ties by id, so the order is the same in
//! every run). Each node's outputs are cached under a key made from its
//! type, options, flags, matching, constants and the content hashes of the
//! trees on its wires: a node whose upstream re-ran but gave the same data
//! hits the cache (early cutoff). The cache keeps the most recently used
//! entries up to [`Executor::capacity`].
//!
//! The data rule (documented in artisan-core.md §3):
//!
//! * By path (the default): the runs go over the sorted union of the input
//!   paths. An input with one branch gives it to every path; an input with
//!   several but not this path gives an empty branch.
//! * By order: the i-th branches pair up, an input with fewer branches
//!   repeating its last; the paths are those of the input with the most
//!   branches (the first such input).
//! * In a branch, item inputs pair up by the node's matching: longest
//!   (shorter lists repeat their last item), shortest, or cross (every
//!   combination, the first input changing slowest). An empty item input
//!   gives no runs in that branch.
//! * Item outputs of a branch's runs make one list at the branch's path.
//!   List outputs go to the path when the branch has one run, and to
//!   `{path;j}` for run j when it has more.
//! * A node with a tree input runs once with whole trees.
//!
//! Every run is bounded by [`Limits`]: a graph, tree or run count above a
//! limit is a node error that names the limit, never a hang, an exhausted
//! memory or a panic. An output holding a number that is not finite (NaN or
//! infinity) is a node error too, so such values never leave the graph.

use crate::graph::{Graph, Node, NodeId, PortRef};
use crate::hash::Fnv;
use crate::node::{Access, Call, Input, Matching, NodeDef, Output, PortSpec};
use crate::registry::Registry;
use crate::tree::{Path, Tree};
use crate::value::Value;
use crate::CancelToken;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The bounds of one evaluation (artisan-core.md §10). Each one turns into
/// a clear error instead of running out of memory or time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Nodes in a graph; a larger graph fails every node.
    pub max_nodes: usize,
    /// Wires in a graph; a larger graph fails every node.
    pub max_wires: usize,
    /// Values in one tree: an input after its flags, or an output.
    pub max_items: usize,
    /// Branches in one tree: an input after its flags, or an output.
    pub max_branches: usize,
    /// Runs of one node over all its branches (a cross reference is the
    /// product of its list lengths, computed without overflow).
    pub max_runs: u64,
    /// Values handed to one node over all its runs (a list input given to
    /// each run counts once per run).
    pub max_fed: u64,
    /// Values in all node outputs of one evaluation together.
    pub max_total_items: usize,
}

impl Limits {
    /// 10 000 nodes, 100 000 wires, 1 000 000 values and 100 000 branches
    /// per tree, 1 000 000 runs and 20 000 000 fed values per node, and
    /// 4 000 000 values per evaluation.
    pub const DEFAULT: Limits = Limits {
        max_nodes: 10_000,
        max_wires: 100_000,
        max_items: 1_000_000,
        max_branches: 100_000,
        max_runs: 1_000_000,
        max_fed: 20_000_000,
        max_total_items: 4_000_000,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DEFAULT
    }
}

/// Is every number in `v` finite?
pub fn is_finite(v: &Value) -> bool {
    let v3 = |p: &glam::DVec3| p.is_finite();
    match v {
        Value::Number(x) => x.is_finite(),
        Value::Point(p) | Value::Vector(p) => v3(p),
        Value::Plane(p) => v3(&p.origin) && v3(&p.x) && v3(&p.y),
        Value::Domain(d) => d.start.is_finite() && d.end.is_finite(),
        Value::Integer(_) | Value::Bool(_) | Value::Text(_) | Value::Handle(_) => true,
        Value::Geometry(g) => g.is_finite(),
    }
}

/// The error for a tree above the item or branch limit, if it is.
fn too_big(what: &str, t: &Tree, limits: &Limits) -> Option<String> {
    if t.branch_count() > limits.max_branches {
        return Some(format!(
            "{what} has {} branches, above the limit of {}",
            t.branch_count(),
            limits.max_branches
        ));
    }
    let items = t.item_count();
    (items > limits.max_items).then(|| {
        format!(
            "{what} has {items} values, above the limit of {}",
            limits.max_items
        )
    })
}

/// How a node's last run went.
#[derive(Clone, Debug, PartialEq)]
pub enum NodeState {
    Ok,
    /// It ran; these are worth knowing (a value that did not convert, a
    /// division by zero skipped, an input with no data).
    Warning(Vec<String>),
    /// It gave nothing.
    Error(String),
    /// The run was cancelled before this node finished: the outputs are
    /// those of the run before.
    Stale,
}

/// What a node computed: shared between the cache and the results.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Computed {
    pub outputs: BTreeMap<String, Tree>,
    /// The content hash of each output tree.
    pub hashes: BTreeMap<String, u64>,
    pub warnings: Vec<String>,
    pub error: Option<String>,
    /// How long the run that made it took, in milliseconds.
    pub millis: Option<f64>,
}

impl Computed {
    fn failed(text: String) -> Computed {
        Computed {
            error: Some(text),
            ..Computed::default()
        }
    }

    fn state(&self) -> NodeState {
        match (&self.error, self.warnings.is_empty()) {
            (Some(e), _) => NodeState::Error(e.clone()),
            (None, true) => NodeState::Ok,
            (None, false) => NodeState::Warning(self.warnings.clone()),
        }
    }
}

/// One node's result in an evaluation.
#[derive(Clone, Debug)]
pub struct NodeResult {
    pub state: NodeState,
    pub data: Arc<Computed>,
    /// The cache key it ran (or would have run) under.
    pub key: u64,
    /// Taken from the cache, not run.
    pub cached: bool,
    /// How long it ran, in milliseconds, when the executor has a clock.
    pub millis: Option<f64>,
}

impl NodeResult {
    pub fn output(&self, port: &str) -> Option<&Tree> {
        self.data.outputs.get(port)
    }
}

/// The result of one run of a graph.
#[derive(Clone, Debug, Default)]
pub struct Evaluation {
    pub nodes: BTreeMap<NodeId, NodeResult>,
    /// The run was cancelled: some nodes are [`NodeState::Stale`].
    pub cancelled: bool,
    /// Nodes that ran in this evaluation (not taken from the cache).
    pub runs: u64,
}

impl Evaluation {
    pub fn state(&self, id: NodeId) -> Option<&NodeState> {
        self.nodes.get(&id).map(|r| &r.state)
    }

    pub fn output(&self, port: &PortRef) -> Option<&Tree> {
        self.nodes.get(&port.node)?.output(&port.port)
    }

    /// The data of the published output `name`. An error when the output
    /// is not published or its node failed: the feature fails only then.
    pub fn published(&self, graph: &Graph, name: &str) -> Result<Tree, String> {
        let o = graph
            .output(name)
            .ok_or_else(|| format!("no output is named '{name}'"))?;
        let r = self
            .nodes
            .get(&o.from.node)
            .ok_or_else(|| format!("output '{name}': node {} is not there", o.from.node))?;
        if let NodeState::Error(e) = &r.state {
            let ty = graph.node(o.from.node).map_or("?", |n| n.ty.as_str());
            return Err(format!("output '{name}': node {} ({ty}): {e}", o.from.node));
        }
        let gone = || {
            let (node, port) = (o.from.node, &o.from.port);
            format!("output '{name}': node {node} no longer gives '{port}'")
        };
        match (r.output(&o.from.port), &r.state) {
            (Some(tree), _) => Ok(tree.clone()),
            (None, NodeState::Stale) => Ok(Tree::default()),
            (None, _) => Err(gone()),
        }
    }
}

/// Evaluates graphs, keeping a cache of node results between runs.
#[derive(Clone, Debug)]
pub struct Executor {
    cache: BTreeMap<u64, (Arc<Computed>, u64)>,
    tick: u64,
    last: BTreeMap<NodeId, Arc<Computed>>,
    /// How many node results the cache keeps.
    pub capacity: usize,
    /// Nodes run (not taken from the cache) since the executor was made.
    pub runs: u64,
    /// Milliseconds from some fixed moment, for node timings. None on
    /// targets without a clock, and in tests that compare results.
    pub clock: Option<fn() -> f64>,
    /// The bounds of each run.
    pub limits: Limits,
}

impl Default for Executor {
    fn default() -> Self {
        Executor::new(1024)
    }
}

/// The topological order of the graph's nodes (ties by id) and the nodes
/// left in cycles (only in a graph that was written by hand).
pub fn order(graph: &Graph) -> (Vec<NodeId>, BTreeSet<NodeId>) {
    let ids: BTreeSet<NodeId> = graph.nodes.iter().map(|n| n.id).collect();
    let mut indegree: BTreeMap<NodeId, usize> = ids.iter().map(|id| (*id, 0)).collect();
    let mut edges: BTreeMap<NodeId, BTreeSet<NodeId>> = BTreeMap::new();
    for w in &graph.wires {
        if ids.contains(&w.from.node)
            && ids.contains(&w.to.node)
            && edges.entry(w.from.node).or_default().insert(w.to.node)
        {
            *indegree.get_mut(&w.to.node).expect("known node") += 1;
        }
    }
    let mut ready: BTreeSet<NodeId> = indegree
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(id, _)| *id)
        .collect();
    let mut out = Vec::with_capacity(ids.len());
    while let Some(id) = ready.pop_first() {
        out.push(id);
        for to in edges.get(&id).into_iter().flatten() {
            let d = indegree.get_mut(to).expect("known node");
            *d -= 1;
            if *d == 0 {
                ready.insert(*to);
            }
        }
    }
    let done: BTreeSet<NodeId> = out.iter().copied().collect();
    let cyclic = ids.difference(&done).copied().collect();
    (out, cyclic)
}

/// The data on one input before flags and conversion.
enum Fed {
    /// Trees from wires (merged in wire order) and their content hashes.
    Wired(Tree),
    /// A constant typed in, or the port's default.
    Given(Tree),
    /// Nothing, and no default.
    Missing,
    /// An upstream node failed: what this node says, and a hash of the
    /// upstream's own error (both go into the cache key, so two different
    /// failures never share a cached result).
    Failed(String, u64),
}

impl Executor {
    pub fn new(capacity: usize) -> Executor {
        Executor {
            cache: BTreeMap::new(),
            tick: 0,
            last: BTreeMap::new(),
            capacity,
            runs: 0,
            clock: None,
            limits: Limits::DEFAULT,
        }
    }

    /// How many node results are cached.
    pub fn cached(&self) -> usize {
        self.cache.len()
    }

    /// Forgets every cached result.
    pub fn clear(&mut self) {
        self.cache.clear();
        self.last.clear();
    }

    /// Evaluates `graph`. Never panics on a bad graph: unknown types,
    /// cycles, unknown ports and values that do not convert become node
    /// states.
    pub fn run(&mut self, reg: &Registry, graph: &Graph, cancel: &CancelToken) -> Evaluation {
        let mut ev = Evaluation::default();
        if graph.nodes.len() > self.limits.max_nodes || graph.wires.len() > self.limits.max_wires {
            let text = format!(
                "the graph has {} nodes and {} wires, above the limit of {} nodes and {} wires",
                graph.nodes.len(),
                graph.wires.len(),
                self.limits.max_nodes,
                self.limits.max_wires
            );
            for n in &graph.nodes {
                let data = Arc::new(Computed::failed(text.clone()));
                self.put(&mut ev, n.id, data, 0, false, None);
            }
            return ev;
        }
        let (order, cyclic) = order(graph);
        // Values in the outputs so far (artisan-core.md §10).
        let mut total = 0usize;
        for id in order {
            let node = graph.node(id).expect("ordered node");
            if cancel.is_cancelled() {
                ev.cancelled = true;
                self.stale(&mut ev, id);
                continue;
            }
            let Some(def) = reg.of(node) else {
                let data = Arc::new(Computed::failed(format!(
                    "missing node: this program has no node type '{}'; the node keeps its data (one that \
                     begins with plugin_ comes with a plugin: Tools > Plugins)",
                    node.ty
                )));
                self.put(&mut ev, id, data, 0, false, None);
                continue;
            };
            let def = def.as_ref();
            let lost = lost_inputs(graph, node, def);
            let fed: Vec<Fed> = def
                .inputs
                .iter()
                .map(|spec| feed(graph, &ev, node, spec))
                .collect();
            let key = cache_key(def, node, &fed, &lost, graph, &ev);
            if let Some(hit) = self.cache.get_mut(&key) {
                self.tick += 1;
                hit.1 = self.tick;
                let data = hit.0.clone();
                let data = self.within_total(&mut total, data);
                self.put(&mut ev, id, data, key, true, None);
                continue;
            }
            let start = self.clock.map(|c| c());
            let computed = compute(def, node, fed, cancel, &self.limits);
            let millis = match (self.clock, start) {
                (Some(c), Some(s)) => Some(c() - s),
                _ => None,
            };
            let Some(mut computed) = computed else {
                ev.cancelled = true;
                self.stale(&mut ev, id);
                continue;
            };
            computed.millis = millis;
            computed.warnings.extend(lost);
            self.runs += 1;
            ev.runs += 1;
            let data = Arc::new(computed);
            self.remember(key, data.clone());
            let data = self.within_total(&mut total, data);
            self.put(&mut ev, id, data, key, false, millis);
        }
        for id in cyclic {
            let data = Arc::new(Computed::failed(
                "the node is in a cycle of wires and cannot run".into(),
            ));
            self.put(&mut ev, id, data, 0, false, None);
        }
        // What a cancelled node shows next time is what it had before.
        self.last = ev
            .nodes
            .iter()
            .map(|(id, r)| (*id, r.data.clone()))
            .collect();
        ev
    }

    /// The node's data, or an error when its values would take the
    /// evaluation above [`Limits::max_total_items`].
    fn within_total(&self, total: &mut usize, data: Arc<Computed>) -> Arc<Computed> {
        let items: usize = data.outputs.values().map(Tree::item_count).sum();
        match total.checked_add(items) {
            Some(t) if t <= self.limits.max_total_items => {
                *total = t;
                data
            }
            _ => Arc::new(Computed::failed(format!(
                "its {items} values take the graph above the limit of {} values in one run",
                self.limits.max_total_items
            ))),
        }
    }

    fn put(
        &self,
        ev: &mut Evaluation,
        id: NodeId,
        data: Arc<Computed>,
        key: u64,
        cached: bool,
        millis: Option<f64>,
    ) {
        ev.nodes.insert(
            id,
            NodeResult {
                state: data.state(),
                data,
                key,
                cached,
                millis,
            },
        );
    }

    fn stale(&self, ev: &mut Evaluation, id: NodeId) {
        let data = self.last.get(&id).cloned().unwrap_or_default();
        ev.nodes.insert(
            id,
            NodeResult {
                state: NodeState::Stale,
                data,
                key: 0,
                cached: false,
                millis: None,
            },
        );
    }

    fn remember(&mut self, key: u64, data: Arc<Computed>) {
        if self.capacity == 0 {
            return;
        }
        self.tick += 1;
        self.cache.insert(key, (data, self.tick));
        while self.cache.len() > self.capacity {
            let oldest = self
                .cache
                .iter()
                .min_by_key(|(_, (_, t))| *t)
                .map(|(k, _)| *k)
                .expect("not empty");
            self.cache.remove(&oldest);
        }
    }
}

/// The wires into `node.port`, in a fixed order (by source).
fn wires_into<'g>(graph: &'g Graph, node: NodeId, port: &str) -> Vec<&'g PortRef> {
    let mut v: Vec<&PortRef> = graph
        .wires
        .iter()
        .filter(|w| w.to.node == node && w.to.port == port)
        .map(|w| &w.from)
        .collect();
    v.sort();
    v
}

fn feed(graph: &Graph, ev: &Evaluation, node: &Node, spec: &PortSpec) -> Fed {
    let port = spec.name;
    let wires = wires_into(graph, node.id, port);
    if !wires.is_empty() {
        let mut t = Tree::new();
        for from in wires {
            let Some(r) = ev.nodes.get(&from.node) else {
                continue;
            };
            match &r.state {
                NodeState::Error(e) => {
                    let mut h = Fnv::new();
                    h.str(e);
                    return Fed::Failed(
                        format!("input '{port}': node {} failed", from.node),
                        h.finish(),
                    );
                }
                _ => {
                    if let Some(tree) = r.output(&from.port) {
                        t.merge(tree);
                    } else if r.state != NodeState::Stale {
                        let why = format!("node {} no longer gives '{}'", from.node, from.port);
                        let mut h = Fnv::new();
                        h.str(&why);
                        return Fed::Failed(format!("input '{port}': {why}"), h.finish());
                    }
                }
            }
        }
        return Fed::Wired(t);
    }
    if let Some(values) = node.constants.get(port).filter(|v| !v.is_empty()) {
        return Fed::Given(Tree::list(values.clone()));
    }
    match &spec.default {
        Some(v) => Fed::Given(Tree::item(v.clone())),
        None if spec.optional => Fed::Given(Tree::new()),
        None => Fed::Missing,
    }
}

/// The values that would go into input `spec` of `node`, whose feeders ran
/// in `ev`, as its block would get them: for a host that computes a block
/// itself. The error says which block before it failed.
pub fn values_into(
    graph: &Graph,
    ev: &Evaluation,
    node: &Node,
    spec: &PortSpec,
) -> Result<Vec<Value>, String> {
    let tree = match feed(graph, ev, node, spec) {
        Fed::Wired(t) | Fed::Given(t) => t,
        Fed::Missing => return Ok(Vec::new()),
        Fed::Failed(why, _) => return Err(why),
    };
    let flags = node.flags.get(spec.name);
    let tree = flags.map_or_else(|| tree.clone(), |f| f.apply(&tree));
    let own = |v: &Value| {
        spec.read(v)
            .map_err(|e| format!("input '{}': {e}", spec.name))
    };
    tree.values().map(own).collect()
}

/// The wires to inputs `node` no longer has, in words.
fn lost_inputs(graph: &Graph, node: &Node, def: &NodeDef) -> Vec<String> {
    let into = graph.wires.iter().filter(|w| w.to.node == node.id);
    let lost = into.filter(|w| def.input(&w.to.port).is_none());
    lost.map(|w| format!("a wire leads to '{}', which it no longer has", w.to.port))
        .collect()
}

fn cache_key(
    def: &NodeDef,
    node: &Node,
    fed: &[Fed],
    lost: &[String],
    graph: &Graph,
    ev: &Evaluation,
) -> u64 {
    let mut h = Fnv::new();
    h.str(&node.ty);
    for wire in lost {
        h.str(wire);
    }
    h.u64(node.options.len() as u64);
    for (k, v) in &node.options {
        h.str(k);
        v.hash(&mut h);
    }
    h.u64(node.flags.len() as u64);
    for (k, f) in &node.flags {
        h.str(k);
        h.u64(
            u64::from(f.graft)
                | u64::from(f.flatten) << 1
                | u64::from(f.simplify) << 2
                | u64::from(f.reverse) << 3,
        );
    }
    h.u64(match node.matching {
        Matching::Longest => 0,
        Matching::Shortest => 1,
        Matching::Cross => 2,
    });
    h.u64(u64::from(node.by_order));
    for (i, f) in fed.iter().enumerate() {
        h.u64(i as u64);
        match f {
            Fed::Wired(_) => {
                h.u64(1);
                // The content of the upstream outputs, not their keys: an
                // upstream that re-ran to the same data changes nothing.
                for from in wires_into(graph, node.id, def.inputs[i].name) {
                    h.u64(u64::from(from.node.0));
                    h.str(&from.port);
                    let hash = ev
                        .nodes
                        .get(&from.node)
                        .and_then(|r| r.data.hashes.get(&from.port))
                        .copied()
                        .unwrap_or(0);
                    h.u64(hash);
                }
            }
            Fed::Given(t) => {
                h.u64(2);
                t.hash(&mut h);
            }
            Fed::Missing => h.u64(3),
            Fed::Failed(text, source) => {
                h.u64(4);
                h.str(text);
                h.u64(*source);
            }
        }
    }
    h.finish()
}

/// How often long loops of the executor look at the cancel token.
const CANCEL_EVERY: usize = 4096;

/// Runs a node on its fed inputs. None when cancelled part way.
fn compute(
    def: &NodeDef,
    node: &Node,
    fed: Vec<Fed>,
    cancel: &CancelToken,
    limits: &Limits,
) -> Option<Computed> {
    let mut warnings = Vec::new();
    let mut trees = Vec::with_capacity(fed.len());
    let mut empty = false;
    for (spec, f) in def.inputs.iter().zip(fed) {
        let t = match f {
            Fed::Wired(t) | Fed::Given(t) => t,
            Fed::Missing => {
                warnings.push(format!("input '{}' has no data", spec.name));
                empty = true;
                Tree::new()
            }
            Fed::Failed(e, _) => return Some(Computed::failed(e)),
        };
        // Checked before and after the flags: a graft can make a branch
        // per value.
        let what = format!("input '{}'", spec.name);
        if let Some(e) = too_big(&what, &t, limits) {
            return Some(Computed::failed(e));
        }
        let t = match node.flags.get(spec.name) {
            Some(flags) => flags.apply(&t),
            None => t,
        };
        if let Some(e) = too_big(&what, &t, limits) {
            return Some(Computed::failed(e));
        }
        // Convert to the port's type; a value that does not is left out.
        let mut converted = Tree::new();
        let mut seen = 0usize;
        for (p, values) in t.branches() {
            converted.touch(p.clone());
            for v in values {
                seen += 1;
                if seen % CANCEL_EVERY == 0 && cancel.is_cancelled() {
                    return None;
                }
                match spec.read(v) {
                    Ok(v) => converted.append(p.clone(), [v]),
                    Err(e) => {
                        let text = format!("input '{}': {e}", spec.name);
                        if !warnings.contains(&text) {
                            warnings.push(text);
                        }
                    }
                }
            }
        }
        trees.push(converted);
    }
    let mut out = Computed {
        warnings,
        ..Computed::default()
    };
    if empty {
        return Some(finish(def, out));
    }
    let mut sink = Sink::new(def.outputs.len(), limits);
    // A node without inputs runs once, as one that takes whole trees.
    if def.takes_trees() || def.inputs.is_empty() {
        let inputs = def
            .inputs
            .iter()
            .zip(&trees)
            .map(|(spec, t)| match spec.access {
                Access::Tree => Input::Tree(t.clone()),
                Access::List => Input::List(t.nth(0).map(|(_, v)| v.clone()).unwrap_or_default()),
                Access::Item => match t.values().next() {
                    Some(v) => Input::Item(v.clone()),
                    None => Input::List(Vec::new()),
                },
            })
            .collect();
        if let Err(e) = sink.call(
            def,
            node,
            inputs,
            &mut out.warnings,
            cancel,
            &Path::new(&[0]),
            None,
        ) {
            return Some(finish(def, Computed::failed(e)));
        }
        if cancel.is_cancelled() {
            return None;
        }
        out.outputs = name(def, sink.outputs);
        return Some(finish(def, out));
    }
    // An optional input nothing goes into does not hold the node up: it
    // gets an empty list.
    let left_out = |i: usize| def.inputs[i].optional && trees[i].item_count() == 0;
    let items: Vec<usize> = def
        .inputs
        .iter()
        .enumerate()
        .filter(|(i, s)| s.access == Access::Item && !left_out(*i))
        .map(|(i, _)| i)
        .collect();
    // Runs and values handed over so far, over all branches.
    let (mut all_runs, mut all_fed) = (0u64, 0u64);
    for (path, branches) in pair_branches(&trees, node.by_order) {
        if cancel.is_cancelled() {
            return None;
        }
        let lens: Vec<usize> = items.iter().map(|i| branches[*i].len()).collect();
        if lens.contains(&0) {
            continue;
        }
        let runs: Option<u64> = match node.matching {
            _ if lens.is_empty() => Some(1),
            Matching::Longest => lens.iter().max().map(|n| *n as u64),
            Matching::Shortest => lens.iter().min().map(|n| *n as u64),
            Matching::Cross => lens
                .iter()
                .try_fold(1u64, |acc, n| acc.checked_mul(*n as u64)),
        };
        let runs = match runs.and_then(|r| all_runs.checked_add(r).map(|t| (r, t))) {
            Some((r, t)) if t <= limits.max_runs => {
                all_runs = t;
                r
            }
            _ => {
                return Some(finish(
                    def,
                    Computed::failed(format!(
                        "the item lists {lens:?} at {path} need more runs than the limit of {}",
                        limits.max_runs
                    )),
                ))
            }
        };
        // The list inputs are handed to every run.
        let per_run: u64 = def
            .inputs
            .iter()
            .enumerate()
            .map(|(i, s)| match s.access {
                Access::Item => 1,
                _ => branches[i].len() as u64,
            })
            .sum();
        match per_run
            .checked_mul(runs)
            .and_then(|f| all_fed.checked_add(f))
        {
            Some(t) if t <= limits.max_fed => all_fed = t,
            _ => {
                return Some(finish(
                    def,
                    Computed::failed(format!(
                        "{runs} runs of {per_run} values each at {path} are above the limit of {} values handed to a node",
                        limits.max_fed
                    )),
                ))
            }
        }
        for j in 0..runs as usize {
            if cancel.is_cancelled() {
                return None;
            }
            // The item index of each item input in run j.
            let mut pick = vec![0usize; def.inputs.len()];
            match node.matching {
                Matching::Cross => {
                    let mut rest = j;
                    for (k, i) in items.iter().enumerate().rev() {
                        pick[*i] = rest % lens[k];
                        rest /= lens[k];
                    }
                }
                _ => {
                    for (k, i) in items.iter().enumerate() {
                        pick[*i] = j.min(lens[k] - 1);
                    }
                }
            }
            let inputs = def
                .inputs
                .iter()
                .enumerate()
                .map(|(i, spec)| match spec.access {
                    Access::Item if left_out(i) => Input::List(Vec::new()),
                    Access::Item => Input::Item(branches[i][pick[i]].clone()),
                    _ => Input::List(branches[i].to_vec()),
                })
                .collect();
            // Runs stay below `max_runs`, which fits a path index.
            let sub = (runs > 1).then_some(j as u32);
            if let Err(e) = sink.call(def, node, inputs, &mut out.warnings, cancel, &path, sub) {
                return Some(finish(def, Computed::failed(e)));
            }
        }
    }
    if cancel.is_cancelled() {
        return None;
    }
    out.outputs = name(def, sink.outputs);
    Some(finish(def, out))
}

/// The output trees of a node as its runs fill them, held within the
/// limits and free of numbers that are not finite.
struct Sink<'l> {
    outputs: Vec<Tree>,
    /// Values in each output so far.
    items: Vec<usize>,
    limits: &'l Limits,
}

impl<'l> Sink<'l> {
    fn new(n: usize, limits: &'l Limits) -> Self {
        Sink {
            outputs: vec![Tree::new(); n],
            items: vec![0; n],
            limits,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn call(
        &mut self,
        def: &NodeDef,
        node: &Node,
        inputs: Vec<Input>,
        warnings: &mut Vec<String>,
        cancel: &CancelToken,
        path: &Path,
        sub: Option<u32>,
    ) -> Result<(), String> {
        let mut c = Call::new(def, inputs, &node.options, warnings, cancel);
        (def.run)(&mut c)?;
        for (o, got) in c.into_outputs().into_iter().enumerate() {
            let port = def.outputs.get(o).map_or("?", |p| p.name);
            let added = match got {
                Output::None => 0,
                Output::Item(v) => {
                    all_finite(port, path, std::iter::once(&v))?;
                    self.outputs[o].append(path.clone(), [v]);
                    1
                }
                Output::List(v) => {
                    all_finite(port, path, v.iter())?;
                    let n = v.len();
                    let p = sub.map_or_else(|| path.clone(), |j| path.with(j));
                    self.outputs[o].append(p, v);
                    n
                }
                Output::Tree(t) => {
                    all_finite(port, path, t.values())?;
                    let n = t.item_count();
                    self.outputs[o].merge(&t);
                    n
                }
            };
            self.items[o] = self.items[o].saturating_add(added);
            if self.items[o] > self.limits.max_items {
                return Err(format!(
                    "output '{port}' has more than {} values, the limit of one tree",
                    self.limits.max_items
                ));
            }
            if self.outputs[o].branch_count() > self.limits.max_branches {
                return Err(format!(
                    "output '{port}' has more than {} branches, the limit of one tree",
                    self.limits.max_branches
                ));
            }
        }
        Ok(())
    }
}

/// An error naming the first value that holds a number that is not finite.
fn all_finite<'v>(
    port: &str,
    path: &Path,
    mut values: impl Iterator<Item = &'v Value>,
) -> Result<(), String> {
    match values.position(|v| !is_finite(v)) {
        Some(k) => Err(format!(
            "output '{port}' got a value that is not a finite number (item {k} at {path}); \
             check the inputs for overflow or an undefined result"
        )),
        None => Ok(()),
    }
}

fn name(def: &NodeDef, outputs: Vec<Tree>) -> BTreeMap<String, Tree> {
    def.outputs
        .iter()
        .zip(outputs)
        .map(|(s, t)| (s.name.to_owned(), t))
        .collect()
}

fn finish(def: &NodeDef, mut c: Computed) -> Computed {
    for spec in &def.outputs {
        c.outputs.entry(spec.name.to_owned()).or_default();
    }
    c.hashes = c
        .outputs
        .iter()
        .map(|(k, t)| {
            let mut h = Fnv::new();
            t.hash(&mut h);
            (k.clone(), h.finish())
        })
        .collect();
    c
}

/// The branches each run of a node sees: (path, one branch per input),
/// borrowed from the inputs.
///
/// By path, the runs go over the union of the paths of the inputs with
/// more than one branch; an input with exactly one branch is broadcast to
/// every path without adding its own path. Only when no input has more than
/// one branch do the single-branch paths make the union.
fn pair_branches(trees: &[Tree], by_order: bool) -> Vec<(Path, Vec<&[Value]>)> {
    if trees.is_empty() {
        return vec![(Path::new(&[0]), Vec::new())];
    }
    if by_order {
        let most = trees.iter().map(Tree::branch_count).max().unwrap_or(0);
        let Some(lead) = trees.iter().find(|t| t.branch_count() == most) else {
            return Vec::new();
        };
        return (0..most)
            .map(|i| {
                let path = lead.nth(i).expect("in range").0.clone();
                let branches = trees
                    .iter()
                    .map(|t| match t.branch_count() {
                        0 => &[][..],
                        n => t.nth(i.min(n - 1)).expect("in range").1.as_slice(),
                    })
                    .collect();
                (path, branches)
            })
            .collect();
    }
    let many = trees.iter().any(|t| t.branch_count() > 1);
    let paths: BTreeSet<&Path> = trees
        .iter()
        .filter(|t| !many || t.branch_count() > 1)
        .flat_map(Tree::paths)
        .collect();
    paths
        .into_iter()
        .map(|p| {
            let branches = trees
                .iter()
                .map(|t| match t.branch(p) {
                    Some(b) => b.as_slice(),
                    None if t.branch_count() == 1 => t.nth(0).expect("one").1.as_slice(),
                    None => &[][..],
                })
                .collect();
            (p.clone(), branches)
        })
        .collect()
}
