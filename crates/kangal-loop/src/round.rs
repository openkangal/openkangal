// SPDX-License-Identifier: AGPL-3.0-or-later
//! One round: the variables get their values, the design is computed, the
//! other blocks run (docs/design/design-loop.md, "A round").

use crate::blocks::{self, Role};
use crate::designs::{Designs, Known};
use crate::history::{Round, Trouble};
use crate::order::first_part;
use crate::plan::{Given, Plan};
use crate::run::Step;
use crate::stamps::dimension;
use crate::task::Tasks;
use crate::world::{Ask, Setting, World};
use kangal_artisan::{
    CancelToken, Evaluation, Executor, Graph, Node, NodeId, NodeState, PortRef, Tree, Value,
};

/// Longer lists are not kept with a round.
const MOST_KEPT: usize = 12;

/// What a round gave: what is kept of it, and what goes into the next one,
/// where the block at the other end gave something.
pub(crate) struct Done {
    pub round: Round,
    pub next: Vec<Option<Vec<Value>>>,
    pub seen: Evaluation,
}

/// What a round works with.
pub(crate) struct Means<'a> {
    pub executor: &'a mut Executor,
    pub world: &'a mut dyn World,
    pub designs: &'a mut Designs,
    pub tasks: &'a mut Tasks,
    /// The keys of the tasks of this round.
    pub chain: &'a mut Vec<u64>,
    pub watch: &'a mut dyn FnMut(Step),
    pub cancel: &'a CancelToken,
}

pub(crate) fn give(node: &mut Node, option: &str, value: Value) {
    node.options.insert(option.to_owned(), value);
}

