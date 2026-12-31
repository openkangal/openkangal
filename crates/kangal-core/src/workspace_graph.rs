// SPDX-License-Identifier: AGPL-3.0-or-later
//! Design graphs in the workspace (docs/design/design-loop.md,
//! "Documents"): File > New Design Graph, and keeping what every graph knows
//! of its analyses and their designs current.

use super::assembly::link_of;
use super::{DocumentId, Workspace};
use crate::chain_results::Put;
use crate::graph_source::Named;
use crate::product::{Link, LinkKind};
use crate::session::Session;
use std::sync::Arc;

impl Workspace {
    /// File > New Design Graph: a new graph (Graph1, Graph2, ...), made
    /// active, of the active analysis, of those of the active part or
    /// product, or of every open one.
    pub fn new_design_graph(&mut self) -> DocumentId {
        let named = self.analyses_at_hand();
        let mut s = self.fresh_session();
        self.graphs_made += 1;
        let name = format!("Graph{}", self.graphs_made);
        let mut doc = crate::doc::Document::new_design_loop(name);
        if let Some(g) = doc.design_loop_mut() {
            g.documents = named;
        }
        doc.mark_saved();
        s.load_with_snapshot(doc, None);
        s.begin_in_units(self.units_beside_active());
        let id = self.insert(s);
        self.sync_graphs();
        id
    }

    /// Puts results of chains into the open analyses the graphs worked them
    /// out for: one undo step in each, undone together with one of the graph.
    pub(super) fn put_chain_results(&mut self) {
        for i in 0..self.docs.len() {
            let all = std::mem::take(&mut self.docs[i].session.cx.graph.put);
            for p in all {
                let done = self.put_into(i, p);
                if done.is_err() {
                    self.docs[i].session.error = done.err();
                }
            }
        }
    }

    fn put_into(&mut self, i: usize, p: Put) -> Result<(), &'static str> {
        let k = self.index_permanent(&p.before.meta.id);
        let k = k.ok_or("err_graph_put_closed")?;
        let before = self.depth_of(k);
        let s = &mut self.docs[k].session;
        if s.cx.read_only.is_some() {
            return Err("err_graph_put_read_only");
        }
        if s.cx.doc.state != p.before.state {
            return Err("err_graph_put_changed");
        }
        s.cx.doc.checkpoint();
        if let Some(a) = s.cx.doc.analysis_mut() {
            *a = p.analysis;
        }
        for (id, stamp, fields) in p.fields {
            s.cx.analysis.failed.remove(&id);
            s.cx.analysis.results.insert(id, (stamp, fields));
        }
        s.sync_active();
        self.link_steps(i, k, before);
        Ok(())
    }

    fn analyses(&self) -> impl Iterator<Item = &Session> {
        let all = self.docs.iter().map(|e| &e.session);
        all.filter(|s| s.is_analysis())
    }

    fn analyses_at_hand(&self) -> Vec<Link> {
        let link = |s: &Session| link_of(s, LinkKind::Analysis);
        if let Some(active) = self.active() {
            if active.is_analysis() {
                return vec![link(active)];
            }
            let id = &active.cx.doc.meta.id;
            let is_of = |s: &&Session| s.cx.doc.shown_links().iter().any(|l| l.id == *id);
            let own: Vec<Link> = self.analyses().filter(is_of).map(link).collect();
            if !own.is_empty() {
                return own;
            }
        }
        self.analyses().map(link).collect()
    }

    /// Brings what every open graph knows of its analyses up to date, and
    /// asks for those that are not open. Cheap when nothing changed.
    pub(super) fn sync_graphs(&mut self) {
        let is_graph = |i: &usize| self.docs[*i].session.cx.doc.is_design_loop();
        let graphs: Vec<usize> = (0..self.docs.len()).filter(is_graph).collect();
        if graphs.is_empty() {
            return;
        }
        let open: Vec<Link> = self
            .analyses()
            .map(|s| link_of(s, LinkKind::Analysis))
            .collect();
        for i in graphs {
            let cx = &self.docs[i].session.cx;
            let links = cx.doc.shown_links().to_vec();
            let (mut named, mut missing) = (Vec::new(), Vec::new());
            for link in &links {
                match self.index_permanent(&link.id) {
                    Some(k) => named.push(self.named(i, k)),
                    None => {
                        self.look_for_from(self.docs[i].session.location.clone(), link);
                        let at = self.not_found_at(&link.id).map(str::to_owned);
                        missing.push((link.name.clone(), at));
                    }
                }
            }
            let s = &mut self.docs[i].session;
            let graph = &mut s.cx.graph;
            let changed = graph.open != open
                || graph.missing != missing
                || graph.named.len() != named.len()
                || named.iter().any(|(_, is_new)| *is_new);
            graph.named = named.into_iter().map(|n| n.0).collect();
            if changed {
                graph.open.clone_from(&open);
                graph.missing = missing;
                graph.revision += 1;
                s.sync_active();
            }
        }
    }

    /// Analysis `k` for graph `i`: the copy it has while that is current,
    /// else a new one (true).
    fn named(&self, i: usize, k: usize) -> (Named, bool) {
        let cx = &self.docs[k].session.cx;
        let known = self.docs[i].session.cx.graph.named(&cx.doc.meta.id);
        let key = |s: &Option<crate::analysis_source::Source>| {
            s.as_ref().map(|s| (s.link.id.clone(), s.key))
        };
        let is_current = |n: &&Named| {
            n.document.state == cx.doc.state && key(&n.source) == key(&cx.analysis.source)
        };
        match known.filter(is_current) {
            Some(n) => (n.clone(), false),
            None => {
                let document = Arc::new(cx.doc.without_history());
                let source = cx.analysis.source.clone();
                (Named { document, source }, true)
            }
        }
    }
}
