// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dimension block of Artisan (docs/design/artisan-core.md §16): a
//! parameter of the part as one block. With nothing on its input it gives
//! the parameter's value; a value wired or typed into it is written into
//! the part, so a graph drives the dimensions of ordinary features.
//!
//! A graph may not drive what it reads: [`cycle`] follows the wires, the
//! part's formulas, its other graphs and the update order from the driven
//! parameter to what the block reads, and says in words where they meet.

use crate::artisan::{parameter_of, Artisan, PARAMETER};
use crate::artisan_part::{reference_of, REFERENCE};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::params::{expr, ParamKind, ParamRef};
use kangal_artisan::node::{Access, Call, Group, NodeDef, OptionSpec, PortSpec};
use kangal_artisan::{Evaluation, Graph, Node, NodeId, Value, ValueType};
use std::collections::BTreeSet;

/// The node type that reads a parameter of the part, or drives it.
pub const DIMENSION: &str = "part.dimension@1";

/// The input that drives the parameter.
const INPUT: &str = "value";
/// Not an option of the user's: where the update writes why a block that
/// reads has no value.
pub(crate) const PROBLEM: &str = "problem";

pub fn dimension_node() -> NodeDef {
    NodeDef {
        id: DIMENSION,
        title: "Dimension",
        summary: "A parameter of the part. With nothing on its input it gives the parameter's value; a value wired or typed into it drives the parameter: the length of a pad, the diameter of a hole, the count of a pattern.",
        group: Group::Input,
        inputs: vec![PortSpec::new(
            INPUT,
            ValueType::Number,
            Access::List,
            "The value to give the parameter: one number. Leave it empty to read the parameter.",
        )
        .default(Value::Number(0.0))],
        outputs: vec![PortSpec::new(
            "value",
            ValueType::Number,
            Access::Item,
            "The parameter's value: mm for a length, degrees or radians for an angle.",
        )],
        options: vec![
            OptionSpec {
                name: "parameter",
                default: Value::Text(String::new()),
                summary: "The parameter, by name (Length.1, Pad.1\\FirstLimit\\Length); kept by reference, so a rename does not break it.",
            },
            OptionSpec {
                name: "degrees",
                default: Value::Bool(true),
                summary: "Angles are in degrees; off: in radians, as the other blocks take them.",
            },
        ],
        run,
    }
}

fn run(c: &mut Call) -> Result<(), String> {
    if let Value::Text(why) = c.option(PROBLEM) {
        return Err(why);
    }
    let values = c.list(0);
    let [v] = values.as_slice() else {
        return Err(match values.len() {
            0 => "no value reaches the parameter".to_owned(),
            n => format!("{n} values reach the parameter: it takes one"),
        });
    };
    let x = v
        .as_number()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("a parameter takes a number, not {}", v.ty().name()))?;
    c.set(0, Value::Number(x));
    Ok(())
}

/// Whether the block `n` drives its parameter: something is wired or
/// typed into it.
pub fn drives(graph: &Graph, n: &Node) -> bool {
    n.ty == DIMENSION
        && (n.constants.get(INPUT).is_some_and(|v| !v.is_empty())
            || graph.wires.iter().any(|w| w.to.node == n.id))
}

/// Whether `n` reads the parameter it names: a part parameter block, or a
/// dimension block nothing drives.
pub fn reads_parameter(graph: &Graph, n: &Node) -> bool {
    n.ty == PARAMETER || (n.ty == DIMENSION && !drives(graph, n))
}

/// The blocks of `graph` that drive a parameter, with it.
pub fn driven(graph: &Graph) -> Vec<(NodeId, ParamRef)> {
    graph
        .nodes
        .iter()
        .filter(|n| drives(graph, n))
        .filter_map(|n| Some((n.id, parameter_of(n)?)))
        .collect()
}

/// How many of the block's units one of the stored units is.
fn factor(n: &Node, kind: ParamKind) -> f64 {
    let degrees = !matches!(n.options.get("degrees"), Some(Value::Bool(false)));
    if kind == ParamKind::Angle && degrees {
        1f64.to_degrees()
    } else {
        1.0
    }
}

