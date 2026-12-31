// SPDX-License-Identifier: AGPL-3.0-or-later
//! Put into Product (`asm_move_into`, docs/design/component-state.md,
//! "Another holder"): components go below another product of the tree and
//! stay where they are in space (`Product::move_below`).

use super::{chosen, held, picked, slot, toggle};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::commands::asm_structure::product_of;
use crate::product::{root_item, view_id, ComponentId};

const COMPONENTS: &str = "f_asm_move_components";
const INTO: &str = "f_asm_move_into";

#[derive(Default)]
pub struct MoveInto {
    components: Vec<ComponentId>,
    /// The product they go into (`None`: the product itself), once chosen.
    into: Option<Option<ComponentId>>,
    /// The next pick is the product.
    second: bool,
}

impl MoveInto {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Command for MoveInto {
    fn id(&self) -> &'static str {
        "asm_move_into"
    }

    fn prompt(&self) -> &'static str {
        match self.second {
            true => "prompt_asm_move_into",
            false => "prompt_asm_move_components",
        }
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
        self.components = chosen(cx);
        self.second = !self.components.is_empty();
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        held(&self.components)
    }

    fn fields(&self) -> Vec<Field> {
        let into = self.into.map(|c| match c {
            Some(c) => view_id(c, 0),
            None => root_item(),
        });
        vec![
            slot(COMPONENTS, &self.components, !self.second),
            Field {
                key: INTO,
                value: FieldValue::Slot {
                    filled: into.map(Pick::Feature),
                    active: self.second,
                },
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let FieldValue::Slot { filled, active } = value else {
            return;
        };
        match key {
            COMPONENTS => {
                self.second = !active;
                if filled.is_none() {
                    self.components.clear();
                }
            }
            INTO => {
                self.second = active;
                if filled.is_none() {
                    self.into = None;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.second {
            self.into = product_of(cx, item);
        } else if let Some(c) = picked(cx, item) {
            toggle(&mut self.components, c);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut trial = cx.doc.product().ok_or("err_asm_not_product")?.clone();
        if self.components.is_empty() {
            return Err("err_asm_state_none");
        }
        let into = self.into.ok_or("err_asm_move_where")?;
        let mut changed: Vec<String> = Vec::new();
        for c in &self.components {
            // What goes along inside another chosen one stays in it.
            let inside =
                |other: &ComponentId| other != c && trial.child_in(Some(*other), *c).is_some();
            if self.components.iter().any(inside) {
                continue;
            }
            for name in trial.move_below(*c, into)? {
                if !changed.contains(&name) {
                    changed.push(name);
                }
            }
        }
        cx.doc.checkpoint();
        if let Some(p) = cx.doc.product_mut() {
            *p = trial;
        }
        if !changed.is_empty() {
            cx.note = Some(("note_asm_moved_constraints", changed.join(", ")));
        }
        Ok(Flow::Finish)
    }
}
