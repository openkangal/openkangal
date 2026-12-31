// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compare of the vault (docs/design/vault.md, "Compare"): two iterations of
//! an item, or one and the open document: what the documents say, and their
//! shapes over each other.

use super::*;
use crate::drawing_compare::{self, DrawingComparison};
use crate::shape_compare::{compare, Comparison};

impl Workspace {
    /// The document an iteration of `id` is compared with when no other is
    /// named: the item itself when it is open, else the active one.
    fn open_to_compare(&self, id: &str) -> Option<usize> {
        self.index_permanent(id).or(self.active)
    }

    pub(super) fn compare_item(
        &mut self,
        id: &str,
        from: &str,
        to: Option<&str>,
    ) -> Result<Vec<kangal_vault::Change>, Error> {
        let current = match self.open_to_compare(id) {
            Some(i) => self.docs[i].session.document_text(),
            None => self.holder().document_text(),
        };
        let v = self.vault.vault.as_mut().ok_or(Error::NoVault)?;
        let a = v.read(id, from)?;
        let b = match to {
            Some(l) => v.read(id, l)?,
            None => current,
        };
        kangal_vault::compare(&a, &b).map_err(Error::Invalid)
    }

    pub(super) fn vault_compare(&mut self, id: &str, from: &str, to: Option<&str>) {
        match self.compare_item(id, from, to) {
            Ok(diff) => {
                let n = diff.len();
                self.holder_mut().cx.vault.diff = diff;
                self.vault_note(format!("{n} difference(s)"));
            }
            Err(e) => return self.vault_error(&e),
        }
        let kind = self.vault.vault.as_mut().and_then(|v| v.item(id).ok()?);
        if kind.is_some_and(|i| i.kind == ending::DRAWING) {
            let found = self.compare_sheets_of(id, from, to);
            return self.show_sheets(found);
        }
        let found = self.compare_shapes_of(id, from, to);
        self.show_comparison(found);
    }

    /// Two iterations of a drawing, each with the documents it pinned.
    fn compare_sheets_of(
        &mut self,
        id: &str,
        from: &str,
        to: Option<&str>,
    ) -> Result<Option<DrawingComparison>, String> {
        let not_one = |ws: &Workspace| ws.say("err_shc_kind");
        let Some(old) = self.sheets_of_iteration(id, from)? else {
            return Ok(None);
        };
        let new = match to {
            Some(label) => self.sheets_of_iteration(id, label)?,
            None => {
                let i = self.open_to_compare(id);
                let i = i.ok_or_else(|| self.say("err_shc_closed"))?;
                let cx = &self.docs[i].session.cx;
                let title = self
                    .say("shc_open_title")
                    .replace("{name}", &cx.doc.state.name);
                let side = drawing_compare::Side::of(&cx.doc, &cx.drawing, title);
                Some(side.ok_or_else(|| not_one(self))?)
            }
        };
        let Some(new) = new else {
            return Ok(None);
        };
        Ok(drawing_compare::compare(&old, &new))
    }

    fn sheets_of_iteration(
        &mut self,
        id: &str,
        label: &str,
    ) -> Result<Option<drawing_compare::Side>, String> {
        let (name, texts) = self.iteration_texts(id, label).map_err(|e| e.to_string())?;
        let Some(ws) = self.workspace_of_texts(&texts)? else {
            return Ok(None);
        };
        let cx = &ws.docs[0].session.cx;
        let side = drawing_compare::Side::of(&cx.doc, &cx.drawing, format!("{name} {label}"));
        side.map(Some).ok_or_else(|| self.say("err_shc_kind"))
    }

    /// `Ok(None)`: cancelled.
    fn compare_shapes_of(
        &mut self,
        id: &str,
        from: &str,
        to: Option<&str>,
    ) -> Result<Option<Comparison>, String> {
        let Some(old) = self.side_of_iteration(id, from)? else {
            return Ok(None);
        };
        let new = match to {
            Some(label) => self.side_of_iteration(id, label)?,
            None => {
                let i = self.open_to_compare(id);
                let i = i.ok_or_else(|| self.say("err_shc_closed"))?;
                let name = &self.docs[i].session.cx.doc.state.name;
                let title = self.say("shc_open_title").replace("{name}", name);
                Some(self.side_of(i, title)?)
            }
        };
        let Some(new) = new else {
            return Ok(None);
        };
        Ok(compare(&old, &new))
    }

    fn side_of_iteration(
        &mut self,
        id: &str,
        label: &str,
    ) -> Result<Option<crate::shape_compare::Side>, String> {
        let (name, texts) = self.iteration_texts(id, label).map_err(|e| e.to_string())?;
        self.side_of_texts(&texts, format!("{name} {label}"))
    }

    /// The name of an item, the text of its iteration `label` and those of
    /// all it links to, each as it was when that iteration was made.
    pub(super) fn iteration_texts(
        &mut self,
        id: &str,
        label: &str,
    ) -> Result<(String, Vec<String>), Error> {
        let v = self.vault.vault.as_mut().ok_or(Error::NoVault)?;
        let item = v.item(id)?;
        let name = item.map_or(String::new(), |i| i.name);
        let mut texts = vec![v.read(id, label)?];
        let mut seen = vec![id.to_owned()];
        let mut next = 0;
        while let Some(text) = texts.get(next) {
            next += 1;
            let Ok((_, summary)) = kangal_vault::summarize(text) else {
                continue;
            };
            for pin in summary.links {
                if seen.contains(&pin.id) {
                    continue;
                }
                // One the vault does not have is named by the comparison.
                let as_saved = v.resolve(&pin.id, Rule::AsSaved, pin.label.as_deref())?;
                if let Some(label) = as_saved {
                    texts.push(v.read(&pin.id, &label)?);
                }
                seen.push(pin.id);
            }
        }
        Ok((name, texts))
    }
}
