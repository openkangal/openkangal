// SPDX-License-Identifier: AGPL-3.0-or-later
//! Product structure tools of the third assembly block (docs/design/
//! assembly-structure.md): Generate Numbering, Graph Tree Reordering.
//!
//! Each works on the product document of the session: a product chosen is
//! the product itself (the tree's top row, or an empty box) or one of its
//! own components (New Component); an instance of another product document
//! is refused, since what is below it lives in that document.

use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::product::{
    component_of, is_root_item, root_item, view_id, ComponentId, Numbering, Source,
};
use crate::sorting::by_name;

/// The product a pick stands for: `Ok(None)` the product itself, a
/// component of the product's own, or for a part (or an instance of a
/// document) the product that holds it.
pub(super) fn product_of(cx: &Cx, item: &SelItem) -> Option<Option<ComponentId>> {
    let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
        return None;
    };
    if is_root_item(*f) {
        return Some(None);
    }
    let p = cx.doc.product()?;
    let c = p.component(component_of(*f))?;
    match c.source {
        Source::Component { .. } => Some(Some(c.id)),
        Source::Document(_) => Some(p.parent_of(c.id)),
    }
}

fn product_slot(chosen: Option<ComponentId>, active: bool) -> Field {
    Field {
        key: "f_asm_product",
        value: FieldValue::Slot {
            filled: Some(Pick::Feature(match chosen {
                Some(c) => view_id(c, 0),
                None => root_item(),
            })),
            active,
        },
    }
}

// ---- Generate Numbering -------------------------------------------------------------------

/// The numbering modes (Integer, Letters).
pub const NUMBERING_MODES: &[&str] = &["asm_numbering_integer", "asm_numbering_letters"];
/// What happens to numbers already given (Keep, Replace).
pub const NUMBERING_EXISTING: &[&str] = &["asm_numbering_keep", "asm_numbering_replace"];

/// `asm_generate_numbering`: numbers the components of a product, the
/// same number for every instance of one reference.
#[derive(Default)]
pub struct GenerateNumbering {
    product: Option<ComponentId>,
    how: Numbering,
}

