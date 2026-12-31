// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of a design graph (docs/design/design-loop.md): its
//! edits, each one undo step and one journal step, as every front end
//! reports them.

use crate::artisan_report::{Choice, GraphReport};
use crate::design_loop::{DesignLoop, LoopEdit};
use crate::journal::Step;
use crate::registry::registry;
use crate::session::Session;
use kangal_artisan::{Node, PortRef};
use kangal_loop::{ConnectError, History};

const ONLY: &str = "this document is no design graph";

impl Session {
    pub fn is_design_graph(&self) -> bool {
        self.cx.doc.is_design_loop()
    }

    pub fn design_graph(&self) -> Result<&DesignLoop, String> {
        self.cx.doc.design_loop().ok_or_else(|| ONLY.to_owned())
    }

    /// What every block holds in the round shown: its state, the values on
    /// its outputs, what it stands for.
    pub fn design_graph_report(&self) -> GraphReport {
        let own = registry().design_graphs();
        own.map_or_else(GraphReport::default, |own| (own.report)(self))
    }

    /// What `option` of `node` can be set to; none: it is typed.
    pub fn design_graph_choices(&self, node: &Node, option: &str) -> Vec<Choice> {
        let own = registry().design_graphs();
        own.map_or_else(Vec::new, |own| (own.choices)(self, node, option))
    }

    /// Would a wire from `from` to `to` close a circle? Such a wire can
    /// only carry the value of the round before.
    pub fn graph_closes_circle(&self, from: &PortRef, to: &PortRef) -> bool {
        let Ok(own) = self.design_graph() else {
            return false;
        };
        let mut graph = own.graph.clone();
        let done = graph.connect(registry().graph_blocks(), from.clone(), to.clone());
        matches!(done, Err(ConnectError::Circle(_)))
    }

    /// Changes the graph: one undo step. Returns the id of a block it made;
    /// a refused edit changes nothing and says why.
    pub fn graph_edit(&mut self, edit: &LoopEdit) -> Result<Option<u32>, String> {
        let rec = self.rec(|_| Some(Step::Graph { edit: edit.clone() }));
        let out = self.change_graph(edit);
        if out.is_err() {
            rec.discard();
        }
        out
    }

    fn change_graph(&mut self, edit: &LoopEdit) -> Result<Option<u32>, String> {
        if let Some(why) = self.cx.read_only {
            return Err(crate::i18n::tr(self.lang, why).to_owned());
        }
        let mut graph = self.design_graph()?.graph.clone();
        let made = edit.apply(&self.cx.graph, registry().graph_blocks(), &mut graph)?;
        if self.design_graph()?.graph == graph {
            return Ok(made);
        }
        self.cx.doc.checkpoint();
        if let Some(own) = self.cx.doc.design_loop_mut() {
            own.graph = graph;
        }
        self.refresh();
        Ok(made)
    }

    /// Whether `id` can run on a design graph; `None` leaves it to the
    /// command's own rule.
    pub(crate) fn graph_enabled(&self, id: &str, of_workbench: bool) -> Option<bool> {
        let own = self.cx.doc.design_loop()?;
        let blocks = !own.graph.graph().nodes.is_empty();
        match id {
            "graph_run" | "graph_run_once" => {
                let not_open = self.cx.graph.not_open(self.cx.doc.shown_links());
                Some(blocks && not_open.is_none())
            }
            "graph_example" => Some(!blocks),
            "fit_graph" => Some(true),
            "graph_fill" => Some(blocks),
            "graph_put" => {
                Some(blocks && self.cx.graph.not_open(self.cx.doc.shown_links()).is_none())
            }
            "graph_apply" | "graph_compare" | "graph_clear" => Some(has_designs(&own.history)),
            _ if of_workbench || crate::drawing_session::is_general(id) => None,
            _ => Some(false),
        }
    }
}

fn has_designs(history: &History) -> bool {
    history.rounds.iter().any(|r| !r.design.is_empty())
}