/// Why a graph that shapes the part cannot read `r`, which follows from a
/// cost.
pub(crate) fn cost_refusal(doc: &Document, r: &ParamRef) -> String {
    let name = doc.param_label(r);
    crate::params::expr::FormulaError::AfterShape(name).text(crate::i18n::Lang::En)
}

/// Makes the dimension block `n` that reads ready to run: the parameter's
/// value in the block's units, or why it has none.
pub fn fill(doc: &Document, n: &mut Node) {
    let value = parameter_of(n)
        .ok_or_else(|| "no parameter is chosen".to_owned())
        .and_then(|r| {
            let missing = || format!("the parameter {} is not in the part", doc.param_label(&r));
            if doc.follows_cost(&r) {
                return Err(cost_refusal(doc, &r));
            }
            doc.param_value(&r).ok_or_else(missing)
        });
    match value {
        Ok((v, kind)) => {
            let v = Value::Number(v * factor(n, kind));
            n.constants.insert(INPUT.into(), vec![v]);
        }
        Err(why) => {
            n.options.insert(PROBLEM.into(), Value::Text(why));
        }
    }
}

/// A value the graph of a feature gives a parameter (stored units).
#[derive(Clone, Debug, PartialEq)]
pub struct Write {
    pub node: NodeId,
    pub target: ParamRef,
    pub value: f64,
}

/// What the run `ev` of `graph` (the graph of `me`) writes into the part,
/// each value checked as if it were typed there; the first refusal, with
/// its block, else.
pub fn writes(
    doc: &Document,
    me: FeatureId,
    graph: &Graph,
    ev: &Evaluation,
) -> Result<Vec<Write>, (NodeId, String)> {
    let mut out: Vec<Write> = Vec::new();
    for (node, target) in driven(graph) {
        let fail = |e: String| (node, e);
        let Some(r) = ev.nodes.get(&node) else {
            continue;
        };
        if let kangal_artisan::NodeState::Error(e) = &r.state {
            return Err(fail(format!("{}: {e}", doc.param_label(&target))));
        }
        refusal(doc, me, graph, node, &target).map_err(fail)?;
        let n = graph.node(node).expect("a driving block");
        let (_, kind) = doc
            .param_value(&target)
            .ok_or_else(|| fail(format!("{} is not in the part", doc.param_label(&target))))?;
        let Some(x) = r
            .output("value")
            .and_then(|t| t.values().next().and_then(Value::as_number))
        else {
            continue;
        };
        let value = doc
            .check_param_value(&target, x / factor(n, kind))
            .map_err(|e| {
                fail(format!(
                    "{}: {}",
                    doc.param_label(&target),
                    e.text(Lang::En)
                ))
            })?;
        out.push(Write {
            node,
            target,
            value,
        });
    }
    Ok(out)
}

/// Why block `node` of the graph of `me` cannot drive `target`, if so:
/// something else drives it, or the graph reads what it would change.
pub fn refusal(
    doc: &Document,
    me: FeatureId,
    graph: &Graph,
    node: NodeId,
    target: &ParamRef,
) -> Result<(), String> {
    let label = doc.param_label(target);
    if target.feature_id() == Some(me) || doc.read_only_param(target) {
        return Err(format!(
            "{label} is an output of a graph: no block can drive it"
        ));
    }
    if let Some((other, _)) = driven(graph)
        .into_iter()
        .find(|(n, t)| *n != node && t == target)
    {
        return Err(format!("{label} is driven by block {other} already"));
    }
    if let Some(name) = driving_graph(doc, target, Some(me)) {
        return Err(format!("{label} is driven by {name} already"));
    }
    match cycle(doc, me, graph, node, target) {
        Some(what) => Err(format!(
            "driving {label} would make a cycle: the graph reads {what}, which depends on it"
        )),
        None => Ok(()),
    }
}