impl GenerateNumbering {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Command for GenerateNumbering {
    fn id(&self) -> &'static str {
        "asm_generate_numbering"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_generate_numbering"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        if let Some(item) = cx.selection.first().cloned() {
            self.product = product_of(cx, &item).flatten();
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            product_slot(self.product, true),
            Field {
                key: "f_asm_numbering_mode",
                value: FieldValue::Choice {
                    options: NUMBERING_MODES,
                    selected: usize::from(self.how.letters),
                },
            },
            Field {
                key: "f_asm_numbering_existing",
                value: FieldValue::Choice {
                    options: NUMBERING_EXISTING,
                    selected: usize::from(!self.how.keep),
                },
            },
            Field {
                key: "f_asm_numbering_first",
                value: FieldValue::Integer {
                    value: self.how.first as i64,
                    min: 1,
                    max: 1_000_000,
                },
            },
            Field {
                key: "f_asm_numbering_step",
                value: FieldValue::Integer {
                    value: self.how.step as i64,
                    min: 1,
                    max: 10_000,
                },
            },
            Field {
                key: "f_asm_numbering_prefix",
                value: FieldValue::Edit,
            },
        ]
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_asm_numbering_prefix" => self.how.prefix.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_asm_numbering_prefix" {
            self.how.prefix = text.trim().to_owned();
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_asm_product", FieldValue::Slot { filled: None, .. }) => self.product = None,
            ("f_asm_numbering_mode", FieldValue::Choice { selected, .. }) => {
                self.how.letters = selected == 1
            }
            ("f_asm_numbering_existing", FieldValue::Choice { selected, .. }) => {
                self.how.keep = selected == 0
            }
            ("f_asm_numbering_first", FieldValue::Integer { value, .. }) => {
                self.how.first = value.max(1) as u64;
            }
            ("f_asm_numbering_step", FieldValue::Integer { value, .. }) => {
                self.how.step = value.max(1) as u64;
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(p) = product_of(cx, item) {
            self.product = p;
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut trial = cx.doc.product().ok_or("err_asm_not_product")?.clone();
        let n = trial.generate_numbers(self.product, &self.how);
        if n > 0 {
            cx.doc.checkpoint();
            if let Some(p) = cx.doc.product_mut() {
                *p = trial;
            }
        }
        cx.note = Some(("note_asm_numbered", n.to_string()));
        Ok(Flow::Finish)
    }
}

// ---- Graph Tree Reordering ----------------------------------------------------------------

/// `asm_tree_reorder`: the components of a product in a list; Move Up, Move
/// Down and Sort by Name change their place, OK writes the order (one undo step).
#[derive(Default)]
pub struct TreeReorder {
    product: Option<ComponentId>,
    /// The order as edited.
    order: Vec<ComponentId>,
    chosen: Option<usize>,
}

impl TreeReorder {
    pub fn new() -> Self {
        Self::default()
    }

    fn load(&mut self, cx: &Cx) {
        self.order = cx
            .doc
            .product()
            .and_then(|p| p.children(self.product))
            .map(|list| list.iter().map(|c| c.id).collect())
            .unwrap_or_default();
        self.chosen = None;
    }

    /// By instance name, a number in it by its value; the chosen one stays
    /// chosen.
    fn sort(&mut self, cx: &Cx) {
        let Some(p) = cx.doc.product() else {
            return;
        };
        let chosen = self.chosen.and_then(|i| self.order.get(i).copied());
        let name = |c: &ComponentId| p.component(*c).map_or("", |k| k.instance.as_str());
        self.order.sort_by(|a, b| by_name(name(a), name(b)));
        self.chosen = self.order.iter().position(|c| Some(*c) == chosen);
    }

    fn step(&mut self, down: bool) {
        let Some(i) = self.chosen else {
            return;
        };
        let j = if down { i + 1 } else { i.wrapping_sub(1) };
        if j < self.order.len() {
            self.order.swap(i, j);
            self.chosen = Some(j);
        }
    }
}

impl Command for TreeReorder {
    fn id(&self) -> &'static str {
        "asm_tree_reorder"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_tree_reorder"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        if let Some(item) = cx.selection.first().cloned() {
            self.product = product_of(cx, &item).flatten();
        }
        self.load(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let at = |enabled| FieldValue::Button { enabled };
        vec![
            product_slot(self.product, true),
            Field {
                key: "f_asm_reorder_list",
                value: FieldValue::List {
                    rows: self.order.len(),
                    selected: self.chosen,
                },
            },
            Field {
                key: "f_asm_reorder_up",
                value: at(self.chosen.is_some_and(|i| i > 0)),
            },
            Field {
                key: "f_asm_reorder_down",
                value: at(self.chosen.is_some_and(|i| i + 1 < self.order.len())),
            },
            Field {
                key: "f_asm_reorder_sort",
                value: at(self.order.len() > 1),
            },
        ]
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if let ("f_asm_product", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.product = None;
            self.load(cx);
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(p) = product_of(cx, item) {
            if p != self.product {
                self.product = p;
                self.load(cx);
            } else if let SelItem::Feature(f) | SelItem::Sub { feature: f, .. } = item {
                // A component of the list picked in the view or tree: its row.
                let c = component_of(*f);
                if let Some(i) = self.order.iter().position(|&o| o == c) {
                    self.chosen = Some(i);
                }
            }
        }
        Flow::Continue
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != "f_asm_reorder_list" {
            return Vec::new();
        }
        self.order
            .iter()
            .map(|&c| ListRow {
                key: "",
                items: vec![Pick::Feature(view_id(c, 0))],
                text: None,
            })
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == "f_asm_reorder_list" {
            self.chosen = row.filter(|&i| i < self.order.len());
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_asm_reorder_sort" => self.sort(cx),
            "f_asm_reorder_up" => self.step(false),
            "f_asm_reorder_down" => self.step(true),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut trial = cx.doc.product().ok_or("err_asm_not_product")?.clone();
        if !trial.reorder(self.product, &self.order) {
            return Err("err_asm_reorder_stale");
        }
        if Some(&trial) != cx.doc.product() {
            cx.doc.checkpoint();
            if let Some(p) = cx.doc.product_mut() {
                *p = trial;
            }
        }
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_as_a_reader_does() {
        let mut names = ["bolt.10", "Bolt.2", "Axle.1", "Bolt", "Bolt.02", "Çark.1"];
        names.sort_by(|a, b| by_name(a, b));
        assert_eq!(
            names,
            ["Axle.1", "Bolt", "Bolt.02", "Bolt.2", "bolt.10", "Çark.1"]
        );
    }
}
