// SPDX-License-Identifier: AGPL-3.0-or-later
//! Variants of the open documents (docs/design/product-versions.md): the part
//! as a row of its table makes it, a version of a product. One for all that
//! show the same; made when something shows it, made again when its document
//! changed, dropped when nothing shows it any more.

use super::{Entry, Workspace};
use crate::doc::Document;
use crate::params::ParamRef;
use crate::product::{Component, Link};
use crate::variant::{document_of, is_variant, Lost, Which};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// A drawing offers the versions of a product up to this many.
const OFFERED: usize = 50;
/// Between the name of a document and that of its variant.
const BETWEEN: &str = " \u{b7} ";

#[derive(Default)]
pub(super) struct State {
    /// What each variant was made from, as its document stood.
    made: HashMap<String, (u64, u64)>,
    /// Those that cannot be made, and why.
    lost: HashMap<String, Lost>,
    /// What the open documents offer, as each stood when it was looked at.
    offered: HashMap<String, ((u64, u64), Arc<Vec<Which>>)>,
}

/// A variant something shows.
#[derive(Clone, PartialEq)]
struct Wanted {
    document: String,
    which: Which,
}

fn want(out: &mut Vec<Wanted>, document: &str, which: Which) {
    let known = |w: &Wanted| w.document == document && w.which.same(&which);
    if !out.iter().any(known) {
        out.push(Wanted {
            document: document.to_owned(),
            which,
        });
    }
}

/// What the components of a product show.
fn of_components(list: &[&Component], out: &mut Vec<Wanted>) {
    for c in list.iter().filter(|c| !c.off) {
        if let (Some(document), Some(which)) = (c.document(), &c.which) {
            want(out, document, which.clone());
        }
    }
}

/// The rows and versions a document has.
fn offered_by(doc: &Document) -> Vec<Which> {
    let mut out = Vec::new();
    for t in &doc.state.parameters.tables {
        // A row that a formula chooses is not chosen here.
        if doc.is_part() && doc.driver_of(&ParamRef::User(t.row)).is_none() {
            out.extend((t.rows_named().into_iter()).map(|(row, name)| Which::Row {
                table: t.id,
                row,
                name,
            }));
        }
    }
    if let Some(v) = doc.versions() {
        out.extend(v.list.iter().map(|v| Which::Version {
            id: v.id,
            name: v.name.clone(),
        }));
    }
    out
}

/// `link` to a variant as the link to the document it is made from: that is
/// the one with a file.
pub(super) fn to_document(link: &Link) -> Link {
    let mut out = link.clone();
    if is_variant(&link.id) {
        out.id = document_of(&link.id).to_owned();
        out.part_number = None;
        if let Some((name, _)) = link.name.rsplit_once(BETWEEN) {
            out.name = name.to_owned();
        }
    }
    out
}

impl Workspace {
    /// Why the variant `id` is not there, if it cannot be made.
    pub(super) fn lost_variant(&self, id: &str) -> Option<Lost> {
        self.variants.lost.get(id).copied()
    }

    /// The place of what component `c` shows: its document, or the variant
    /// of it. None when that is not open or not there.
    pub(super) fn index_shown(&self, c: &Component) -> Option<usize> {
        self.index_permanent(&c.shown_id()?)
    }

    /// What the drawings that are open show or may show.
    fn wanted_in_drawings(&self, out: &mut Vec<Wanted>) {
        let active = self.active().map(|s| s.cx.doc.meta.id.as_str());
        for e in &self.docs {
            let doc = &e.session.cx.doc;
            if !doc.is_drawing() {
                continue;
            }
            let shown = doc.shown_links().iter().map(|l| l.id.as_str());
            let last = e.session.cx.drawing.last.as_deref();
            for id in shown.chain(active).chain(last) {
                let Some(source) = self.document_open(document_of(id)) else {
                    continue;
                };
                for v in source.versions().iter().flat_map(|v| &v.list).take(OFFERED) {
                    let which = Which::Version {
                        id: v.id,
                        name: v.name.clone(),
                    };
                    want(out, document_of(id), which);
                }
            }
        }
    }

    fn document_open(&self, id: &str) -> Option<&Document> {
        let found = self.docs.iter().find(|e| e.session.cx.doc.meta.id == id);
        found.map(|e| &e.session.cx.doc)
    }