impl Plan<'_> {
    /// The graph of round `number`, a graph without feedback: the values of
    /// the round before stand in its inputs.
    pub(crate) fn graph_of(&self, number: usize, given: &Given) -> Graph {
        let mut out = self.graph.graph().clone();
        for (f, values) in self.graph.feedback.iter().zip(&given.fed) {
            if let Some(n) = out.node_mut(f.to.node) {
                n.constants.insert(f.to.port.clone(), values.clone());
            }
        }
        for n in &mut out.nodes {
            match self.blocks.role(&n.ty) {
                Some(Role::Round) => {
                    let number = i64::try_from(number).unwrap_or(i64::MAX);
                    give(n, blocks::NUMBER, Value::Integer(number));
                }
                Some(Role::Variable) => {
                    let tried = given.tried.get(&n.id);
                    if let Some(now) = tried.or_else(|| self.now.get(&n.id)) {
                        give(n, blocks::NOW, Value::Number(*now));
                    }
                }
                Some(Role::Choice) => {
                    if let Some(name) = given.items.get(&n.id) {
                        let name = vec![Value::Text(name.clone())];
                        n.constants.insert(crate::choice::ITEM.to_owned(), name);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The design the variables describe, as `seen` has them; else the
    /// variables without a value.
    pub(crate) fn design(
        &self,
        graph: &Graph,
        seen: &Evaluation,
    ) -> Result<Vec<(NodeId, Setting)>, Vec<Trouble>> {
        let mut out: Vec<(NodeId, Setting)> = Vec::new();
        let mut troubles = Vec::new();
        for id in &self.variables {
            let of = graph.node(*id).map_or_else(String::new, dimension);
            let trouble = |why: &str| Trouble::new(Some(*id), why);
            match value_of(seen, *id) {
                _ if of.is_empty() => troubles.push(trouble("no dimension is chosen")),
                _ if out.iter().any(|(_, s)| s.of == of) => {
                    troubles.push(trouble("another block gives this dimension a value"));
                }
                Some(value) if !value.is_finite() => {
                    troubles.push(trouble("its value is no number"));
                }
                Some(value) => out.push((*id, Setting { of, value })),
                None => {}
            }
        }
        troubles.extend(roots(graph, seen));
        match troubles.is_empty() {
            true => Ok(out),
            false => Err(troubles),
        }
    }

    /// Round `number` with the values `given`; `None` when it was
    /// cancelled.
    pub(crate) fn round(&self, number: usize, given: &Given, means: &mut Means) -> Option<Done> {
        let mut graph = self.graph_of(number, given);
        let mut round = Round {
            fed: given.fed.clone(),
            ..Round::default()
        };
        let registry = self.blocks.registry();
        let first = first_part(&graph, &self.variables);
        let seen = means.executor.run(registry, &first, means.cancel);
        if seen.cancelled {
            return None;
        }
        match self.design(&first, &seen) {
            Ok(design) => {
                round.design = design.iter().map(|(id, s)| (*id, s.value)).collect();
                let settings: Vec<Setting> = design.into_iter().map(|d| d.1).collect();
                let mut made = self.computed(&settings, means)?;
                match &made {
                    Ok(()) => made = self.chain(number, &mut graph, &settings, means)?,
                    Err(why) => self.fail_all(&mut graph, why),
                }
                if let Err(why) = &made {
                    round.troubles.push(Trouble::new(None, why.as_str()));
                }
                self.hand_over(&mut graph, |ask| {
                    made.clone()?;
                    means.designs.answer(&settings, ask)
                });
            }
            Err(troubles) => {
                round.troubles = troubles;
                self.hand_over(&mut graph, |_| Err("there is no design".into()));
                self.fail_all(&mut graph, "there is no design");
            }
        }
        let seen = means.executor.run(registry, &graph, means.cancel);
        if seen.cancelled {
            return None;
        }
        // Without a design no result can be there: that is said once.
        let has_design = round.troubles.is_empty();
        for t in roots(&graph, &seen) {
            let asked = self.asks.iter().map(|(id, _)| id);
            let is_ask = asked.chain(&self.tasks).any(|id| t.node == Some(*id));
            if (has_design || !is_ask) && !round.troubles.contains(&t) {
                round.troubles.push(t);
            }
        }
        round.values = kept(&seen);
        let holds = self.repeat.map(|id| PortRef::new(id, "holds"));
        round.holds = holds.and_then(|p| match round.value(&p) {
            Some([Value::Bool(b)]) => Some(*b),
            _ => None,
        });
        let next = self.graph.feedback.iter().map(|f| {
            let is_ok = !matches!(seen.state(f.from.node), Some(NodeState::Error(_)) | None);
            let values = seen.output(&f.from).filter(|_| is_ok)?;
            let values: Vec<Value> = values.values().cloned().collect();
            // What is no number would go round for good.
            let is_lost = |v: &Value| matches!(v, Value::Number(n) if !n.is_finite());
            (!values.is_empty() && !values.iter().any(is_lost)).then_some(values)
        });
        Some(Done {
            next: next.collect(),
            round,
            seen,
        })
    }

    /// Computes what is not known yet of the design; `None` when cancelled.
    fn computed(&self, settings: &[Setting], means: &mut Means) -> Option<Result<(), String>> {
        let mut asks: Vec<Ask> = Vec::new();
        for (_, ask) in &self.asks {
            if !asks.contains(ask) {
                asks.push(ask.clone());
            }
        }
        if asks.is_empty() {
            return Some(Ok(()));
        }
        let open = match means.designs.known(settings, &asks) {
            Known::Not(why) => return Some(Err(why)),
            Known::Open(open) => open,
        };
        if open.is_empty() {
            return Some(Ok(()));
        }
        let made = means.world.compute(settings, &open, means.cancel);
        if means.cancel.is_cancelled() {
            return None;
        }
        let out = made.as_ref().map(|_| ()).map_err(String::clone);
        means.designs.add(settings, made);
        Some(out)
    }

    /// Hands each block that asks its answer, or why there is none.
    pub(crate) fn hand_over(
        &self,
        graph: &mut Graph,
        answer: impl Fn(&Ask) -> Result<Vec<Value>, String>,
    ) {
        for (id, ask) in &self.asks {
            let Some(node) = graph.node_mut(*id) else {
                continue;
            };
            match answer(ask) {
                Ok(values) => {
                    let count = i64::try_from(values.len()).unwrap_or(i64::MAX);
                    give(node, blocks::COUNT, Value::Integer(count));
                    for (i, v) in (0..).zip(values) {
                        give(node, &blocks::found(i), v);
                    }
                }
                Err(why) => give(node, blocks::FAILED, Value::Text(why)),
            }
        }
    }

    /// Why feedback wire `i` has nothing to carry.
    pub(crate) fn nothing_from(&self, i: usize, round: &Round) -> Trouble {
        let from = &self.graph.feedback[i].from;
        let leading = crate::order::leading_to(self.graph.graph(), &[from.node]);
        let mut own = round.troubles.iter();
        let found = own.find(|t| t.node.is_none_or(|n| leading.contains(&n)));
        found.cloned().unwrap_or_else(|| {
            let why = format!("'{}' gave nothing to hand back", from.port);
            Trouble::new(Some(from.node), why)
        })
    }
}

fn value_of(seen: &Evaluation, variable: NodeId) -> Option<f64> {
    let port = PortRef::new(variable, "value");
    seen.output(&port)?.values().next()?.as_number()
}

/// The blocks that failed by themselves, not because one before them did.
fn roots(graph: &Graph, seen: &Evaluation) -> Vec<Trouble> {
    let error = |id: NodeId| match seen.state(id) {
        Some(NodeState::Error(why)) => Some(why),
        _ => None,
    };
    let mut out = Vec::new();
    for n in &graph.nodes {
        let Some(why) = error(n.id) else { continue };
        let mut into = graph.wires.iter().filter(|w| w.to.node == n.id);
        if into.all(|w| error(w.from.node).is_none()) {
            out.push(Trouble::new(Some(n.id), why.as_str()));
        }
    }
    out
}

/// The short outputs of all blocks that a table can show.
fn kept(seen: &Evaluation) -> Vec<(PortRef, Vec<Value>)> {
    let is_plain = |v: &Value| {
        matches!(
            v,
            Value::Number(_) | Value::Integer(_) | Value::Bool(_) | Value::Text(_)
        )
    };
    let short = |t: &&Tree| (1..=MOST_KEPT).contains(&t.item_count()) && t.values().all(is_plain);
    let mut out = Vec::new();
    for (id, result) in &seen.nodes {
        for (port, tree) in &result.data.outputs {
            if let Some(tree) = Some(tree).filter(short) {
                out.push((PortRef::new(*id, port), tree.values().cloned().collect()));
            }
        }
    }
    out
}
