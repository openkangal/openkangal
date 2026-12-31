// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a search that follows the changes says of a design and of itself, in
//! words (docs/design/design-loop.md, "Slopes").

use crate::designs::Setting;
use crate::i18n::tr;
use crate::units::Quantity as Q;
use crate::words::block_name;
use kangal_artisan::{Node, NodeId, PortRef};
use kangal_loop::{Round, Told, REQUIREMENT};

impl Setting<'_> {
    fn node(&self, id: NodeId) -> Option<&Node> {
        self.graph.graph.graph().node(id)
    }

    /// `of` changes by `slope` units of the graph for 1 more unit of the graph
    /// of `by`: as people read both, `0.02 kg for 1 mm`.
    fn slope(&self, of: &PortRef, by: NodeId, slope: f64) -> Option<String> {
        let (node, variable) = (self.node(of.node)?, self.node(by)?);
        // One more, as shown, in units of the graph; a temperature has an
        // offset, which a change does not.
        let one = |(q, factor): (Q, f64)| {
            let shown = |v: f64| self.format.to_display(q, v);
            factor / (shown(1.0) - shown(0.0))
        };
        let along = self.quantity(variable, "value");
        let (change, unit) = if node.ty == REQUIREMENT && of.port == "use" {
            (100.0 * slope, " %")
        } else {
            let own = self.quantity(node, &of.port);
            (slope / one(own), self.format.result_suffix(own.0))
        };
        let change = self.format.result(Q::Real, change * one(along));
        let per = self.format.result_suffix(along.0);
        let per = if per.is_empty() { " 1" } else { per };
        let per = per.trim_start();
        let name = block_name(self.graph, by, self.sources);
        Some(format!("{name} {change}{unit}/{per}"))
    }

    /// How the goals and limits change at the design of `round`, a line each,
    /// then what could not be followed.
    fn of_round(&self, round: &Round) -> Vec<String> {
        let line = |(of, by): &(PortRef, Vec<(NodeId, f64)>)| {
            let each = by.iter().filter_map(|(id, s)| self.slope(of, *id, *s));
            let each: Vec<String> = each.collect();
            let name = block_name(self.graph, of.node, self.sources);
            format!("{name}: {}", each.join(", "))
        };
        let missing = |(id, why): &(NodeId, String)| {
            let name = block_name(self.graph, *id, self.sources);
            let words = tr(self.lang, "graph_not_followed");
            words.replacen("{}", &name, 1).replacen("{}", why, 1)
        };
        let all = round.slopes.of.iter().map(line);
        all.chain(round.slopes.missing.iter().map(missing))
            .collect()
    }

    /// How often they told the right way, and whether the search went by them.
    fn of_search(&self, told: &Told) -> String {
        let key = match (told.count, told.used) {
            (0, _) => "graph_slopes_none",
            (_, true) => "graph_slopes_used",
            (_, false) => "graph_slopes_misled",
        };
        let name = block_name(self.graph, told.of.node, self.sources);
        let words = tr(self.lang, key).replacen("{}", &name, 1);
        let words = words.replacen("{}", &told.right.to_string(), 1);
        words.replacen("{}", &told.count.to_string(), 1)
    }

    /// Both, for the design in row `i`; empty when the search follows nothing.
    pub(crate) fn slopes(&self, i: Option<usize>) -> String {
        let history = &self.graph.history;
        let round = i.and_then(|i| history.rounds.get(i));
        let mut out = round.map_or_else(Vec::new, |r| self.of_round(r));
        out.extend(history.told.iter().map(|t| self.of_search(t)));
        out.join("\n")
    }
}
