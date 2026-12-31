// SPDX-License-Identifier: AGPL-3.0-or-later
//! Set Free (`asm_set_free`, docs/design/product-features.md): copies of a
//! row and mirrored components that no longer follow.

use crate::asm_constraint::refresh;
use crate::command::{Command, Cx, Flow, Request, SelFilter, SelItem};
use crate::product::{component_of, is_root_item, ComponentId, Product};

#[derive(Default)]
pub struct SetFree;

/// The copies and images among `items`, each once.
fn held(p: &Product, items: &[SelItem]) -> Vec<ComponentId> {
    let mut out = Vec::new();
    for item in items {
        let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
            continue;
        };
        let c = component_of(*f);
        let follows = p.copied_in(c).is_some() || p.is_image(c);
        if !is_root_item(*f) && follows && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

impl SetFree {
    fn run(&self, cx: &mut Cx, items: &[SelItem]) -> Result<Flow, &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let list = held(p, items);
        if list.is_empty() {
            return Err("err_row_no_copy");
        }
        cx.doc.checkpoint();
        if let Some(p) = cx.doc.product_mut() {
            for c in &list {
                p.set_free(*c);
            }
        }
        refresh(cx);
        cx.note = Some(("note_asm_set_free", list.len().to_string()));
        Ok(Flow::Finish)
    }
}

impl Command for SetFree {
    fn id(&self) -> &'static str {
        "asm_set_free"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_set_free"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: false,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        let items = cx.selection.clone();
        if items.is_empty() {
            return Ok(Flow::Continue);
        }
        self.run(cx, &items)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        match self.run(cx, std::slice::from_ref(item)) {
            Ok(flow) => flow,
            Err(key) => {
                cx.note = Some((key, String::new()));
                Flow::Continue
            }
        }
    }
}
