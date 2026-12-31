// SPDX-License-Identifier: AGPL-3.0-or-later
//! The designs of a graph side by side: a column for each variable, result
//! and requirement, a row for each round.

use crate::chain::quantities::on_wire;
use crate::chain::{ports, sizing, study_block};
use crate::command::{Axis, Chart, Series};
use crate::design_loop::{DesignLoop, NUMBER, OF, RESULT, VALUE};
use crate::documents::factor;
use crate::graph_source::Sources;
use crate::i18n::{tr, Lang};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use crate::words::{block_name, kept, stands_for, trouble};
use kangal_artisan::{Node, NodeId, PortRef, Value};
use kangal_loop::{Round, REQUIREMENT, VARIABLE};

/// What the tables and charts of a graph are made of.
#[derive(Clone, Copy)]
pub(crate) struct Setting<'a> {
    pub graph: &'a DesignLoop,
    pub sources: &'a Sources,
    pub lang: Lang,
    pub format: &'a NumberFormat,
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    Variable,
    /// The name of what was chosen.
    Item,
    Result,
    Requirement,
}

/// A column: a block, and in what its values are kept and shown.
pub(crate) struct Column {
    node: NodeId,
    /// The output its values are on.
    port: String,
    what: What,
    pub name: String,
    quantity: Q,
    /// Units of the graph in one kept unit.
    factor: f64,
}

/// The name block `node` chose in `round`.
pub(crate) fn chosen(node: NodeId, round: &Round) -> Option<String> {
    match round.value(&PortRef::new(node, kangal_loop::ITEM))? {
        [one] => Some(one.to_string()),
        _ => None,
    }
}

/// Does `n` choose one of several names?
pub(crate) fn is_choice(n: &Node) -> bool {
    let blocks = crate::registry::registry().graph_blocks();
    blocks.role(&n.ty) == Some(kangal_loop::Role::Choice)
}

impl Column {
    /// Its number in `round`, in the kept unit.
    fn number(&self, round: &Round) -> Option<f64> {
        let value = match self.what {
            What::Variable => round.design.iter().find(|d| d.0 == self.node)?.1,
            _ => round.number(&PortRef::new(self.node, &self.port))?,
        };
        Some(value / self.factor)
    }

    fn kept(&self, round: &Round) -> Option<bool> {
        match round.value(&PortRef::new(self.node, "kept"))? {
            [] => None,
            all => Some(all.iter().all(|v| *v == Value::Bool(true))),
        }
    }

    fn cell(&self, round: &Round, s: &Setting) -> Cell {
        let found = match self.what {
            What::Item => chosen(self.node, round).map(Cell::text),
            What::Requirement => {
                let node = s.graph.graph.graph().node(self.node);
                let own = node.zip(self.kept(round));
                own.map(|(n, k)| Cell::text(kept(n, round, k, s.lang)))
            }
            _ => (self.number(round)).map(|v| Cell::of(s.format, self.quantity, v)),
        };
        found.unwrap_or_else(|| {
            let word = match round.troubles.is_empty() {
                true => "graph_none",
                false => "graph_not_computed",
            };
            Cell::text(tr(s.lang, word))
        })
    }
}

/// The same of what is on `port` of a block of a chain.
fn chained(n: &Node, port: &str) -> Option<(Q, f64)> {
    let q = match study_block::kind_of(&n.ty) {
        Some(kind) => ports::measures(kind, port),
        None => sizing::measures(&n.ty, port),
    }?;
    Some((q, on_wire(q, 1.0)))
}

