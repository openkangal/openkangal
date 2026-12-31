// SPDX-License-Identifier: AGPL-3.0-or-later
//! Other designs of an analysed document (docs/design/parameter-study.md):
//! copies of the part, or of the product and all it holds, in a workspace of
//! their own, whose parameters are changed and which are updated like the
//! open ones. The open documents never change, except by
//! [`Workspace::apply_design_changes`], when the user gives a design to the
//! model.

use super::{DocumentKind, Workspace};
use crate::analysis::Simpler;
use crate::analysis_source::Source;
use crate::doc::Document;
use crate::i18n::{tr, Lang};
use crate::params::{ParamError, ParamRef, ParamRow};
use crate::session::Session;
use std::sync::Arc;

/// A value for a parameter of a document.
#[derive(Clone, Debug, PartialEq)]
pub struct DesignChange {
    /// The permanent id of the document.
    pub document: String,
    pub parameter: ParamRef,
    /// mm, radians or the number.
    pub value: f64,
}

/// `doc` with the values of `changes` that are for it.
pub(super) fn with_changes(
    doc: &Document,
    changes: &[DesignChange],
) -> Result<Document, ParamError> {
    let mut out = doc.without_history();
    for c in changes.iter().filter(|c| c.document == doc.meta.id) {
        out.set_param_value(&c.parameter, c.value)?;
    }
    Ok(out)
}

/// The numbers of `doc` a value can be given to: those no formula, table
/// or graph sets.
pub(crate) fn free_params(doc: &Document) -> Vec<ParamRow> {
    let free = |r: &ParamRow| {
        let allowed = doc.check_param_value(&r.target, r.value);
        r.kind.is_number() && r.relation.is_none() && allowed.is_ok()
    };
    doc.param_rows().into_iter().filter(free).collect()
}

impl Source {
    /// The parameters of the analysed design a value can be given to, with
    /// the document that has them.
    pub fn free_params(&self) -> Vec<(&Document, ParamRow)> {
        let all = self.designs.iter();
        all.flat_map(|d| free_params(d).into_iter().map(move |r| (&**d, r)))
            .collect()
    }

    /// What decides the shape and the materials of the design with the values
    /// of `changes`, as text; else in words why it cannot have them.
    pub fn text_with(&self, changes: &[DesignChange], lang: Lang) -> Result<String, String> {
        let mut out = String::new();
        for d in &self.designs {
            let d = with_changes(d, changes).map_err(|e| e.text(lang))?;
            out += &crate::drawing::source_text(&d);
            out += &serde_json::to_string(&d.state.materials).unwrap_or_default();
        }
        Ok(out)
    }

    /// The value the design has now where `change` would put one.
    pub fn value_now(&self, document: &str, parameter: &ParamRef) -> Option<f64> {
        let own = self.designs.iter().find(|d| d.meta.id == document)?;
        own.param_value(parameter).map(|v| v.0)
    }
}

/// Copies of the documents of an analysis whose parameters can be tried.
pub struct DesignTrial {
    /// The documents as they were, the analysed one first.
    base: Vec<Arc<Document>>,
    /// The copies, in the same order.
    ws: Workspace,
    /// The bodies the analysis has in a simpler shape.
    simpler: Vec<Simpler>,
}

impl DesignTrial {
    /// Of the documents of `source`; `None` when it has none.
    pub fn of(source: &Source) -> Option<DesignTrial> {
        let base = source.designs.clone();
        base.first()?;
        let mut ws = Workspace::empty();
        for d in &base {
            let mut s = Session::new();
            s.load_with_snapshot(d.without_history(), None);
            ws.insert(s);
        }
        ws.activate_index(0);
        let simpler = source.simpler.wanted.clone();
        Some(DesignTrial { base, ws, simpler })
    }

