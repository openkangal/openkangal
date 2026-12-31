// SPDX-License-Identifier: AGPL-3.0-or-later
//! The components of a product whose documents are not there, told when the
//! product opens (docs/design/assembly.md, "Finding the documents"): their
//! names, and whether another document lies where theirs was, several files
//! hold it and differ, or there is no file at all. They keep their places and
//! constraints; Replace Component gives them another document.

use super::assembly::Status;
use super::{DocumentId, Workspace};
use crate::i18n::tr;
use crate::product::{ComponentId, LinkKind};

/// Components named in one line; the others are counted.
const NAMED: usize = 4;

/// A component whose document is not open and was not found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotLoaded {
    /// The product that holds it: the one asked about, or one below it.
    pub product: DocumentId,
    pub component: ComponentId,
    /// Its instance name, below those of the sub-products: `Pump.1\Shaft.1`.
    pub instance: String,
    /// Where another document was found instead of its own; `None`: no file.
    pub other: Option<String>,
    /// The files that hold it and differ: opening one of them says which is
    /// meant.
    pub several: Vec<String>,
    /// Where it was looked for.
    pub looked: String,
}

impl Workspace {
    /// The components of product document `doc`, those of its sub-products
    /// included, whose documents were not found.
    pub fn not_loaded(&self, doc: DocumentId) -> Vec<NotLoaded> {
        let mut out = Vec::new();
        self.not_loaded_below(doc, "", &mut Vec::new(), &mut out);
        out
    }

    fn not_loaded_below(
        &self,
        doc: DocumentId,
        above: &str,
        visiting: &mut Vec<DocumentId>,
        out: &mut Vec<NotLoaded>,
    ) {
        if visiting.contains(&doc) {
            return;
        }
        visiting.push(doc);
        for c in self.components(doc) {
            let instance = format!("{above}{}", c.instance);
            match (c.status, c.document) {
                (Status::Missing(looked), _) => out.push(NotLoaded {
                    product: doc,
                    component: c.id,
                    other: (c.document_id.as_deref()).and_then(|id| self.other_document_of(id)),
                    several: (c.document_id.as_deref())
                        .map_or_else(Vec::new, |id| self.several_of(id)),
                    instance,
                    looked,
                }),
                (Status::Loaded, Some(below)) => {
                    self.not_loaded_below(below, &format!("{instance}\\"), visiting, out);
                }
                _ => {}
            }
        }
        visiting.pop();
    }

    /// Why component `c` of the active product is not shown, in words.
    pub fn component_problem(&self, c: ComponentId) -> Option<String> {
        let s = self.active()?;
        let p = s.cx.doc.product()?;
        let comp = p.component(c)?;
        let lang = s.lang;
        let file = |name: &str, kind: LinkKind| format!("{name}.{}", kind.extension());
        let link = comp.document().and_then(|d| p.link(d));
        let what = link.map_or_else(
            || p.reference_name(comp).to_owned(),
            |l| l.path.clone().unwrap_or_else(|| file(&l.name, l.kind)),
        );
        match s.component_status(c) {
            Status::Loaded | Status::Unloaded => None,
            Status::Searching => Some(tr(lang, "asm_searching").replace("{}", &what)),
            Status::Missing(looked) => Some(
                match (comp.document()).and_then(|d| self.other_document_of(d)) {
                    Some(at) => tr(lang, "asm_missing_other").replacen("{}", &at, 1),
                    None => tr(lang, "asm_missing").to_owned(),
                }
                .replacen("{}", &what, 1)
                .replacen("{}", &looked, 1),
            ),
            Status::Cycle => Some(tr(lang, "asm_cycle").replace("{}", &what)),
            Status::Lost(why, name) => Some(tr(lang, why.key()).replacen("{}", &name, 1)),
        }
    }

    /// Those of the active product in one line for the status bar, with the
    /// command that helps; `None` when all are there.
    pub fn not_loaded_text(&self) -> Option<String> {
        let s = self.active()?;
        s.cx.doc.product()?;
        let list = self.not_loaded(self.active_document()?);
        if list.is_empty() {
            return None;
        }
        let reason = |n: &NotLoaded| match (n.other.is_some(), n.several.is_empty()) {
            (_, false) => "asm_not_loaded_several",
            (true, true) => "asm_not_loaded_other",
            (false, true) => "asm_not_loaded_no_file",
        };
        let part = |key: &str| {
            let names: Vec<&str> = list
                .iter()
                .filter(|n| reason(n) == key)
                .map(|n| n.instance.as_str())
                .collect();
            let mut shown = names[..names.len().min(NAMED)].join(", ");
            if names.len() > NAMED {
                shown += &format!(" +{}", names.len() - NAMED);
            }
            (!names.is_empty()).then(|| tr(s.lang, key).replace("{}", &shown))
        };
        let reasons: Vec<String> = [
            part("asm_not_loaded_several"),
            part("asm_not_loaded_other"),
            part("asm_not_loaded_no_file"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let text = tr(s.lang, "asm_not_loaded").replacen("{}", &list.len().to_string(), 1);
        Some(text.replacen("{}", &reasons.join("; "), 1))
    }
}
