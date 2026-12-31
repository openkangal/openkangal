// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the canvas of a graph shows of each node (G2,
//! docs/design/artisan-core.md §11): its state, a short preview of each
//! output (how many values, the first few) and, when asked, how long it
//! ran. The canvas only draws this; it never runs a graph itself.

use crate::artisan;
use crate::artisan_cluster::{inside, places, CLUSTER};
use crate::doc::FeatureId;
use crate::session::Session;
use glam::DVec3;
use kangal_artisan::{Evaluation, GraphDoc, Node, NodeId, NodeResult, NodeState, PortRef, Value};

/// How many values a port preview shows.
pub const PREVIEW_VALUES: usize = 3;

/// How many lines a value viewer's listing holds at most.
pub const VIEWER_LINES: usize = 200;

/// The data on one output of a node after a run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortPreview {
    pub port: String,
    /// Values in all branches.
    pub count: usize,
    pub branches: usize,
    /// The first values, written short (`12.5`, `{1, 2, 0}`).
    pub first: Vec<String>,
    /// What stands beside the port instead of its name: the value with its
    /// unit (`7.44 mm`).
    pub shown: Option<String>,
}

impl PortPreview {
    /// One line: `3 values: 0, 1.5, 3, ...` or `empty`.
    pub fn line(&self) -> String {
        if self.count == 0 {
            return "empty".into();
        }
        let more = if self.count > self.first.len() {
            ", ..."
        } else {
            ""
        };
        let branches = if self.branches > 1 {
            format!(" in {} branches", self.branches)
        } else {
            String::new()
        };
        let values = if self.count == 1 { "value" } else { "values" };
        format!(
            "{} {values}{branches}: {}{more}",
            self.count,
            self.first.join(", ")
        )
    }
}

/// How one node went in the last run.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeReport {
    pub node: NodeId,
    pub state: NodeState,
    /// Output by output, in the order of its type.
    pub outputs: Vec<PortPreview>,
    /// Taken from the cache, not run.
    pub cached: bool,
    /// How long it ran, in milliseconds (a profiling run times every node).
    pub millis: Option<f64>,
    /// How long the run took that made what it holds now, also when it
    /// was taken from the cache.
    pub took: Option<f64>,
    /// A value viewer's data, a line per branch path and per value
    /// (`{0;1}`, `  0  12.5`), at most [`VIEWER_LINES`]; the last line
    /// counts what is left out. Empty for other nodes.
    pub listing: Vec<String>,
    /// What the block stands for in the part (a parameter's or a feature's
    /// name), instead of its type's title.
    pub label: Option<String>,
    /// Over the block: what kind of block it is, when it has a label.
    pub caption: Option<String>,
    /// Under the block: how its value went over the designs.
    pub course: Option<String>,
    /// Values typed into its inputs, by port, with their units.
    pub typed: Vec<(String, String)>,
    /// What there is to know where a setting is typed, by its name.
    pub hints: Vec<(String, String)>,
}

/// One of the things a setting of a block can be set to.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// What the setting keeps.
    pub value: String,
    pub name: String,
}

/// How the rounds of a design graph went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoundsReport {
    /// Where they stopped and why, in words.
    pub ended: String,
    /// Do the requirements hold in the design shown?
    pub holds: Option<bool>,
    /// The design whose values the blocks show, counted from 1, of so many.
    pub shown: usize,
    pub count: usize,
    /// Is it the best a search found, and does it keep all limits? None: it
    /// is not the best, or nothing was searched.
    pub best: Option<bool>,
}

/// A design and its studies between the blocks of a design graph: every
/// result depends on every variable of it, though no wire says so.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignBlock {
    /// The parts and products that are varied, then the studies computed.
    pub lines: Vec<String>,
    /// The blocks that change it, and those that read what came out.
    pub variables: Vec<NodeId>,
    pub results: Vec<NodeId>,
}

/// The way round a design graph that no wire shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WayRound {
    pub designs: Vec<DesignBlock>,
    /// From a search to each block whose value or name it tries.
    pub tried: Vec<(NodeId, NodeId)>,
}

/// The nodes of a graph after a run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphReport {
    pub nodes: Vec<NodeReport>,
    /// The run was stopped (time budget): previews may be old.
    pub cancelled: bool,
    /// How the rounds of a design graph went.
    pub rounds: Option<RoundsReport>,
    /// From the variables of a design graph through the design to its
    /// results, and from its search back to the variables.
    pub way_round: WayRound,
}

