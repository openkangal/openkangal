// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a search may change: the variables with a range or a list and no
//! value of their own, and the choices left to it.

use crate::blocks::{Blocks, Role};
use crate::choice::{allowed, is_searched, ALL, ITEM};
use crate::graph::DesignGraph;
use crate::history::Round;
use crate::order::first_part;
use crate::plan::{number, refused, Given, Plan};
use crate::stamps::is_given;
use kangal_artisan::{CancelToken, Executor, GraphError, Node, NodeId, NodeState, PortRef, Value};
use kangal_optimize::Variable;

#[derive(Clone, Debug)]
enum Among {
    /// Between two ends.
    Range(Variable),
    /// One of these values, which have an order but nothing between them.
    Values(Vec<f64>),
    /// One of these names.
    Names(Vec<String>),
}

/// Something a search may change.
#[derive(Clone, Debug)]
pub(crate) struct Open {
    node: NodeId,
    among: Among,
}

impl Open {
    pub(crate) fn variable(&self) -> Variable {
        let name = match self.among {
            Among::Names(_) => format!("choice {}", self.node),
            _ => format!("variable {}", self.node),
        };
        match &self.among {
            Among::Range(v) => v.clone(),
            Among::Values(all) => Variable::of_choices(name, all.len()),
            Among::Names(all) => Variable::of_choices(name, all.len()),
        }
    }

    /// Is it a name of a list?
    pub(crate) fn is_choice(&self) -> bool {
        matches!(self.among, Among::Names(_))
    }

    /// What its slopes are along, with the width of the range; none: it is a
    /// choice.
    pub(crate) fn followed(&self) -> Option<(NodeId, f64)> {
        match &self.among {
            Among::Range(v) => Some((self.node, v.high - v.low)),
            Among::Values(_) | Among::Names(_) => None,
        }
    }

    /// Where the search begins: at the model's value, at the best that fits.
    pub(crate) fn start(&self, plan: &Plan) -> Option<f64> {
        let now = || plan.now.get(&self.node).copied();
        match &self.among {
            Among::Range(_) => now(),
            Among::Values(all) => {
                let own = crate::choice::nearest(now()?, all)?;
                all.iter().position(|v| *v == own).map(|i| i as f64)
            }
            Among::Names(_) => Some(0.0),
        }
    }

    /// Hands `at`, a value of the search, to the next round.
    pub(crate) fn give(&self, at: f64, given: &mut Given) {
        match &self.among {
            Among::Range(_) => {
                given.tried.insert(self.node, at);
            }
            Among::Values(all) => {
                let own = all.get(at as usize).copied();
                given.tried.extend(own.map(|v| (self.node, v)));
            }
            Among::Names(all) => {
                let own = all.get(at as usize).cloned();
                given.items.extend(own.map(|name| (self.node, name)));
            }
        }
    }

    /// Where it was in `round`, for the search; none: it had no value.
    pub(crate) fn tried(&self, round: &Round) -> Option<f64> {
        let value = || round.design.iter().find(|d| d.0 == self.node).map(|d| d.1);
        let place = |i: usize| i as f64;
        match &self.among {
            Among::Range(_) => value(),
            Among::Values(all) => {
                let v = value()?;
                all.iter().position(|own| *own == v).map(place)
            }
            Among::Names(all) => match round.value(&PortRef::new(self.node, ITEM))? {
                [Value::Text(t)] => all.iter().position(|own| own == t).map(place),
                _ => None,
            },
        }
    }
}

/// What variable `node` may be; none: anything.
fn among(node: &Node) -> Result<Option<Among>, String> {
    let list = node.options.get("values").map_or(Ok(Vec::new()), allowed)?;
    if !list.is_empty() {
        return Ok(Some(Among::Values(list)));
    }
    let end = |name: &str| node.options.get(name)?.as_number();
    let (Some(low), Some(high)) = (end("low"), end("high")) else {
        return Ok(None);
    };
    let variable = Variable::new(format!("variable {}", node.id), low, high);
    let step = number(Some(node), "step", 0.0);
    Ok(Some(Among::Range(match step > 0.0 {
        true => variable.stepped(step),
        false => variable,
    })))
}

