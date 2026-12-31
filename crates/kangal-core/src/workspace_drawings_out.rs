// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > All Drawings (docs/design/hand-over.md, "All drawings in one
//! run"): the drawings of a product and of all below it, those open, those
//! in the vault and those beside the document, brought up to date on a copy
//! and written in one go. One that fails is named and the rest go on.

use super::own_parts::files;
use super::vault_ops::papers::Released;
use super::Workspace;
use crate::command::FileRequest;
use crate::doc::Document;
use crate::drawing_display::title_values;
use crate::drawing_paper::{dxf_sheet, paper, renew, stamped, Faults, Stamp};
use crate::drawing_session::view_out_of_date;
use crate::drawing_source::Sources;
use crate::drawings_out::{table, Bridge, Found, From, Order, Outcome};
use crate::export::names::Names;
use crate::i18n::{tr, Lang};
use crate::name::ending;
use crate::product::{Component, Source};
use crate::progress;
use kangal_vault::State;

fn en(key: &'static str) -> &'static str {
    tr(Lang::En, key)
}

/// A drawing about to be written.
struct Ready {
    doc: Document,
    sources: Sources,
    stamp: Option<Stamp>,
}

impl Workspace {
    /// Lists the drawings for the dialog about to open. Those in the folder
    /// of the document come once the front end has read it.
    pub(super) fn feed_drawings_out(&mut self) {
        let mut out = Bridge {
            wanted: self.documents_below(),
            ..Bridge::default()
        };
        for e in &self.docs {
            let doc = &e.session.cx.doc;
            add(&mut out, doc, From::Open, None);
        }
        for (label, text) in self.vault_drawings(&out.wanted) {
            if let Ok(doc) = Document::read(&text) {
                add(&mut out, &doc, From::Vault(label), Some(&text));
            }
        }
        let folder = self.active.and_then(|i| {
            let at = self.docs[i].session.location.as_deref()?;
            crate::product::folder_of(at).map(str::to_owned)
        });
        let holder = self.holder_mut();
        holder.cx.drawings_out = out;
        if let Some(folder) = folder.filter(|_| crate::platform::file_backup()) {
            holder.cx.file_request = Some(FileRequest::DrawingsBeside { folder });
        }
    }

    /// The document in front and all it is made of, each once.
    fn documents_below(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let Some(i) = self.active else {
            return out;
        };
        let doc = &self.docs[i].session.cx.doc;
        out.push((doc.meta.id.clone(), doc.state.name.clone()));
        let mut next = 0;
        while let Some((id, _)) = out.get(next).cloned() {
            next += 1;
            let Some(k) = self.index_permanent(&id) else {
                continue;
            };
            let Some(p) = self.docs[k].session.cx.doc.product() else {
                continue;
            };
            for id in used(&p.components) {
                if out.iter().any(|(known, _)| known == id) {
                    continue;
                }
                let open = self.index_permanent(id);
                let name = match open {
                    Some(k) => self.docs[k].session.cx.doc.state.name.clone(),
                    None => p.link(id).map_or(String::new(), |l| l.name.clone()),
                };
                out.push((id.to_owned(), name));
            }
        }
        out
    }

    /// Carries out a `FileRequest::DrawingsBeside` with the front end's file
    /// access, as [`Workspace::read_own_parts`] does; gives how many drawings
    /// of what is asked for were found there.
    pub fn read_drawings(
        &mut self,
        folder: &str,
        mut read: impl FnMut(&str) -> Option<String>,
        list: impl FnMut(&str) -> Vec<String>,
    ) -> usize {
        let mut out = std::mem::take(&mut self.holder_mut().cx.drawings_out);
        let before = out.found.len();
        for location in files(folder, &format!(".{}", ending::DRAWING), list) {
            let Some(text) = read(&location) else {
                continue;
            };
            if let Ok(doc) = Document::read(&text) {
                add(&mut out, &doc, From::File(location), Some(&text));
            }
        }
        let more = out.found.len() - before;
        let holder = self.holder_mut();
        holder.cx.drawings_out = out;
        holder.sync_active();
        more
    }

    /// Writes the drawings a dialog chose and hands them out.
    pub(super) fn apply_drawings_out(&mut self) {
        let orders = self.docs.iter_mut();
        let mut orders = orders.filter_map(|e| e.session.cx.drawings_out.order.take());
        let Some(order) = orders.next() else {
            return;
        };
        let bridge = self.holder().cx.drawings_out.clone();
        let (files, rows) = self.write_drawings(&bridge, &order);
        let holder = self.holder_mut();
        if !files.is_empty() {
            holder.cx.file_request = Some(FileRequest::ExportFiles { files });
        }
        holder.cx.drawings_out.result = Some(rows);
        holder.sync_active();
    }

    #[allow(clippy::type_complexity)]
    fn write_drawings(
        &mut self,
        bridge: &Bridge,
        order: &Order,
    ) -> (Vec<(String, Vec<u8>)>, Vec<Outcome>) {
        let mut names = Names::default();
        // The table is there whatever the drawings are called.
        let list = names.free("Drawings", "csv");
        let (mut files, mut rows) = (Vec::new(), Vec::new());
        let chosen = bridge.found.iter().filter(|f| order.ids.contains(&f.id));
        let chosen: Vec<&Found> = chosen.collect();
        for (k, f) in chosen.iter().enumerate() {
            if let Some(p) = progress::current() {
                p.step("progress_drawings", &f.name, k, chosen.len());
            }
            let mut row = Outcome {
                shows: f.shows.join("; "),
                drawing: f.name.clone(),
                ..Outcome::default()
            };
            if progress::cancelled() {
                row.missing.push(en("dwo_stopped").to_owned());
            } else {
                let made = self.write_drawing(f, order, &mut names, &mut row);
                match made {
                    Ok(made) => files.extend(made),
                    Err(why) => {
                        row.files.clear();
                        row.missing.push(en("dwo_failed").replace("{}", &why));
                    }
                }
            }
            rows.push(row);
        }
        for name in bridge.without() {
            rows.push(Outcome {
                shows: name.to_owned(),
                missing: vec![en("dwo_none").to_owned()],
                ..Outcome::default()
            });
        }
        if !files.is_empty() {
            files.push((list, table(&rows).into_bytes()));
        }
        (files, rows)
    }

    /// Drawing `f` as it is where it was found, and what it can show.
    fn ready(&self, f: &Found) -> Result<Ready, String> {
        let gone = || en("dwo_gone").to_owned();
        let Some(text) = &f.text else {
            let i = self.index_permanent(&f.id).ok_or_else(gone)?;
            let cx = &self.docs[i].session.cx;
            return Ok(Ready {
                doc: cx.doc.clone(),
                sources: cx.drawing.clone(),
                stamp: Stamp::of(cx),
            });
        };
        let doc = Document::read(text).map_err(|e| e.text(Lang::En))?;
        let sources = self.sources_for(&doc);
        Ok(Ready {
            doc,
            sources,
            stamp: None,
        })
    }

    fn write_drawing(
        &mut self,
        f: &Found,
        order: &Order,
        names: &mut Names,
        row: &mut Outcome,
    ) -> Result<Vec<(String, Vec<u8>)>, String> {
        let mut r = self.ready(f)?;
        let mut kept: Option<Released> = None;
        if let From::Vault(label) = &f.from {
            r.stamp = self.stamp_of_iteration(&f.id, label);
        }
        let released = r.stamp.as_ref().filter(|s| s.state == State::Released);
        if let Some(letter) = released.map(|s| s.revision.clone()) {
            // What was approved is what goes out.
            kept = self.released_paper(&f.id, &letter).ok();
        }
        if let (Some(stamp), Some(kept)) = (&mut r.stamp, &kept) {
            stamp.released = Some((kept.by.clone(), kept.day.clone()));
        }
        self.bring_up_to_date(&mut r, row);
        let values = |id| title_values(&stamped(&r.doc, r.stamp.as_ref()), &r.sources, id);
        let d = r.doc.drawing().ok_or_else(|| en("dwo_gone").to_owned())?;
        let values = values(d.active_sheet).unwrap_or_default();
        let of = |key: &str| values.get(key).map_or("", |v| v.trim());
        let mut stem = match of("DrawingNumber") {
            "" => r.doc.state.name.clone(),
            number => number.to_owned(),
        };
        if !of("Revision").is_empty() {
            stem = format!("{stem}_{}", of("Revision"));
        }
        let not_made = || en("dwo_not_made").to_owned();
        let mut out = Vec::new();
        if order.pdf {
            let bytes = match kept {
                Some(kept) => kept.pdf,
                None => paper(&r.doc, &r.sources, r.stamp.as_ref()).ok_or_else(not_made)?,
            };
            out.push((names.free(&stem, "pdf"), bytes));
        }
        if order.dxf {
            let mut drawn = 0;
            for s in &d.sheets {
                let made = dxf_sheet(&r.doc, &r.sources, s.id, r.stamp.as_ref());
                let (bytes, lines) = made.ok_or_else(not_made)?;
                drawn += lines;
                out.push((names.free(&format!("{stem}_{}", s.name), "dxf"), bytes));
            }
            if drawn > 0 {
                let text = tr(Lang::En, "note_dxf_drawn").replace("{}", &drawn.to_string());
                row.missing.push(text);
            }
        }
        row.files = out.iter().map(|f| f.0.clone()).collect();
        Ok(out)
    }

    /// Projects what is behind again, on the copy only, and says in `row`
    /// what was not as it should be. A Released drawing is left as it was
    /// approved.
    fn bring_up_to_date(&self, r: &mut Ready, row: &mut Outcome) {
        let Some(d) = r.doc.drawing() else {
            return;
        };
        let was = Faults::of(d, &r.sources);
        let released = r.stamp.as_ref().is_some_and(|s| s.state == State::Released);
        let behind = d.views().filter(|v| view_out_of_date(&r.sources, v));
        let behind: Vec<_> = behind.map(|v| v.id).collect();
        if !behind.is_empty() {
            let key = if released {
                "dwo_released_behind"
            } else {
                "dwo_behind"
            };
            row.missing.push(en(key).to_owned());
        }
        if !was.absent.is_empty() {
            let names = was.absent.join(", ");
            row.missing.push(en("drw_out_absent").replace("{}", &names));
        }
        if let (false, Some(d)) = (released, r.doc.drawing_mut()) {
            renew(&r.sources, d, behind);
        }
        let now = r.doc.drawing().map(|d| Faults::of(d, &r.sources));
        let now = now.unwrap_or_default();
        for (n, key) in [(now.lost, "drw_out_lost"), (now.apart, "drw_out_apart")] {
            if n > 0 {
                row.missing.push(en(key).replace("{}", &n.to_string()));
            }
        }
        if r.stamp.is_some() && !released {
            row.missing.push(en("dwo_not_released").to_owned());
        }
    }
}

/// The documents `list` is made of, without what is switched off.
fn used(list: &[Component]) -> Vec<&str> {
    let mut out = Vec::new();
    for c in list.iter().filter(|c| !c.off) {
        match &c.source {
            Source::Document(id) => out.push(id.as_str()),
            Source::Component { components, .. } => out.extend(used(components)),
        }
    }
    out
}

/// Adds drawing `doc` to the list when it shows what is asked for, or is
/// itself what is in front; the first place it was found at counts.
fn add(out: &mut Bridge, doc: &Document, from: From, text: Option<&String>) {
    let Some(d) = doc.drawing() else {
        return;
    };
    let id = &doc.meta.id;
    if out.found.iter().any(|f| f.id == *id) {
        return;
    }
    let shows =
        |(w, _): &&(String, String)| w == id || d.views().any(|v| v.source.as_ref() == Some(w));
    let shows: Vec<String> = out
        .wanted
        .iter()
        .filter(shows)
        .map(|w| w.1.clone())
        .collect();
    if !shows.is_empty() {
        out.found.push(Found {
            id: id.clone(),
            name: doc.state.name.clone(),
            shows,
            from,
            text: text.cloned(),
        });
    }
}
