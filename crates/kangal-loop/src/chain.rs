// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tasks of a round, one after the other (docs/design/design-loop.md,
//! "Chains"): each after those whose results go into it, and only when it is
//! not known already.

use crate::blocks;
use crate::order::first_part;
use crate::plan::Plan;
use crate::round::{give, Means};
use crate::run::Step;
use crate::task::{handed_over, Refusal, Task};
use crate::world::Setting;
use kangal_artisan::{exec, Graph, NodeId, Value};
use std::collections::BTreeMap;

/// The design cannot be made, and why.
pub(crate) type Made = Result<(), String>;

impl Plan<'_> {
    /// Computes the tasks of `graph` for the design of `settings` and hands
    /// each block what came out; `None` when cancelled. The error says why
    /// there is no such design.
    pub(crate) fn chain(
        &self,
        number: usize,
        graph: &mut Graph,
        settings: &[Setting],
        means: &mut Means,
    ) -> Option<Made> {
        let mut done: BTreeMap<NodeId, Task> = BTreeMap::new();
        means.chain.clear();
        for (at, id) in self.tasks.iter().enumerate() {
            let inputs = match self.inputs_of(graph, *id, means)? {
                Ok(inputs) => inputs,
                // A block before it failed, or a value does not fit.
                Err(why) => {
                    self.fail(graph, *id, &why);
                    continue;
                }
            };
            let Some(node) = graph.node(*id) else {
                continue;
            };
            let task = Task::of(node, inputs, settings, means.world);
            means.chain.push(task.key);
            if means.tasks.get(task.key).is_none() {
                (means.watch)(Step::Works {
                    number,
                    block: *id,
                    at,
                    of: self.tasks.len(),
                });
                self.bring_back(&task, &done, settings, means)?;
                let made = means.world.perform(settings, &task, means.cancel);
                if means.cancel.is_cancelled() {
                    return None;
                }
                means.tasks.add(task.key, made);
            }
            match means.tasks.get(task.key) {
                Some(Ok(outputs)) => {
                    let ports = self.outputs_of(graph, *id);
                    if let Some(node) = graph.node_mut(*id) {
                        handed_over(node, &ports, outputs);
                    }
                }
                Some(Err(Refusal::Design(why))) => {
                    let why = why.clone();
                    self.fail_all(graph, &why);
                    return Some(Err(why));
                }
                Some(Err(Refusal::Task(why))) => {
                    let why = why.clone();
                    self.fail(graph, *id, &why);
                }
                None => self.fail(graph, *id, "not computed"),
            }
            done.insert(*id, task);
        }
        Some(Ok(()))
    }

    fn outputs_of(&self, graph: &Graph, id: NodeId) -> Vec<&'static str> {
        let node = graph.node(id);
        let def = node.and_then(|n| self.blocks.registry().get(&n.ty));
        def.map_or_else(Vec::new, |d| d.outputs.iter().map(|p| p.name).collect())
    }

    fn fail(&self, graph: &mut Graph, id: NodeId, why: &str) {
        if let Some(node) = graph.node_mut(id) {
            give(node, blocks::FAILED, Value::Text(why.to_owned()));
        }
    }

    pub(crate) fn fail_all(&self, graph: &mut Graph, why: &str) {
        for id in &self.tasks {
            self.fail(graph, *id, why);
        }
    }

    /// What goes into the inputs of block `id`, whose feeders are run for
    /// it; `None` when cancelled.
    #[allow(clippy::type_complexity)]
    fn inputs_of(
        &self,
        graph: &Graph,
        id: NodeId,
        means: &mut Means,
    ) -> Option<Result<BTreeMap<String, Vec<Value>>, String>> {
        let registry = self.blocks.registry();
        let mut before = first_part(graph, &[id]);
        before.nodes.retain(|n| n.id != id);
        before.wires.retain(|w| w.to.node != id);
        let seen = means.executor.run(registry, &before, means.cancel);
        if seen.cancelled {
            return None;
        }
        let node = graph.node(id)?;
        let mut out = BTreeMap::new();
        for spec in registry.get(&node.ty).map_or(&[][..], |d| &d.inputs) {
            match exec::values_into(graph, &seen, node, spec) {
                Ok(values) if values.is_empty() => {}
                Ok(values) => {
                    out.insert(spec.name.to_owned(), values);
                }
                Err(why) => return Some(Err(why)),
            }
        }
        Some(Ok(out))
    }

    /// Computes again the tasks whose results go into `task` and which the
    /// world no longer keeps; `None` when cancelled. One that fails now is
    /// told by `task` itself, which has nothing to go on from.
    fn bring_back(
        &self,
        task: &Task,
        done: &BTreeMap<NodeId, Task>,
        settings: &[Setting],
        means: &mut Means,
    ) -> Option<()> {
        let lost: Vec<u64> = (task.handles())
            .filter(|h| !means.world.keeps(h))
            .map(|h| h.stamp)
            .collect();
        for key in lost {
            let Some(from) = done.values().find(|t| t.key == key) else {
                continue;
            };
            self.bring_back(from, done, settings, means)?;
            let made = means.world.perform(settings, from, means.cancel);
            if means.cancel.is_cancelled() {
                return None;
            }
            means.tasks.add(key, made);
        }
        Some(())
    }
}