/// The names each of `searched` may choose from. What an item must keep may
/// come from other blocks, so these are asked before the first design.
fn names(plan: &Plan, searched: &[NodeId]) -> Result<Vec<Open>, GraphError> {
    let graph = plan.graph_of(1, &Given::default());
    let part = first_part(&graph, searched);
    let mut executor = Executor::default();
    let seen = executor.run(plan.blocks.registry(), &part, &CancelToken::new());
    let mut out = Vec::new();
    for node in searched {
        if let Some(NodeState::Error(why)) = seen.state(*node) {
            return refused(format!("choice {node}: {why}"));
        }
        let all = seen.output(&PortRef::new(*node, ALL));
        let all: Vec<String> =
            all.map_or_else(Vec::new, |t| t.values().map(Value::to_string).collect());
        if all.is_empty() {
            return refused(format!("choice {node}: nothing fits"));
        }
        out.push(Open {
            node: *node,
            among: Among::Names(all),
        });
    }
    Ok(out)
}

/// All a search may change.
pub(crate) fn open(plan: &Plan) -> Result<Vec<Open>, GraphError> {
    let graph = plan.graph.graph();
    let mut out = Vec::new();
    for node in plan.variables.iter().filter_map(|id| graph.node(*id)) {
        if is_given(plan.graph, node) {
            continue;
        }
        let own = among(node).or_else(|why| refused(format!("variable {}: {why}", node.id)))?;
        out.extend(own.map(|among| Open {
            node: node.id,
            among,
        }));
    }
    let searched: Vec<NodeId> = left_open(plan.graph, plan.blocks).collect();
    if !searched.is_empty() {
        out.extend(names(plan, &searched)?);
    }
    Ok(out)
}

/// The blocks that choose a name and leave the choice to a search.
fn left_open<'a>(graph: &'a DesignGraph, blocks: &'a Blocks) -> impl Iterator<Item = NodeId> + 'a {
    let all = graph.with_role(blocks, Role::Choice);
    all.filter(move |n| is_searched(n) && !has_item(graph, n))
        .map(|n| n.id)
}

/// The blocks whose values or names Goal Search chooses, as far as the
/// blocks alone tell it: what fits a need is known only when it runs.
pub fn searched(graph: &DesignGraph, blocks: &Blocks) -> Vec<NodeId> {
    let variables = graph.with_role(blocks, Role::Variable);
    // One whose list cannot be read is still meant to be searched.
    let is_open = |n: &&Node| !is_given(graph, n) && among(n).map_or(true, |a| a.is_some());
    let mut out: Vec<NodeId> = variables.filter(is_open).map(|n| n.id).collect();
    out.extend(left_open(graph, blocks));
    out
}

/// The fewest designs Goal Search can be allowed for what it is to change;
/// none: there is no such block, or nothing to change.
pub fn least_designs(graph: &DesignGraph, blocks: &Blocks) -> Option<usize> {
    graph.with_role(blocks, Role::Search).next()?;
    let count = searched(graph, blocks).len();
    let mut searches = graph.with_role(blocks, Role::Search);
    // Along the slopes one design and one step are a beginning.
    let by_steps = |n: &Node| n.options.get(crate::goal::STEPS) == Some(&Value::Bool(true));
    let least = match searches.any(by_steps) {
        true => 2,
        false => kangal_optimize::least_points(count),
    };
    (count > 0).then_some(least)
}

/// Does something else already choose for `node`?
fn has_item(graph: &DesignGraph, node: &Node) -> bool {
    let to = PortRef::new(node.id, ITEM);
    let is_some = |v: &Value| !v.to_string().trim().is_empty();
    let typed = node.constants.get(ITEM);
    typed.is_some_and(|all| all.iter().any(is_some))
        || graph.graph().wires.iter().any(|w| w.to == to)
        || graph.feedback_into(&to).is_some()
}
