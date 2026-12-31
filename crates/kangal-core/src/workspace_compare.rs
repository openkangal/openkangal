// SPDX-License-Identifier: AGPL-3.0-or-later
//! The workspace side of comparing shapes (docs/design/shape-compare.md, "The
//! two sides"): the bodies of an open part or product, or of texts that are
//! not open, as the sides `shape_compare` works on. Texts are read into a
//! workspace of their own: nothing of the open documents changes.

use super::*;
use crate::compare_bridge::{Bridge, OpenDoc};
use crate::drawing_compare::{self, DrawingComparison};
use crate::i18n::tr;
use crate::shape_compare::{compare, Body, Comparison, Side};
use kangal_kernel::transform::Transform;

impl Workspace {
    /// Tells the dialog about to open which documents there are.
    pub(super) fn feed_compare(&mut self) {
        let row = |e: &Entry| {
            let doc = &e.session.cx.doc;
            let kind = DocumentKind::of(doc);
            let compared = [
                DocumentKind::Part,
                DocumentKind::Product,
                DocumentKind::Drawing,
            ];
            compared.contains(&kind).then(|| OpenDoc {
                doc: e.id,
                name: doc.state.name.clone(),
                kind: kind.key(),
            })
        };
        let docs = self.docs.iter().filter_map(row).collect();
        let active = self.active_document();
        self.holder_mut().cx.compare = Bridge {
            docs,
            active,
            ..Bridge::default()
        };
    }

    /// Does what a dialog asked the workspace for. A front end calls it with
    /// the button of a long operation, on the thread that runs it; what is
    /// left is done between events (`take_file_request`).
    pub fn carry_out_orders(&mut self) {
        self.apply_compare();
        self.apply_vault();
        self.apply_drawings_out();
        self.apply_product_file();
        self.apply_chain();
        self.apply_sheet_order();
        self.apply_middle_copy();
    }

    /// Compares the two open documents a dialog named.
    pub(super) fn apply_compare(&mut self) {
        let orders = self.docs.iter_mut();
        let mut orders = orders.filter_map(|e| e.session.cx.compare.order.take());
        let Some((old, new)) = orders.next() else {
            return;
        };
        if let Some(found) = self.compare_drawings(old, new) {
            return self.show_sheets(found);
        }
        let sides = [old, new].map(|d| -> Result<(usize, Side), String> {
            let i = self.index(d).ok_or_else(|| self.say("err_shc_closed"))?;
            let name = self.docs[i].session.cx.doc.state.name.clone();
            Ok((i, self.side_of(i, name)?))
        });
        let found = match sides {
            [Ok((i, a)), Ok((j, b))] => self.compare_sides(i, a, j, b),
            [Err(why), _] | [_, Err(why)] => Err(why),
        };
        self.show_comparison(found);
    }

    /// The two when both are drawings.
    fn compare_drawings(
        &self,
        old: DocumentId,
        new: DocumentId,
    ) -> Option<Result<Option<DrawingComparison>, String>> {
        let side = |d: DocumentId| {
            let cx = &self.docs[self.index(d)?].session.cx;
            drawing_compare::Side::of(&cx.doc, &cx.drawing, cx.doc.state.name.clone())
        };
        let (old, new) = (side(old)?, side(new)?);
        Some(Ok(drawing_compare::compare(&old, &new)))
    }

    /// [`Self::show_comparison`] for two drawings.
    pub(super) fn show_sheets(&mut self, found: Result<Option<DrawingComparison>, String>) {
        let result = match found {
            Ok(None) => return,
            Ok(Some(c)) => Ok(std::sync::Arc::new(c)),
            Err(why) => Err(why),
        };
        let h = self.holder_mut();
        h.cx.compare.sheets = Some(result);
        h.sync_active();
        h.generation += 1;
    }

    fn compare_sides(
        &self,
        i: usize,
        old: Side,
        j: usize,
        new: Side,
    ) -> Result<Option<Comparison>, String> {
        let kind = |k: usize| DocumentKind::of(&self.docs[k].session.cx.doc);
        if kind(i) != kind(j) {
            return Err(self.say("err_shc_kinds"));
        }
        Ok(compare(&old, &new))
    }

    /// Hands the dialog what was found; `Ok(None)`: it was cancelled, and
    /// what the dialog shows stays.
    pub(super) fn show_comparison(&mut self, found: Result<Option<Comparison>, String>) {
        let result = match found {
            Ok(None) => return,
            Ok(Some(c)) => Ok(std::sync::Arc::new(c)),
            Err(why) => Err(why),
        };
        let h = self.holder_mut();
        h.cx.compare.result = Some(result);
        h.sync_active();
        // What is drawn is another thing now.
        h.generation += 1;
    }

    pub(super) fn say(&self, key: &'static str) -> String {
        tr(self.holder().lang, key).to_owned()
    }