    /// The design with the values of `changes`; else in words why it cannot
    /// be made.
    pub fn with(&mut self, changes: &[DesignChange], lang: Lang) -> Result<Source, String> {
        for (own, entry) in self.base.iter().zip(&mut self.ws.docs) {
            let next = with_changes(own, changes).map_err(|e| e.text(lang))?;
            let s = &mut entry.session;
            if s.cx.doc.state != next.state {
                s.cx.doc.state = next.state;
                s.refresh();
            }
        }
        self.ws.sync_products();
        let is_product = DocumentKind::of(&self.base[0]) == DocumentKind::Product;
        if is_product && self.ws.needs_update() {
            // The constraints put the changed parts where they belong.
            self.ws.run("asm_update");
            if let Some(why) = self.ws.error.take() {
                return Err(tr(lang, why).to_owned());
            }
            self.ws.sync_products();
        }
        if let Some(why) = self.failure(lang) {
            return Err(why);
        }
        if self.is_unfinished() {
            return Err(tr(lang, "err_ana_design_unfinished").to_owned());
        }
        let source = self.ws.analysis_source(0, None);
        let source = source.map(|s| s.made_simpler(&self.simpler));
        source.ok_or_else(|| tr(lang, "err_ana_design_failed").to_owned())
    }

    /// Was the last design not finished, for a limit of time or a stop? It
    /// says nothing then of whether it can be made.
    pub fn is_unfinished(&self) -> bool {
        let mut builds = self.ws.docs.iter().map(|e| &e.session.cx.build);
        builds.any(|b| b.interrupted || b.timed_out)
    }

    /// The first feature that cannot be made, and why.
    fn failure(&self, lang: Lang) -> Option<String> {
        self.ws.docs.iter().find_map(|e| {
            let cx = &e.session.cx;
            // A warning is no failure: the design was made.
            let mut told = cx.build.errors.iter().map(|e| e.0);
            let id = told.find(|&id| cx.build.failed(id))?;
            let name = cx.doc.feature(id).map_or("", |f| f.name.as_str());
            Some(format!("{name}: {}", cx.build.error_text(lang, id)?))
        })
    }
}

impl Workspace {
    /// Document `i` and the open ones below it, each once.
    pub(super) fn designs_below(&self, i: usize) -> Vec<Arc<Document>> {
        let mut found = vec![i];
        let mut next = 0;
        while let Some(&i) = found.get(next) {
            let product = self.docs[i].session.cx.doc.product();
            let links = product.map_or(&[][..], |p| &p.documents);
            let below = links.iter().filter_map(|l| self.index_permanent(&l.id));
            for k in below {
                if !found.contains(&k) {
                    found.push(k);
                }
            }
            next += 1;
        }
        let copy = |i: &usize| Arc::new(self.docs[*i].session.cx.doc.without_history());
        found.iter().map(copy).collect()
    }

    /// Gives the open documents the values an analysis or a design graph
    /// asked for: one undo step in each, undone together with one of its own.
    pub(super) fn apply_design_changes(&mut self) {
        for i in 0..self.docs.len() {
            let cx = &mut self.docs[i].session.cx;
            let changes = std::mem::take(&mut cx.analysis.design_changes);
            if changes.is_empty() {
                continue;
            }
            let done = self.change_design(i, &changes);
            self.docs[i].session.error = done.err();
        }
    }

    /// All of `changes`, asked for by document `i`, or none of them.
    fn change_design(&mut self, i: usize, changes: &[DesignChange]) -> Result<(), &'static str> {
        let mut next = Vec::new();
        for c in changes {
            let k = self.index_permanent(&c.document);
            let k = k.ok_or("err_ana_design_closed")?;
            if next.iter().any(|(own, _)| *own == k) {
                continue;
            }
            let cx = &self.docs[k].session.cx;
            if cx.read_only.is_some() {
                return Err("err_ana_design_read_only");
            }
            let doc = with_changes(&cx.doc, changes);
            next.push((k, doc.map_err(|_| "err_ana_design_value")?));
        }
        for (k, doc) in next {
            if doc.state == self.docs[k].session.cx.doc.state {
                continue;
            }
            let before = self.depth_of(k);
            let s = &mut self.docs[k].session;
            s.cx.doc.checkpoint();
            s.cx.doc.state = doc.state;
            s.refresh();
            self.link_steps(i, k, before);
        }
        // The products that show the changed parts follow.
        self.sync_products_only();
        Ok(())
    }
}