    /// Tells every product what the documents of its components offer.
    fn tell_choices(&mut self) {
        let offered = &mut self.variants.offered;
        let open = |id: &String| self.docs.iter().any(|e| e.session.cx.doc.meta.id == *id);
        offered.retain(|id, _| open(id));
        for e in &self.docs {
            let s = &e.session;
            let stands = (s.serial(), s.generation);
            let id = &s.cx.doc.meta.id;
            if offered.get(id).is_none_or(|o| o.0 != stands) {
                let now = offered_by(&s.cx.doc);
                let same = offered.get(id).filter(|o| *o.1 == now);
                let all = same.map_or_else(|| Arc::new(now), |o| o.1.clone());
                offered.insert(id.clone(), (stands, all));
            }
        }
        for e in &mut self.docs {
            let cx = &mut e.session.cx;
            let Some(p) = cx.doc.product() else {
                continue;
            };
            let of = |id: &str| Some((id.to_owned(), offered.get(id)?.1.clone()));
            let all = p.document_ids().into_iter().filter_map(of);
            let choices: BTreeMap<_, _> = all.filter(|c| !c.1.is_empty()).collect();
            if cx.constraints.choices != choices {
                cx.constraints.choices = choices;
                if let Some(cmd) = e.session.active.as_mut() {
                    cmd.sync(&mut e.session.cx);
                }
            }
        }
    }

    /// Runs the constraints of the products in which a version or a size was
    /// chosen, as part of the step that chose it. Where all hold, nothing
    /// moves: a version chosen again stands as it stood.
    pub(super) fn settle_versions(&mut self) {
        let mut moved = false;
        for e in &mut self.docs {
            let s = &mut e.session;
            if !std::mem::take(&mut s.cx.constraints.settle)
                || !s.cx.constraints.status.needs_update
            {
                continue;
            }
            let depth = s.cx.doc.undo_depth();
            if let Err(why) = crate::asm_update::update(&mut s.cx) {
                s.error = Some(why);
            }
            if s.cx.doc.undo_depth() > depth && depth > 0 {
                s.cx.doc.fold_undo_since(depth - 1);
            }
            s.refresh();
            moved = true;
        }
        if moved {
            self.sync_products_only();
        }
    }

    /// Brings the variants in line with what shows them and with the
    /// documents they are of.
    pub(super) fn sync_variants(&mut self) {
        self.tell_choices();
        let mut wanted = Vec::new();
        for e in &self.docs {
            if let Some(p) = e.session.cx.doc.product() {
                of_components(&p.all(), &mut wanted);
            }
        }
        self.wanted_in_drawings(&mut wanted);
        if wanted.is_empty() && self.docs.variants.is_empty() {
            return;
        }
        let mut ids: Vec<String> = Vec::new();
        self.variants.lost.clear();
        // A version of a product may show variants itself: the list grows.
        let mut next = 0;
        while let Some(w) = wanted.get(next).cloned() {
            next += 1;
            let id = w.which.id_of(&w.document);
            if let Some(doc) = self.make_variant(&w, &id) {
                if let Some(p) = doc.product() {
                    of_components(&p.all(), &mut wanted);
                }
                ids.push(id);
            }
        }
        let shown = |id: &str| ids.iter().any(|i| i == id);
        let variants = &mut self.docs.variants;
        variants.retain(|e| shown(&e.session.cx.doc.meta.id));
        self.variants.made.retain(|id, _| shown(id));
    }

    /// The document of variant `id`, made again if its source changed; none
    /// when that is not open or has no such variant.
    fn make_variant(&mut self, w: &Wanted, id: &str) -> Option<&Document> {
        let mut own = self.docs.iter();
        let source = own.find(|e| e.session.cx.doc.meta.id == w.document)?;
        let source = &source.session;
        // Parts still computed beside are shown once they are whole.
        let stood = (source.serial(), source.generation);
        let there = |e: &Entry| e.session.cx.doc.meta.id == id;
        let at = self.docs.variants.iter().position(there);
        if let Some(k) = at.filter(|_| self.variants.made.get(id) == Some(&stood)) {
            return Some(&self.docs.variants[k].session.cx.doc);
        }
        let mut doc = match w.which.made(&source.cx.doc) {
            Ok(doc) => doc,
            Err(why) => {
                self.variants.lost.insert(id.to_owned(), why);
                return None;
            }
        };
        let name = w.which.renamed(&source.cx.doc);
        let name = name.as_ref().unwrap_or(&w.which).name();
        doc.state.name = format!("{}{BETWEEN}{name}", source.cx.doc.state.name);
        doc.mark_saved();
        let location = source.location.clone();
        self.variants.made.insert(id.to_owned(), stood);
        let k = match at {
            Some(k) => k,
            None => {
                let mut session = self.fresh_session();
                session.load_with_snapshot(doc.clone(), None);
                let id = self.next_id;
                self.next_id += 1;
                self.docs.variants.push(Entry { id, session });
                self.docs.variants.len() - 1
            }
        };
        let s = &mut self.docs.variants[k].session;
        s.location = location;
        if s.cx.doc.state != doc.state {
            s.cx.doc = doc;
            // Whatever the update mode: nobody presses Update in it.
            s.update.force = true;
            s.refresh();
        }
        Some(&self.docs.variants[k].session.cx.doc)
    }
}
