// SPDX-License-Identifier: AGPL-3.0-or-later
//! The workspace's file management commands (docs/design/file-management.md):
//! New From, and later Save Management, Send To and the Desk.

use super::*;
use crate::file_management::{DocRow, LinkRow, Order, RowState};
use crate::product;

impl Workspace {
    /// File > New From: the document in `text` becomes a new document of its
    /// own: a new permanent id, `origin` set to the old one, a fresh name
    /// (Part3, Product2, ...), no file, unsaved. Properties are copied.
    /// False, with the notice of the reading, when `text` is not a
    /// valid document.
    pub(crate) fn new_from(&mut self, text: &str) -> bool {
        let start = self.untouched_start();
        let mut s = self.fresh_session();
        if !s.opened(text, None) {
            self.holder_mut().take_notice_of(&mut s);
            return false;
        }
        let name = if s.cx.doc.is_product() {
            self.products_made += 1;
            format!("Product{}", self.products_made)
        } else if s.cx.doc.is_drawing() {
            self.drawings_made += 1;
            format!("Drawing{}", self.drawings_made)
        } else if s.cx.doc.is_analysis() {
            self.analyses_made += 1;
            format!("Analysis{}", self.analyses_made)
        } else if s.cx.doc.is_design_loop() {
            self.graphs_made += 1;
            format!("Graph{}", self.graphs_made)
        } else {
            self.parts_made += 1;
            format!("Part{}", self.parts_made)
        };
        s.cx.doc.meta = s.cx.doc.meta.as_copy();
        s.cx.doc.meta.revision = None;
        s.cx.doc.state.name = name;
        s.cx.doc.mark_unsaved();
        if s.is_product() {
            self.forget_not_found();
        }
        self.insert(s);
        self.retire_start(start);
        true
    }
}

/// The links a product, drawing or analysis document holds.
pub(super) fn links_of(doc: &crate::doc::Document) -> Vec<product::Link> {
    if let Some(p) = doc.product() {
        p.documents.clone()
    } else {
        // Of a size or a version the document it is made from.
        let mut out: Vec<product::Link> = Vec::new();
        for l in doc.shown_links() {
            let l = super::variants::to_document(l);
            if !out.iter().any(|o| o.id == l.id) {
                out.push(l);
            }
        }
        out
    }
}

fn link_kind(kind: product::LinkKind) -> &'static str {
    match kind {
        product::LinkKind::Part => "part",
        product::LinkKind::Product => "product",
        product::LinkKind::Analysis => "analysis",
    }
}

/// Renames the `Source::Document` ids of `list` (and of the components of its
/// own below) from `old` to `new`.
fn retarget(list: &mut [product::Component], old: &str, new: &str) -> usize {
    let mut n = 0;
    for c in list {
        match &mut c.source {
            product::Source::Document(id) if id == old => {
                *id = new.to_owned();
                n += 1;
            }
            product::Source::Component { components, .. } => n += retarget(components, old, new),
            _ => {}
        }
    }
    n
}

impl Workspace {
    /// Fills `cx.files` of the active document before a file management
    /// dialog opens: the open documents and the link graph of the active one.
    pub(crate) fn feed_file_management(&mut self) {
        let Some(active) = self.active_document() else {
            return;
        };
        let docs: Vec<DocRow> = self
            .docs
            .iter()
            .map(|e| DocRow {
                doc: e.id,
                name: e.session.cx.doc.state.name.clone(),
                kind: DocumentKind::of(&e.session.cx.doc).key(),
                state: match (&e.session.location, e.session.cx.doc.is_modified()) {
                    (None, _) => RowState::New,
                    (Some(_), true) => RowState::Modified,
                    (Some(_), false) => RowState::Unmodified,
                },
                path: e.session.location.clone(),
                id: e.session.cx.doc.meta.id.clone(),
            })
            .collect();
        let mut links = Vec::new();
        let mut seen = vec![active];
        self.walk_links(active, 0, &mut seen, &mut links);
        let bridge = &mut self.holder_mut().cx.files;
        bridge.docs = docs;
        bridge.links = links;
        bridge.active = Some(active);
        bridge.orders.clear();
    }

