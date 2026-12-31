// SPDX-License-Identifier: AGPL-3.0-or-later
//! Analyses in the workspace (docs/design/analysis-document.md, "The
//! part"): File > New Analysis, and keeping what every analysis knows of
//! its part or product current: the solids, names and materials of the open
//! document, or where it was looked for when it is not open.

use super::assembly::link_of;
use super::{DocumentId, Workspace};
use crate::analysis_source::Source;
use crate::doc::FeatureId;
use crate::product::{Link, LinkKind};
use crate::session::Session;

impl Workspace {
    /// The row `item` of the analysis tree was double-clicked: the dialog
    /// that made it. False when it has none or it cannot open now.
    pub fn open_analysis_row(&mut self, item: FeatureId) -> bool {
        // The two clicks may have left it out of the selection.
        if !self.cx.is_selected(item) {
            self.click(item, false);
        }
        self.run("ana_edit")
    }

    /// File > New Analysis: a new analysis (Analysis1, Analysis2, ...) of
    /// the active part or product, without a study, made active; its dialog
    /// asks for the document.
    pub fn new_analysis(&mut self) -> DocumentId {
        let analysed = self
            .active
            .and_then(|i| analysed_link(&self.docs[i].session));
        let units = self.units_beside_active();
        let mut s = self.fresh_session();
        self.analyses_made += 1;
        let mut doc = crate::doc::Document::new_analysis(format!("Analysis{}", self.analyses_made));
        if let Some(a) = doc.analysis_mut() {
            a.document = analysed;
            let order = s.cx.options.choice(&crate::options::table::ELEMENT_ORDER);
            for mesh in &mut a.meshes {
                mesh.order = crate::analysis::ElementOrder::ALL[order];
            }
        }
        s.load_with_snapshot(doc, None);
        s.begin_in_units(units);
        s.cx.analysis.adopt = true;
        let id = self.insert(s);
        self.sync_analyses();
        self.holder_mut().cx.doc.mark_saved();
        self.holder_mut().run("ana_part");
        id
    }

    /// Brings what every open analysis knows of its part up to date, and
    /// asks for a part that is not open. Cheap when nothing changed;
    /// `sync_products` calls it.
    pub(super) fn sync_analyses(&mut self) {
        let analyses: Vec<usize> = (0..self.docs.len())
            .filter(|&i| self.docs[i].session.is_analysis())
            .collect();
        if analyses.is_empty() {
            return;
        }
        let open: Vec<Link> = (self.docs.iter())
            .filter_map(|e| analysed_link(&e.session))
            .collect();
        for i in analyses {
            let s = &self.docs[i].session;
            let link = s.cx.doc.analysis().and_then(|a| a.document.clone());
            let part = link.as_ref().and_then(|l| self.index_permanent(&l.id));
            let part = part.filter(|&p| analysed_link(&self.docs[p].session).is_some());
            let mut missing = None;
            if let (Some(link), None) = (&link, part) {
                self.look_for_from(self.docs[i].session.location.clone(), link);
                missing = self.not_found_at(&link.id).map(str::to_owned);
            }
            let known = self.docs[i].session.cx.analysis.source.as_ref();
            let current = part.map(|p| {
                let s = &self.docs[p].session;
                (s.cx.doc.meta.id.as_str(), (s.serial(), s.generation))
            });
            // Another document is chosen: what was said of the old one goes.
            let own = &self.docs[i].session.cx;
            let wanted = own.doc.analysis().filter(|_| !own.analysis.adopt);
            let wanted = wanted.map_or_else(Vec::new, |a| a.simpler.clone());
            let is_simpler = known.is_none_or(|k| k.simpler.wanted == wanted);
            let changed = known.map(|k| (k.link.id.as_str(), k.key)) != current || !is_simpler;
            // Painted, shown or hidden: the studies are not asked anew.
            let looked_at = known.zip(part).filter(|&(k, p)| {
                let same = current.is_some_and(|(id, _)| id == k.link.id);
                same && changed && is_simpler && k.is_only_looked_at(&self.docs[p].session)
            });
            let looked_at = looked_at.and_then(|(_, p)| Some((current?.1, self.designs_below(p))));
            let changed = changed && looked_at.is_none();
            let source = part
                .filter(|_| changed)
                .and_then(|p| self.analysis_source(p, known))
                .map(|s| match own.doc.analysis() {
                    Some(a) if !own.analysis.adopt => s.ready_for(a, |id| {
                        self.index_permanent(id).map(|i| &self.docs[i].session)
                    }),
                    _ => s.made_simpler(&wanted),
                });
            let s = &mut self.docs[i].session;
            s.cx.analysis.missing = missing;
            if let (Some(now), Some(source)) = (looked_at, s.cx.analysis.source.as_mut()) {
                (source.key, source.designs) = now;
            }
            let listed = s.cx.analysis.open != open;
            if listed {
                s.cx.analysis.open = open.clone();
            }
            if changed {
                s.cx.analysis.source = source;
                let listed = s.adopt_bodies();
                s.analysis_source_changed();
                if listed && s.active.is_none() {
                    // Another document was chosen: what touches in it is
                    // found with the next dialog.
                    s.run("ana_find");
                }
            } else if listed {
                // The Part list of a running New Analysis follows.
                if let Some(cmd) = s.active.as_mut() {
                    cmd.sync(&mut s.cx);
                }
            }
            s.follow_welds();
        }
    }

    /// What an analysis knows of open document `i`; `known`: what it knew before.
    pub(super) fn analysis_source(&self, i: usize, known: Option<&Source>) -> Option<Source> {
        let s = &self.docs[i].session;
        let link = analysed_link(s)?;
        let part = |id: &str| self.index_permanent(id).map(|i| &self.docs[i].session);
        let mut source = match link.kind {
            LinkKind::Part => {
                let known = known.filter(|k| k.link.id == link.id);
                Source::again(s, link, known)
            }
            LinkKind::Product => Source::of_product(s, link, &s.assembly.origins, part),
            LinkKind::Analysis => return None,
        };
        source.designs = self.designs_below(i);
        source.welds = s.weld_forms();
        Some(source)
    }
}

/// The link to the document of `s` when it can be analysed: a part or a
/// product.
fn analysed_link(s: &Session) -> Option<Link> {
    let doc = &s.cx.doc;
    let kind = match () {
        _ if doc.is_part() => LinkKind::Part,
        _ if doc.is_product() => LinkKind::Product,
        _ => return None,
    };
    Some(link_of(s, kind))
}
