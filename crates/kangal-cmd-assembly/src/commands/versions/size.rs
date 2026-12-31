// SPDX-License-Identifier: AGPL-3.0-or-later
//! Size of a Component: which row of the design table of its part, or which
//! version of its product, an instance shows. Two sizes of one part stand
//! side by side without a copy of its file.

use super::{grid, picked};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::i18n::{tr, Lang};
use crate::product::{view_id, ComponentId};
use crate::variant::Which;

const COMPONENTS: &str = "f_size_components";
const SIZES: &str = "f_size_rows";

#[derive(Default)]
pub struct ComponentSize {
    lang: Lang,
    components: Vec<ComponentId>,
    /// What the document of the components offers.
    offered: Vec<Which>,
    /// The row of the list: 0 for the document as it stands.
    row: Option<usize>,
}

impl ComponentSize {
    pub fn new(lang: Lang) -> Self {
        ComponentSize {
            lang,
            ..Self::default()
        }
    }

    fn document<'a>(&self, cx: &'a Cx) -> Option<&'a str> {
        let first = self.components.first()?;
        cx.doc.product()?.component(*first)?.document()
    }

    /// One more, or one less when it is there; only instances of one document
    /// go together.
    fn take(&mut self, cx: &Cx, c: ComponentId) -> Result<(), &'static str> {
        if let Some(i) = self.components.iter().position(|x| *x == c) {
            self.components.remove(i);
        } else {
            let of = cx.doc.product().and_then(|p| p.component(c)?.document());
            let of = of.ok_or("err_size_own")?;
            if self.document(cx).is_some_and(|d| d != of) {
                self.components.clear();
            }
            self.components.push(c);
        }
        self.look(cx);
        Ok(())
    }

    fn look(&mut self, cx: &Cx) {
        let first = self.components.first().copied();
        self.offered = first.map_or_else(Vec::new, |c| grid::offered(cx, c));
        let shown = first.and_then(|c| cx.doc.product()?.component(c));
        self.row = shown.and_then(|c| match &c.which {
            None => Some(0),
            Some(which) => {
                let at = self.offered.iter().position(|w| w.same(which));
                at.map(|i| i + 1)
            }
        });
    }
}

impl Command for ComponentSize {
    fn id(&self) -> &'static str {
        "asm_component_size"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_component_size"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn reads_selection(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        let chosen: Vec<ComponentId> = cx
            .selection
            .iter()
            .filter_map(|item| picked(cx, item))
            .collect();
        for c in chosen {
            if !self.components.contains(&c) {
                // One without a document is left out.
                let _ = self.take(cx, c);
            }
        }
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        let item = |c: &ComponentId| SelItem::Feature(view_id(*c, 0));
        self.components.iter().map(item).collect()
    }

    fn fields(&self) -> Vec<Field> {
        let filled = match self.components.as_slice() {
            [] => None,
            [one] => Some(Pick::Feature(view_id(*one, 0))),
            several => Some(Pick::Several(several.len())),
        };
        let mut out = vec![Field {
            key: COMPONENTS,
            value: FieldValue::Slot {
                filled,
                active: true,
            },
        }];
        if !self.offered.is_empty() {
            out.push(Field {
                key: SIZES,
                value: FieldValue::List {
                    rows: self.offered.len() + 1,
                    selected: self.row,
                },
            });
        } else if !self.components.is_empty() {
            out.push(Field {
                key: "f_size_none",
                value: FieldValue::Info("size_none"),
            });
        }
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let stands = ListRow::plain(tr(self.lang, "ver_as_it_stands"));
        let all = self.offered.iter().map(|w| ListRow::plain(w.name()));
        std::iter::once(stands).chain(all).collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == SIZES {
            self.row = row.filter(|i| *i <= self.offered.len());
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if let (COMPONENTS, FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.components.clear();
            self.look(cx);
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(c) = picked(cx, item) {
            if let Err(why) = self.take(cx, c) {
                cx.note = Some((why, String::new()));
            }
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.components.is_empty() {
            return Err("err_asm_state_none");
        }
        let row = self.row.ok_or("err_size_choose")?;
        let which = row.checked_sub(1).and_then(|i| self.offered.get(i));
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let differs = |c: &&ComponentId| {
            let now = p.component(**c).and_then(|c| c.which.as_ref());
            match (now, which) {
                (Some(a), Some(b)) => !a.same(b),
                (a, b) => a.is_some() != b.is_some(),
            }
        };
        let change: Vec<ComponentId> = self.components.iter().filter(differs).copied().collect();
        if !change.is_empty() {
            cx.doc.checkpoint();
            if let Some(p) = cx.doc.product_mut() {
                for c in change {
                    if let Some(c) = p.component_mut(c) {
                        c.which = which.cloned();
                    }
                }
            }
            cx.constraints.settle = true;
        }
        Ok(Flow::Finish)
    }
}