    fn walk_links(
        &self,
        doc: DocumentId,
        depth: usize,
        seen: &mut Vec<DocumentId>,
        out: &mut Vec<LinkRow>,
    ) {
        let Some(i) = self.index(doc) else { return };
        for l in links_of(&self.docs[i].session.cx.doc) {
            let target = self.index_permanent(&l.id).map(|t| self.docs[t].id);
            out.push(LinkRow {
                depth,
                parent: doc,
                name: l.name.clone(),
                kind: link_kind(l.kind),
                id: l.id.clone(),
                hint: l.path.clone(),
                target,
            });
            if let Some(t) = target.filter(|t| !seen.contains(t)) {
                seen.push(t);
                self.walk_links(t, depth + 1, seen, out);
            }
        }
    }

    /// Carries out what a file management dialog ordered (Save Management,
    /// Send To, Desk). Called between events.
    pub(crate) fn apply_file_management(&mut self) {
        let mut orders = Vec::new();
        for e in &mut self.docs {
            orders.append(&mut e.session.cx.files.orders);
        }
        orders.append(&mut self.blank.cx.files.orders);
        for order in orders {
            match order {
                Order::Save(saves) => {
                    for (doc, location, new) in saves {
                        self.queue_save(doc, location, new);
                    }
                }
                Order::SendTo {
                    docs,
                    directory,
                    packed,
                } => self.send_to(&docs, &directory, packed),
                Order::Find { parent, id } => {
                    let Some(i) = self.index(parent) else {
                        continue;
                    };
                    let location = self.docs[i].session.location.clone();
                    if let Some(l) = links_of(&self.docs[i].session.cx.doc)
                        .into_iter()
                        .find(|l| l.id == id)
                    {
                        self.look_again(location, &l);
                    }
                }
                Order::Open(doc) => {
                    self.activate_document(doc);
                }
                Order::Replace {
                    parent,
                    id,
                    with,
                    force: _,
                } => self.replace_link(parent, &id, with),
                Order::Isolate { parent, id } => self.isolate_document(parent, &id),
                Order::FindMissing => self.find_missing(),
                Order::NewIdentity(docs) => {
                    for doc in docs {
                        if let Some(i) = self.index(doc) {
                            self.docs[i].session.take_new_identity();
                        }
                    }
                }
            }
        }
        self.keep_file_dialog();
    }

    /// Points link `id` of `parent` to the open document `with`: the link
    /// and the components that were instances of the old document.
    fn replace_link(&mut self, parent: DocumentId, id: &str, with: DocumentId) {
        let (Some(i), Some(w)) = (self.index(parent), self.index(with)) else {
            return;
        };
        let s = &self.docs[w].session;
        let kind = match DocumentKind::of(&s.cx.doc).key() {
            "part" => product::LinkKind::Part,
            "product" => product::LinkKind::Product,
            "analysis" => product::LinkKind::Analysis,
            _ => {
                self.holder_mut().error = Some("err_desk_replace_kind");
                return;
            }
        };
        let new = product::Link {
            id: s.cx.doc.meta.id.clone(),
            kind,
            name: s.cx.doc.state.name.clone(),
            part_number: None,
            path: s.location.clone(),
            revision: None,
            extra: Default::default(),
        };
        let holds = &self.docs[i].session;
        if !links_of(&holds.cx.doc).iter().any(|l| l.id == id) || holds.cx.read_only.is_some() {
            return;
        }
        // An assembly is made of parts and products.
        if holds.cx.doc.is_product() && kind == product::LinkKind::Analysis {
            self.holder_mut().error = Some("err_desk_replace_kind");
            return;
        }
        let doc = &mut self.docs[i].session.cx.doc;
        doc.checkpoint();
        if let Some(p) = doc.product_mut() {
            retarget(&mut p.components, id, &new.id);
            p.documents.retain(|l| l.id != id && l.id != new.id);
            p.documents.push(new);
        } else if let Some(d) = doc.drawing_mut() {
            d.replace_link(id, new);
        } else if let Some(l) = doc.shown_links_mut().iter_mut().find(|l| l.id == id) {
            *l = new;
        }
        // Its path hint is relative to the file of the document.
        if let Some(location) = self.docs[i].session.location.clone() {
            if self.docs[i].session.cx.doc.is_product() {
                self.update_paths(i, &location);
            } else {
                self.update_shown_paths(i, &location);
            }
        }
        self.sync_products();
        self.docs[i].session.refresh();
    }