impl Setting<'_> {
    /// In what the value of a variable or a result is kept, and how many
    /// units of the graph one kept unit is.
    fn own_quantity(&self, n: &Node) -> Option<(Q, f64)> {
        let option = |name: &str| n.options.get(name).map(Value::to_string);
        match n.ty.as_str() {
            VARIABLE | VALUE => {
                let of = option(OF).unwrap_or_default();
                let found = self.sources.dimension(&of);
                let kind = found.and_then(|(d, r)| Some(d.param_value(&r.parameter)?.1));
                let kind = kind.unwrap_or(crate::params::ParamKind::Real);
                Some((kind.quantity(), factor(kind)))
            }
            RESULT => {
                let study = option(crate::design_loop::STUDY).unwrap_or_default();
                let id = option(NUMBER).unwrap_or_else(|| crate::blocks::USUAL.to_owned());
                let of = self.sources.study(&study);
                let all = of.map_or_else(Vec::new, |(_, study)| crate::blocks::offered(study));
                let own = all.iter().find(|o| o.id == id);
                Some((own.map_or(Q::Real, |o| o.quantity), 1.0))
            }
            _ => None,
        }
    }

    /// The same of what is on `port` of `n`: a requirement has that of the
    /// value it holds.
    pub(crate) fn quantity(&self, n: &Node, port: &str) -> (Q, f64) {
        let held = || {
            let graph = self.graph.graph.graph();
            let value = PortRef::new(n.id, "value");
            let wire = graph.wires.iter().find(|w| w.to == value)?;
            let from = graph.node(wire.from.node)?;
            let own = self.own_quantity(from);
            own.or_else(|| chained(from, &wire.from.port))
        };
        let own = match (n.ty.as_str(), port) {
            (VARIABLE | RESULT | VALUE, _) => self.own_quantity(n),
            (REQUIREMENT, "value" | "limit" | "reserve") => held(),
            _ => chained(n, port),
        };
        own.unwrap_or((Q::Real, 1.0))
    }

    /// `value`, as the graph has it on `port` of `n`, with its unit.
    pub(crate) fn text(&self, n: &Node, port: &str, value: f64) -> String {
        let (quantity, factor) = self.quantity(n, port);
        let number = self.format.result_number(quantity, value / factor);
        format!("{number}{}", self.format.result_suffix(quantity))
    }

    /// The value of a variable or a result without its unit.
    pub(crate) fn number(&self, n: &Node, value: f64) -> String {
        let (quantity, factor) = self.quantity(n, "value");
        self.format.result_number(quantity, value / factor)
    }

    /// The limit typed into a requirement: `At most 60 MPa`.
    fn limit(&self, n: &Node) -> Option<String> {
        if n.ty != REQUIREMENT {
            return None;
        }
        let limit = n.constants.get("limit")?.first()?.as_number()?;
        let at_least = n.options.get("at_least") == Some(&Value::Bool(true));
        let word = match at_least {
            true => "graph_at_least",
            false => "graph_at_most",
        };
        let limit = self.text(n, "limit", limit);
        Some(tr(self.lang, word).replacen("{}", &limit, 1))
    }

    /// What a block is called where there is little room; none: by its type.
    pub(crate) fn label(&self, n: &Node) -> Option<String> {
        let names = &self.graph.graph.blocks.layout.names;
        let given = names.get(&n.id).cloned();
        let short = || stands_for(n, self.sources).map(|(name, _)| name);
        given.or_else(short).or_else(|| self.limit(n))
    }

    fn column(&self, n: &Node) -> Option<Column> {
        let what = match n.ty.as_str() {
            VARIABLE => What::Variable,
            RESULT | VALUE => What::Result,
            REQUIREMENT => What::Requirement,
            _ if is_choice(n) => What::Item,
            _ => return None,
        };
        let (quantity, factor) = self.quantity(n, "value");
        let name = self.label(n);
        Some(Column {
            node: n.id,
            port: "value".into(),
            what,
            name: name.unwrap_or_else(|| block_name(self.graph, n.id, self.sources)),
            quantity,
            factor,
        })
    }

    /// The numbers of the studies of a chain that something goes on from.
    fn numbers_on_wires(&self) -> Vec<Column> {
        let graph = self.graph.graph.graph();
        let mut out: Vec<Column> = Vec::new();
        for w in &graph.wires {
            let known = |c: &Column| c.node == w.from.node && c.port == w.from.port;
            let node = graph.node(w.from.node);
            let found = node.and_then(|n| Some((n, study_block::kind_of(&n.ty)?)));
            let Some((node, kind)) = found.filter(|_| !out.iter().any(known)) else {
                continue;
            };
            let Some(q) = ports::quantity_of(kind, &w.from.port) else {
                continue;
            };
            let number = study_block::port_name(self.lang, kind, &w.from.port);
            let study = block_name(self.graph, node.id, self.sources);
            out.push(Column {
                node: node.id,
                port: w.from.port.clone(),
                what: What::Result,
                name: format!("{} ({study})", number.unwrap_or(&w.from.port)),
                quantity: q,
                factor: on_wire(q, 1.0),
            });
        }
        out
    }

    /// Variables, results, requirements.
    pub(crate) fn columns(&self) -> Vec<Column> {
        let nodes = self.graph.graph.graph().nodes.iter();
        let mut out: Vec<Column> = nodes.filter_map(|n| self.column(n)).collect();
        out.extend(self.numbers_on_wires());
        let names: Vec<String> = out.iter().map(|c| c.name.clone()).collect();
        for c in &mut out {
            // The same number of two studies: with its study.
            if names.iter().filter(|n| **n == c.name).count() > 1 {
                let node = self.graph.graph.graph().node(c.node);
                let place = node.and_then(|n| stands_for(n, self.sources));
                if let Some((_, place)) = place {
                    c.name = format!("{} ({place})", c.name);
                }
            }
        }
        out.sort_by_key(|c| match c.what {
            What::Item => 0,
            What::Variable => 1,
            What::Result => 2,
            What::Requirement => 3,
        });
        out
    }

    /// The rows of the best designs a search found.
    pub(crate) fn best(&self) -> Vec<usize> {
        let history = &self.graph.history;
        let found = history.best.iter().flat_map(|b| &b.rounds);
        found.map(|k| history.first + k).collect()
    }

    /// A row for each round, in their order.
    pub(crate) fn table(&self) -> Table {
        let columns = self.columns();
        let history = &self.graph.history;
        let mut heads = vec![tr(self.lang, "graph_col_design").to_owned()];
        heads.extend(columns.iter().map(|c| match c.what {
            What::Requirement | What::Item => c.name.clone(),
            _ => head(&c.name, self.format, c.quantity),
        }));
        let row = |(i, round): (usize, &Round)| {
            let mut out = vec![Cell::text((i + 1).to_string())];
            out.extend(columns.iter().map(|c| c.cell(round, self)));
            out
        };
        Table {
            heads,
            rows: history.rounds.iter().enumerate().map(row).collect(),
        }
    }

    /// The numbers a chart can show: variables and results.
    pub(crate) fn charted(&self) -> Vec<Column> {
        let mut out = self.columns();
        out.retain(|c| !matches!(c.what, What::Requirement | What::Item));
        out
    }

    /// `shown` over `along`, or over the rounds.
    pub(crate) fn chart(&self, along: Option<usize>, shown: usize) -> Chart {
        let columns = self.charted();
        let Some(y) = columns.get(shown) else {
            return Chart::default();
        };
        let x = along.and_then(|i| columns.get(i));
        let show = |c: &Column, r: &Round| Some(self.format.to_display(c.quantity, c.number(r)?));
        let point = |(i, r): (usize, &Round)| {
            let at = match x {
                Some(c) => show(c, r)?,
                None => (i + 1) as f64,
            };
            Some([at, show(y, r)?])
        };
        let rounds = self.graph.history.rounds.iter().enumerate();
        let mut points: Vec<[f64; 2]> = rounds.filter_map(point).collect();
        if x.is_some() {
            points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        }
        if points.is_empty() {
            return Chart::default();
        }
        let axis = |title| Axis {
            title,
            logarithmic: false,
        };
        let title = |c: &Column| head(&c.name, self.format, c.quantity);
        Chart {
            x: axis(x.map_or_else(|| tr(self.lang, "graph_col_design").to_owned(), title)),
            y: axis(title(y)),
            series: vec![Series {
                name: y.name.clone(),
                points,
            }],
        }
    }

    /// What round `i` chose by name, a line each: `Gear series: G30`.
    pub(crate) fn items(&self, i: usize) -> String {
        let round = self.graph.history.rounds.get(i);
        let line = |c: &Column| Some(format!("{}: {}", c.name, chosen(c.node, round?)?));
        let columns = self.columns();
        let own = columns.iter().filter(|c| c.what == What::Item);
        own.filter_map(line).collect::<Vec<_>>().join("\n")
    }

    /// What went wrong in round `i`, a line each.
    pub(crate) fn troubles(&self, i: usize) -> String {
        let round = self.graph.history.rounds.get(i);
        let all = round.map_or(&[][..], |r| &r.troubles);
        let line = |t| trouble(t, self.graph, self.sources);
        let mut out: Vec<String> = all.iter().map(line).collect();
        if self.best().first() == Some(&i) {
            out.extend(self.on_finer());
        }
        out.join("\n")
    }

    /// The results of the best design on a finer mesh, a line each:
    /// `Max von Mises: 57.9 MPa, on a finer mesh 61.2 MPa`.
    fn on_finer(&self) -> Vec<String> {
        let graph = self.graph.graph.graph();
        let line = |(id, usual, finer): (NodeId, f64, f64)| {
            let node = graph.node(id)?;
            let [usual, finer] = [usual, finer].map(|v| self.text(node, "value", v));
            let name = block_name(self.graph, id, self.sources);
            let text = tr(self.lang, "graph_on_finer").replacen("{}", &name, 1);
            Some(text.replacen("{}", &usual, 1).replacen("{}", &finer, 1))
        };
        let moved = crate::words::moved(self.graph).into_iter();
        moved.filter_map(line).collect()
    }

    /// The design to begin with: the best one, else the last one made.
    pub(crate) fn usual(&self) -> Option<usize> {
        let h = &self.graph.history;
        let best = h.best.as_ref().and_then(|b| b.rounds.first());
        let made = || h.rounds.iter().rposition(|r| !r.design.is_empty());
        best.map(|k| h.first + k).or_else(made)
    }
}