    /// The bodies of open document `i`, called `title`.
    pub(super) fn side_of(&self, i: usize, title: String) -> Result<Side, String> {
        let doc = &self.docs[i].session.cx.doc;
        let bodies = match DocumentKind::of(doc) {
            DocumentKind::Part => self.part_bodies(i),
            DocumentKind::Product => self.product_bodies(i),
            _ => return Err(self.say("err_shc_kind")),
        };
        let mut parts = vec![i];
        for b in &bodies {
            let k = self.index_permanent(&b.part);
            parts.extend(k.filter(|k| !parts.contains(k)));
        }
        // A sheet metal part shown flat is not the part.
        if parts.iter().any(|&k| self.docs[k].session.built_unfolded) {
            return Err(self.say("err_shc_unfolded"));
        }
        let mut notes: Vec<String> = parts.iter().flat_map(|&k| self.not_as_meant(k)).collect();
        if doc.is_product() {
            let missing = self.missing_of(i).into_iter();
            notes.extend(missing.map(|name| self.say("shc_not_found").replace("{name}", &name)));
        }
        Ok(Side {
            title,
            bodies,
            notes,
        })
    }

    fn part_bodies(&self, i: usize) -> Vec<Body> {
        let cx = &self.docs[i].session.cx;
        let own = cx.build.shapes.iter();
        // The other components of a part edited in its product are not its.
        let own = own.filter(|s| !crate::product::is_context_item(s.feature));
        let body = |s: &crate::build::Shape| Body {
            path: Vec::new(),
            part: cx.doc.meta.id.clone(),
            body: s.feature,
            name: cx
                .doc
                .feature(s.feature)
                .map_or(String::new(), |f| f.name.clone()),
            shape: s.clone(),
            at: Transform::identity(),
            hidden: cx.doc.hidden_in_set(s.feature),
        };
        own.map(body).collect()
    }

    fn product_bodies(&self, i: usize) -> Vec<Body> {
        let view = &self.docs[i].session.assembly;
        let pairs = view.shapes.iter().zip(&view.origins);
        let body = |(s, o): (&crate::build::Shape, &assembly::Origin)| {
            // A part of several bodies: which one is meant.
            let same = |p: &&assembly::Origin| p.path == o.path;
            let several = view.origins.iter().filter(same).count() > 1;
            let own = self.index_permanent(&o.part).filter(|_| several);
            let own = own.and_then(|k| self.docs[k].session.cx.doc.feature(o.body));
            Body {
                path: o.path.clone(),
                part: o.part.clone(),
                body: o.body,
                name: match own {
                    Some(f) => format!("{}\\{}", o.name, f.name),
                    None => o.name.clone(),
                },
                shape: s.clone(),
                at: o.at,
                hidden: o.hidden,
            }
        };
        pairs.map(body).collect()
    }

    /// What of document `k` is not shown as it should be.
    fn not_as_meant(&self, k: usize) -> Vec<String> {
        let s = &self.docs[k].session;
        let (doc, build) = (&s.cx.doc, &s.cx.build);
        let lang = self.holder().lang;
        let failed = build.errors.iter().filter_map(|(id, _)| {
            let name = doc.feature(*id).map_or("", |f| f.name.as_str());
            let why = build.error_text(lang, *id)?;
            Some(format!("{}, {name}: {why}", doc.state.name))
        });
        let mut out: Vec<String> = failed.collect();
        if s.needs_update() {
            out.push(
                self.say("shc_not_updated")
                    .replace("{name}", &doc.state.name),
            );
        }
        out
    }

    /// The bodies of the document `texts` begins with; the others are those
    /// it links to. `Ok(None)`: cancelled.
    pub(super) fn side_of_texts(
        &self,
        texts: &[String],
        title: String,
    ) -> Result<Option<Side>, String> {
        let ws = self.workspace_of_texts(texts)?;
        ws.map(|ws| ws.side_of(0, title)).transpose()
    }

    /// `texts` open in a workspace of their own, the first one in front.
    /// `Ok(None)`: cancelled.
    pub(super) fn workspace_of_texts(&self, texts: &[String]) -> Result<Option<Workspace>, String> {
        let lang = self.holder().lang;
        let mut ws = Workspace::empty();
        ws.blank.lang = lang;
        for (k, text) in texts.iter().enumerate() {
            let doc = match crate::doc::Document::read(text) {
                Ok(doc) => doc,
                Err(e) if k == 0 => return Err(e.text(lang)),
                // The product then says which one it did not find.
                Err(_) => continue,
            };
            let mut s = Session::new();
            s.set_options(self.holder().cx.options.clone());
            s.lang = lang;
            s.load_with_snapshot(doc, None);
            ws.insert(s);
            if crate::progress::cancelled() {
                return Ok(None);
            }
        }
        ws.activate_index(0);
        ws.sync_products();
        Ok(Some(ws))
    }
}