impl GraphReport {
    pub fn node(&self, id: NodeId) -> Option<&NodeReport> {
        self.nodes.iter().find(|n| n.node == id)
    }

    pub fn output(&self, port: &PortRef) -> Option<&PortPreview> {
        self.node(port.node)?
            .outputs
            .iter()
            .find(|p| p.port == port.port)
    }

    /// The time of all nodes that ran, when they were timed.
    pub fn total_millis(&self) -> Option<f64> {
        let times: Vec<f64> = self.nodes.iter().filter_map(|n| n.millis).collect();
        (!times.is_empty()).then(|| times.iter().sum())
    }
}

/// A number written short: at most four decimals, no trailing zeros.
pub fn short_number(x: f64) -> String {
    if !x.is_finite() {
        return x.to_string();
    }
    let t = format!("{x:.4}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" {
        "0".into()
    } else {
        t.to_owned()
    }
}

/// The lines a value viewer shows of `t`: each branch's path, then its
/// values with their indices, at most `max` lines; a last line counts what
/// is left out.
pub fn listing(t: &kangal_artisan::Tree, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut left = 0usize;
    for (path, values) in t.branches() {
        if out.len() >= max {
            left += values.len();
            continue;
        }
        out.push(format!("{path} ({})", values.len()));
        for (i, v) in values.iter().enumerate() {
            if out.len() >= max {
                left += values.len() - i;
                break;
            }
            out.push(format!("  {i}  {}", short_value(v)));
        }
    }
    if left > 0 {
        out.push(format!("... {left} more"));
    }
    out
}

/// A value written short for a preview.
pub fn short_value(v: &Value) -> String {
    let v3 = |p: &DVec3| {
        format!(
            "{{{}, {}, {}}}",
            short_number(p.x),
            short_number(p.y),
            short_number(p.z)
        )
    };
    match v {
        Value::Number(x) => short_number(*x),
        Value::Point(p) | Value::Vector(p) => v3(p),
        Value::Plane(p) => format!("O{} Z{}", v3(&p.origin), v3(&p.normal())),
        Value::Domain(d) => format!("{} to {}", short_number(d.start), short_number(d.end)),
        Value::Text(t) if t.chars().count() > 24 => {
            format!("{}...", t.chars().take(24).collect::<String>())
        }
        other => other.to_string(),
    }
}

/// The name of what `n` stands for in the part.
fn label(doc: &crate::doc::Document, n: &kangal_artisan::Node) -> Option<String> {
    if n.ty == artisan::PARAMETER || n.ty == artisan::DIMENSION {
        return artisan::parameter_of(n).map(|r| doc.param_label(&r));
    }
    if n.ty != artisan::REFERENCE {
        return None;
    }
    use crate::doc::Reference;
    use crate::naming::SubName;
    let r = crate::artisan_part::reference_of(n)?;
    let owner = r.features().last().and_then(|f| doc.feature(*f));
    let name = owner.map_or("Part", |f| f.name.as_str());
    Some(match r {
        Reference::Sub(SubName::Face(_)) => format!("Face of {name}"),
        Reference::Sub(SubName::Edge(_)) => format!("Edge of {name}"),
        Reference::Sub(SubName::Vertex(_)) => format!("Vertex of {name}"),
        Reference::Element { .. } => format!("Element of {name}"),
        _ => name.to_owned(),
    })
}

impl Session {
    /// How each node of the graph of `id` went, run against the part as
    /// it is now: with the shared cache (cheap: only what changed runs),
    /// or with `profile` on an executor of its own so every node runs
    /// again and is timed. Never changes the document.
    pub fn artisan_report(&self, id: FeatureId, profile: bool) -> Result<GraphReport, String> {
        self.artisan_report_in(id, &[], profile)
    }

    /// As [`Session::artisan_report`], of the blocks inside the clusters
    /// `path`, each within the one before.
    pub fn artisan_report_in(
        &self,
        id: FeatureId,
        path: &[NodeId],
        profile: bool,
    ) -> Result<GraphReport, String> {
        let a = self.artisan(id)?;
        let graph = artisan::prepared(&self.cx.doc, a);
        let ev = artisan::run_graph(&graph, profile);
        let gone = "the cluster is not there";
        let shown = inside(&a.graph, path).ok_or(gone)?;
        let ids = match path {
            [] => None,
            _ => Some(places(&a.graph.graph, path).ok_or(gone)?),
        };
        // Its id when the graph runs, for a block of the graph shown.
        let runs_as = |n: &NodeId| ids.as_ref().map_or(Some(*n), |ids| ids.get(n).copied());
        let report = |n: &Node| {
            let ran = ev.nodes.get(&runs_as(&n.id)?)?;
            let mut report = node_report(n, ran);
            let name = shown.layout.names.get(&n.id).cloned();
            report.label = name.or_else(|| label(&self.cx.doc, n));
            let within = [path, &[n.id]].concat();
            if let Some(why) = failed_inside(&a.graph, n, &within, &ev) {
                report.state = NodeState::Error(why);
            }
            Some(report)
        };
        Ok(GraphReport {
            nodes: shown.graph.nodes.iter().filter_map(report).collect(),
            cancelled: ev.cancelled,
            rounds: None,
            way_round: WayRound::default(),
        })
    }
}

/// What went wrong first in the blocks of `n`, the cluster at the end of
/// `path`, with the name of the block; none in another block.
fn failed_inside(g: &GraphDoc, n: &Node, path: &[NodeId], ev: &Evaluation) -> Option<String> {
    if n.ty != CLUSTER {
        return None;
    }
    let own = inside(g, path)?;
    let ids = places(&g.graph, path)?;
    own.graph.nodes.iter().find_map(|n| {
        let deeper = || failed_inside(g, n, &[path, &[n.id]].concat(), ev);
        let why = match ev.state(*ids.get(&n.id)?)? {
            NodeState::Error(why) => Some(why.clone()),
            _ => deeper(),
        }?;
        let title = || artisan::registry().get(&n.ty).map(|d| d.title.to_owned());
        let name = own.layout.names.get(&n.id).cloned().or_else(title);
        Some(format!("{}: {why}", name.unwrap_or_else(|| n.ty.clone())))
    })
}

/// How the block `n` went, by its run.
fn node_report(n: &Node, ran: &NodeResult) -> NodeReport {
    let ports: Vec<&str> = match artisan::registry().of(n) {
        Some(d) => d.outputs.iter().map(|p| p.name).collect(),
        None => ran.data.outputs.keys().map(String::as_str).collect(),
    };
    let preview = |port: &str| {
        let tree = ran.output(port);
        let first = |t: &kangal_artisan::Tree| -> Vec<String> {
            t.values().take(PREVIEW_VALUES).map(short_value).collect()
        };
        PortPreview {
            port: port.to_owned(),
            count: tree.map_or(0, |t| t.item_count()),
            branches: tree.map_or(0, |t| t.branch_count()),
            first: tree.map(first).unwrap_or_default(),
            shown: None,
        }
    };
    let viewed = ran
        .output("data")
        .filter(|_| n.ty == kangal_artisan::nodes::VIEWER);
    NodeReport {
        node: n.id,
        state: ran.state.clone(),
        outputs: ports.into_iter().map(preview).collect(),
        cached: ran.cached,
        millis: ran.millis,
        took: ran.data.millis,
        listing: viewed.map_or_else(Vec::new, |t| listing(t, VIEWER_LINES)),
        label: None,
        caption: None,
        course: None,
        typed: Vec::new(),
        hints: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_short() {
        assert_eq!(short_number(1.0), "1");
        assert_eq!(short_number(2.50), "2.5");
        assert_eq!(short_number(1.0 / 3.0), "0.3333");
        assert_eq!(short_number(-0.00001), "0");
    }

    #[test]
    fn a_preview_line_counts_and_shows_the_first_values() {
        let p = PortPreview {
            port: "series".into(),
            count: 6,
            branches: 1,
            first: vec!["0".into(), "60".into(), "120".into()],
            shown: None,
        };
        assert_eq!(p.line(), "6 values: 0, 60, 120, ...");
        assert_eq!(PortPreview::default().line(), "empty");
    }

    #[test]
    fn a_listing_shows_paths_and_values_and_counts_the_rest() {
        let mut t = kangal_artisan::Tree::new();
        let p = |i| kangal_artisan::Path::new(&[i]);
        t.append(p(0), [Value::Number(1.0), Value::Number(2.5)]);
        t.append(p(1), (0..10).map(|k| Value::Number(k as f64)));
        let all = listing(&t, 100);
        assert_eq!(all[0], "{0} (2)");
        assert_eq!(all[2], "  1  2.5");
        assert_eq!(all.len(), 2 + 1 + 1 + 10);
        // Cut at 5 lines: the second branch's last 9 values are counted.
        let cut = listing(&t, 5);
        assert_eq!(cut.len(), 6);
        assert_eq!(cut[5], "... 9 more");
    }
}
