// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the goals and limits of a search change with its variables, at a
//! design that is computed (docs/design/design-loop.md, "Slopes"). The world
//! says it of its answers; through the blocks between them and the goals it
//! is found by running these a little to both sides, which computes no
//! design.

use crate::blocks::VARIABLE_RANGE;
use crate::designs::Designs;
use crate::order::{first_part, leading_to};
use crate::plan::{Given, Plan};
use crate::round::give;
use crate::world::{Ask, Setting, World};
use kangal_artisan::{CancelToken, Executor, Graph, NodeId, PortRef, Value};
use serde::{Deserialize, Serialize};

/// What a round says of the changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoundSlopes {
    /// Of a goal or limit, for 1 more of each variable.
    pub of: Vec<(PortRef, Vec<(NodeId, f64)>)>,
    /// The blocks whose results cannot be followed, and why.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<(NodeId, String)>,
}

impl RoundSlopes {
    pub fn is_empty(&self) -> bool {
        self.of.is_empty() && self.missing.is_empty()
    }

    /// Of `port`, in the order of `variables`.
    pub(crate) fn along(&self, port: &PortRef, variables: &[NodeId]) -> Option<Vec<f64>> {
        let own = &self.of.iter().find(|(p, _)| p == port)?.1;
        let of = |id: &NodeId| own.iter().find(|(v, _)| v == id).map(|(_, s)| *s);
        variables.iter().map(of).collect()
    }
}

/// What a search wants to know of each round.
pub(crate) struct Followed<'a> {
    /// Its goals and limits.
    pub of: &'a [PortRef],
    /// The variables it changes, with the width of their ranges.
    pub by: Vec<(NodeId, f64)>,
}

/// The part of a range the blocks are run to each side.
const STEP: f64 = 1e-4;

/// The designs to both sides of the one that is computed, for one variable.
struct Sides {
    variable: NodeId,
    /// How far each side is.
    step: f64,
    given: [Given; 2],
    settings: [Vec<Setting>; 2],
}

/// The answers of the world, with their changes for 1 more of each dimension.
struct Answered {
    ask: Ask,
    value: f64,
    slopes: Result<Vec<f64>, String>,
}

/// Takes the steps out of all variables and the range out of `free`: at its end
/// there would be only one side.
fn loosen(graph: &mut Graph, variables: &[NodeId], free: NodeId) {
    for id in variables {
        let Some(node) = graph.node_mut(*id) else {
            continue;
        };
        let [low, high, step] = VARIABLE_RANGE;
        give(node, step, Value::Number(0.0));
        if *id == free {
            give(node, low, Value::Text(String::new()));
            give(node, high, Value::Text(String::new()));
        }
    }
}

/// The number an answer is, when it is one.
fn single(values: &[Value]) -> Result<f64, String> {
    match values {
        [one] => one.as_number().ok_or_else(|| "it is no number".into()),
        many => Err(format!("it is a list of {} values", many.len())),
    }
}