    /// Edit > Links, Isolate: the views of a drawing keep what they show and
    /// forget document `id`.
    fn isolate_document(&mut self, parent: DocumentId, id: &str) {
        let Some(i) = self.index(parent) else { return };
        let session = &mut self.docs[i].session;
        if !session.cx.doc.is_drawing() || session.cx.read_only.is_some() {
            return;
        }
        session.cx.doc.checkpoint();
        if let Some(d) = session.cx.doc.drawing_mut() {
            d.isolate_link(id);
        }
        session.refresh();
    }

    /// Reads the linked documents that are not open, all the way down, for a
    /// dialog that waits for them.
    fn find_missing(&mut self) {
        let Some(active) = self.active_document() else {
            return;
        };
        let mut links = Vec::new();
        self.walk_links(active, 0, &mut vec![active], &mut links);
        for l in links.into_iter().filter(|l| l.target.is_none()) {
            let Some(i) = self.index(l.parent) else {
                continue;
            };
            let location = self.docs[i].session.location.clone();
            let link = links_of(&self.docs[i].session.cx.doc)
                .into_iter()
                .find(|x| x.id == l.id);
            if let Some(link) = link {
                self.look_again(location, &link);
            }
        }
    }

    /// While a dialog lists the documents and one was opened or closed, it
    /// gets the list as it is now.
    fn keep_file_dialog(&mut self) {
        let listed = self.holder().cx.files.docs.len();
        let shown = self.holder().active_id();
        if shown.is_some_and(crate::file_management::is_dialog_command) && listed != self.docs.len()
        {
            self.feed_file_management();
            self.holder_mut().sync_active();
        }
    }

    /// Queues the save of document `doc`.
    fn queue_save(&mut self, doc: DocumentId, location: Option<String>, new: bool) {
        self.assembly_queue_save(doc, location, new);
    }

    /// File > Send To > Directory: writes a copy of each of `docs` into
    /// `directory` under the name given, the ids kept and the links of the
    /// copies pointing to each other by their new names. The open documents
    /// are not touched. `packed`: the copies in one ZIP file, named after
    /// the first document, instead of the folder.
    fn send_to(&mut self, docs: &[(DocumentId, String)], directory: &str, packed: bool) {
        // Link id -> the name its document gets in the folder.
        let names: Vec<(String, String)> = docs
            .iter()
            .filter_map(|(d, n)| {
                Some((
                    self.docs[self.index(*d)?].session.cx.doc.meta.id.clone(),
                    n.clone(),
                ))
            })
            .collect();
        let mut files = Vec::new();
        for (d, name) in docs {
            let Some(i) = self.index(*d) else { continue };
            let mut doc = self.docs[i].session.cx.doc.clone();
            let rewrite = |links: &mut Vec<product::Link>| {
                for l in links.iter_mut() {
                    if let Some((_, file)) = names.iter().find(|(id, _)| *id == l.id) {
                        l.path = Some(file.clone());
                        l.name = file
                            .rsplit_once('.')
                            .map_or(file.as_str(), |s| s.0)
                            .to_owned();
                    }
                }
            };
            if let Some(p) = doc.product_mut() {
                rewrite(&mut p.documents);
            }
            if let Some(dr) = doc.drawing_mut() {
                rewrite(&mut dr.documents);
            }
            doc.meta.record_save(crate::platform::now_utc());
            files.push((name.clone(), doc.to_json()));
        }
        if files.is_empty() {
            return;
        }
        let n = files.len();
        let request = if packed {
            let first = files[0].0.as_str();
            let entries: Vec<(&str, &[u8])> = files
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_bytes()))
                .collect();
            FileRequest::Export {
                name: first.rsplit_once('.').map_or(first, |s| s.0).to_owned(),
                extension: "zip",
                bytes: crate::export::zip::write_stored(&entries),
            }
        } else {
            for (name, _) in &mut files {
                *name = crate::file_management::join(directory, name);
            }
            FileRequest::WriteFiles { files }
        };
        let h = self.holder_mut();
        h.cx.file_request = Some(request);
        // Where the packed file goes is still to be asked.
        if !packed {
            h.cx.note = Some(("note_sent_to", n.to_string()));
            h.take_note();
        }
    }
}