/// The name of the Artisan feature (other than `except`) whose graph
/// drives `target`.
pub fn driving_graph(
    doc: &Document,
    target: &ParamRef,
    except: Option<FeatureId>,
) -> Option<String> {
    graphs(doc)
        .filter(|(id, _, _)| Some(*id) != except)
        .find(|(_, _, a)| driven(&a.graph.graph).iter().any(|(_, t)| t == target))
        .map(|(_, name, _)| name.to_owned())
}

fn graphs(doc: &Document) -> impl Iterator<Item = (FeatureId, &str, &Artisan)> {
    doc.state.features.iter().filter_map(|f| match &f.kind {
        FeatureKind::Artisan(a) => Some((f.id, f.name.as_str(), a)),
        _ => None,
    })
}

/// The parameters a graph reads.
fn read_by(graph: &Graph) -> impl Iterator<Item = ParamRef> + '_ {
    graph
        .nodes
        .iter()
        .filter(|n| reads_parameter(graph, n))
        .filter_map(parameter_of)
}

/// What changes when one parameter does.
struct Affected {
    parameters: Vec<ParamRef>,
    /// The graphs whose published numbers change.
    graphs: BTreeSet<FeatureId>,
}

impl Affected {
    /// Everything `target` reaches through formulas and the graphs other
    /// than that of `me`.
    fn of(doc: &Document, me: FeatureId, target: &ParamRef) -> Affected {
        let mut a = Affected {
            parameters: vec![target.clone()],
            graphs: BTreeSet::new(),
        };
        while a.grow(doc, me) {}
        a
    }

    fn holds(&self, r: &ParamRef) -> bool {
        self.parameters.contains(r) || r.feature_id().is_some_and(|f| self.graphs.contains(&f))
    }

    /// One step further; false when nothing new is reached.
    fn grow(&mut self, doc: &Document, me: FeatureId) -> bool {
        let mut new: Vec<ParamRef> = Vec::new();
        for r in doc
            .state
            .parameters
            .relations
            .iter()
            .filter(|r| !r.deactivated)
        {
            let reads = expr::parse(&r.formula, &|_| None).map_or(Vec::new(), |e| e.refs());
            if reads.iter().any(|p| self.holds(p)) {
                new.push(r.target.clone());
            }
        }
        let mut grew = false;
        for (id, _, a) in graphs(doc).filter(|(id, ..)| *id != me) {
            if read_by(&a.graph.graph).any(|r| self.holds(&r)) {
                grew |= self.graphs.insert(id);
                new.extend(driven(&a.graph.graph).into_iter().map(|(_, t)| t));
            }
        }
        for r in new {
            if !self.parameters.contains(&r) {
                self.parameters.push(r);
                grew = true;
            }
        }
        grew
    }

    /// Does the geometry of `feature` change?
    fn reaches(&self, doc: &Document, feature: FeatureId) -> bool {
        self.parameters
            .iter()
            .filter_map(ParamRef::feature_id)
            .any(|f| f == feature || doc.is_downstream(feature, f))
    }
}

/// What block `node` reads through its wires that `target` changes.
fn cycle(
    doc: &Document,
    me: FeatureId,
    graph: &Graph,
    node: NodeId,
    target: &ParamRef,
) -> Option<String> {
    let affected = Affected::of(doc, me, target);
    graph
        .nodes
        .iter()
        .filter(|n| n.id != node && graph.reaches(n.id, node))
        .find_map(|n| {
            if reads_parameter(graph, n) {
                return parameter_of(n)
                    .filter(|r| affected.holds(r))
                    .map(|r| doc.param_label(&r));
            }
            if n.ty != REFERENCE {
                return None;
            }
            reference_of(n)?
                .features()
                .into_iter()
                .find(|f| affected.reaches(doc, *f))
                .and_then(|f| doc.feature(f).map(|x| x.name.clone()))
        })
}

/// Refuses a graph in which a block drives a parameter it may not.
pub fn check(doc: &Document, me: FeatureId, graph: &Graph) -> Result<(), String> {
    for (node, target) in driven(graph) {
        refusal(doc, me, graph, node, &target)?;
    }
    Ok(())
}