impl Plan<'_> {
    /// How `wanted` changes at the design of round `number`, which is in
    /// `designs`; `None` when it was cancelled.
    pub(crate) fn slopes(
        &self,
        number: usize,
        given: &Given,
        wanted: &Followed,
        world: &mut dyn World,
        designs: &mut Designs,
        cancel: &CancelToken,
    ) -> Option<RoundSlopes> {
        let mut executor = Executor::default();
        let mut out = RoundSlopes::default();
        let settings = |graph: Graph, executor: &mut Executor| {
            let first = first_part(&graph, &self.variables);
            let seen = executor.run(self.blocks.registry(), &first, cancel);
            let design = self.design(&first, &seen).ok()?;
            Some(design.into_iter().map(|d| d.1).collect::<Vec<Setting>>())
        };
        let Some(here) = settings(self.graph_of(number, given), &mut executor) else {
            return (!cancel.is_cancelled()).then_some(out);
        };
        let mut sides = Vec::new();
        for (variable, width) in &wanted.by {
            let Some(now) = given.tried.get(variable) else {
                continue;
            };
            let step = STEP * width;
            let given = [step, -step].map(|h| {
                let mut own = given.clone();
                own.tried.insert(*variable, now + h);
                own
            });
            let made = given.each_ref().map(|g| {
                let mut graph = self.graph_of(number, g);
                loosen(&mut graph, &self.variables, *variable);
                settings(graph, &mut executor)
            });
            if let [Some(a), Some(b)] = made {
                if [&a, &b].iter().any(|s| s.len() != here.len()) {
                    continue;
                }
                sides.push(Sides {
                    variable: *variable,
                    step,
                    given,
                    settings: [a, b],
                });
            }
        }
        if cancel.is_cancelled() {
            return None;
        }
        // Dimensions no variable of the search moves need not be followed.
        let is_moved = |n: &usize| {
            let mut all = sides.iter().flat_map(|s| &s.settings);
            all.any(|s| s[*n].value != here[*n].value)
        };
        let moved: Vec<usize> = (0..here.len()).filter(is_moved).collect();
        let by: Vec<String> = moved.iter().map(|n| here[*n].of.clone()).collect();
        let answered = self.answered(&here, &by, wanted, world, designs, cancel);
        if cancel.is_cancelled() {
            return None;
        }
        let of = |ask: &Ask| answered.iter().find(|a| a.ask == *ask);
        for (id, ask) in &self.asks {
            if let Some(Err(why)) = of(ask).map(|a| &a.slopes) {
                out.missing.push((*id, why.clone()));
            }
        }
        let graph = self.graph.graph();
        let is_followed = |port: &&PortRef| {
            let leading = leading_to(graph, &[port.node]);
            let mut own = self.asks.iter().filter(|(id, _)| leading.contains(id));
            own.all(|(_, ask)| of(ask).is_some_and(|a| a.slopes.is_ok()))
        };
        let ports: Vec<&PortRef> = wanted.of.iter().filter(is_followed).collect();
        let mut slopes: Vec<Vec<(NodeId, f64)>> = vec![Vec::new(); ports.len()];
        for s in &sides {
            let mut seen = Vec::new();
            for (given, there) in s.given.iter().zip(&s.settings) {
                let mut graph = self.graph_of(number, given);
                loosen(&mut graph, &self.variables, s.variable);
                self.hand_over(&mut graph, |ask| {
                    match of(ask).filter(|a| a.slopes.is_ok()) {
                        Some(a) => {
                            let way = moved.iter().map(|n| there[*n].value - here[*n].value);
                            let by = a.slopes.iter().flatten().zip(way);
                            let change: f64 = by.map(|(s, w)| s * w).sum();
                            Ok(vec![Value::Number(a.value + change)])
                        }
                        None => designs.answer(&here, ask),
                    }
                });
                seen.push(executor.run(self.blocks.registry(), &graph, cancel));
            }
            if cancel.is_cancelled() {
                return None;
            }
            for (port, own) in ports.iter().zip(&mut slopes) {
                let value = |side: usize| {
                    let tree = seen[side].output(port)?;
                    let values: Vec<Value> = tree.values().cloned().collect();
                    single(&values).ok()
                };
                let both = value(0).zip(value(1));
                let slope = both.map(|(a, b)| (a - b) / (2.0 * s.step));
                own.extend(slope.filter(|v| v.is_finite()).map(|v| (s.variable, v)));
            }
        }
        // One that lacks a variable is none.
        let whole = ports.into_iter().zip(slopes);
        let whole = whole.filter(|(_, s)| s.len() == wanted.by.len());
        out.of = whole.map(|(p, s)| (p.clone(), s)).collect();
        Some(out)
    }

    /// The answers that lead to what is wanted, with their changes along the
    /// dimensions `by`.
    fn answered(
        &self,
        here: &[Setting],
        by: &[String],
        wanted: &Followed,
        world: &mut dyn World,
        designs: &mut Designs,
        cancel: &CancelToken,
    ) -> Vec<Answered> {
        let ends: Vec<NodeId> = wanted.of.iter().map(|p| p.node).collect();
        let leading = leading_to(self.graph.graph(), &ends);
        let mut values: Vec<(Ask, Result<f64, String>)> = Vec::new();
        for (_, ask) in self.asks.iter().filter(|(id, _)| leading.contains(id)) {
            if values.iter().any(|(own, _)| own == ask) {
                continue;
            }
            if let Ok(found) = designs.answer(here, ask) {
                values.push((ask.clone(), single(&found)));
            }
        }
        let numbers = values.iter().filter(|(_, v)| v.is_ok());
        let asks: Vec<Ask> = numbers.map(|(ask, _)| ask.clone()).collect();
        let open = designs.unfollowed(here, by, &asks);
        if !(open.is_empty() || by.is_empty()) {
            let found = world.slopes(here, &open, by, cancel);
            if !cancel.is_cancelled() {
                designs.add_slopes(here, by, &open, found);
            }
        }
        let each = values.into_iter().map(|(ask, value)| match value {
            Ok(value) => Answered {
                slopes: match by.is_empty() {
                    true => Ok(Vec::new()),
                    false => designs.slopes(here, by, &ask),
                },
                ask,
                value,
            },
            // Its blocks get the answer itself.
            Err(why) => Answered {
                ask,
                value: 0.0,
                slopes: Err(why),
            },
        });
        each.collect()
    }
}
