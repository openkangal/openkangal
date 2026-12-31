// SPDX-License-Identifier: AGPL-3.0-or-later
//! The holes drilled in a product in its specification tree
//! (docs/design/product-cuts.md, "In the tree").

use crate::i18n::tr;
use crate::kinematics_rows::row;
use crate::product::Product;
use crate::session::Session;
use crate::workspace::assembly::{ProductRow, RowKind};

pub(crate) fn tree_rows(s: &Session, p: &Product) -> Vec<ProductRow> {
    let live = &s.cx.constraints;
    let name = |path: &[u64]| {
        let here = live.here.iter().find(|h| h.path == path);
        here.map(|h| h.name.clone()).or_else(|| {
            let first = p.component(*path.first()?)?;
            Some(first.instance.clone())
        })
    };
    let one = |cut: &crate::product_cuts::ProductCut| {
        let parts: Vec<String> = cut.targets.iter().filter_map(|t| name(&t.path)).collect();
        let notes = live.cut_notes.iter().filter(|n| n.0 == cut.id);
        let said: Vec<String> = notes
            .map(|(_, part, key)| tr(s.lang, key).replacen("{}", part, 1))
            .collect();
        let kind = RowKind::Kinematic {
            id: cut.id,
            icon: "asm_drill",
            edit: "asm_drill",
        };
        let text = format!("{} ({})", cut.name, parts.join(", "));
        row(1, kind, text, (!said.is_empty()).then(|| said.join("; ")))
    };
    p.cuts.iter().map(one).collect()
}
