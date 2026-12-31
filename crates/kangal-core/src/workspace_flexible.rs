// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flexible sub-assemblies on the workspace's side (docs/design/assembly.md
//! "Flexible sub-assemblies"): Flexible/Rigid Sub-Assembly needs the
//! document the instance shows, and a flexible instance follows the
//! components that come into or leave that document.

use super::Workspace;
use crate::product::{ComponentId, Product};

impl Workspace {
    /// The product document at the open document component `c` of product
    /// document `i` is an instance of.
    fn product_below(&self, i: usize, c: ComponentId) -> Option<&Product> {
        let p = self.docs[i].session.cx.doc.product()?;
        let k = self.index_shown(p.component(c)?)?;
        self.docs[k].session.cx.doc.product()
    }

    /// Flexible/Rigid Sub-Assembly asked for in a product session: done
    /// here, before the views are made again (`sync_products`).
    pub(super) fn apply_flexible(&mut self) {
        for i in 0..self.docs.len() {
            let Some(list) = self.docs[i].session.cx.constraints.flexible.take() else {
                continue;
            };
            let found: Vec<(ComponentId, Product)> = list
                .into_iter()
                .filter_map(|c| Some((c, self.product_below(i, c)?.clone())))
                .collect();
            let s = &mut self.docs[i].session;
            let Some(p) = s.cx.doc.product() else {
                continue;
            };
            // Several at once: all flexible, unless they all are already.
            let on = !found.iter().all(|(c, _)| p.is_flexible(*c));
            if found.is_empty() {
                s.error = Some("err_asm_flexible_pick");
                continue;
            }
            s.cx.doc.checkpoint();
            let mut names = Vec::new();
            if let Some(p) = s.cx.doc.product_mut() {
                for (c, document) in &found {
                    p.set_flexible(*c, document, on);
                    names.extend(p.component(*c).map(|k| k.instance.clone()));
                }
            }
            s.product_edited(None);
            let key = if on {
                "note_asm_flexible"
            } else {
                "note_asm_rigid"
            };
            s.cx.note = Some((key, names.join(", ")));
            s.take_note();
        }
    }

    /// Between events: the flexible instances of product document `i`
    /// have a place for every component of their documents.
    pub(super) fn complete_flexible(&mut self, i: usize) {
        let Some(p) = self.docs[i].session.cx.doc.product() else {
            return;
        };
        let stale: Vec<(ComponentId, Product)> = p
            .all()
            .iter()
            .filter(|c| c.flexible)
            .filter_map(|c| Some((c.id, self.product_below(i, c.id)?)))
            .filter(|(c, document)| p.clone().complete_inner(*c, document))
            .map(|(c, document)| (c, document.clone()))
            .collect();
        if stale.is_empty() {
            return;
        }
        if let Some(p) = self.docs[i].session.cx.doc.product_mut() {
            for (c, document) in &stale {
                p.complete_inner(*c, document);
            }
        }
    }
}
