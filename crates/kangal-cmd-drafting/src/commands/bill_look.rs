// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows that say how a bill of material is shown (`BomLook`): the same
//! in Bill of Material and in Table Properties.

use super::drawing_annots::edit;
use crate::command::{Field, FieldValue};
use crate::drawing_annot::{BomLook, BomOrder};

const COLUMNS: &str = "f_drw_bom_shown";
const LEVELS: &str = "f_drw_bom_levels";
const ORDER: &str = "f_drw_bom_order";
const SPLIT: &str = "f_drw_bom_split";
const DOWN: &str = "f_drw_bom_down";
/// In the order of [`BomOrder`].
const ORDERS: &[&str] = &["drw_bom_tree", "drw_bom_given", "drw_bom_part"];

#[derive(Clone, Default)]
pub(super) struct LookRows {
    pub look: BomLook,
}

impl LookRows {
    pub fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        vec![
            edit(COLUMNS),
            row(LEVELS, FieldValue::Bool(self.look.levels)),
            row(
                ORDER,
                FieldValue::Choice {
                    options: ORDERS,
                    selected: self.look.order.index(),
                },
            ),
            row(
                SPLIT,
                FieldValue::Integer {
                    value: self.look.split as i64,
                    min: 0,
                    max: 1000,
                },
            ),
            row(DOWN, FieldValue::Bool(self.look.down)),
        ]
    }

    pub fn set_field(&mut self, key: &str, value: FieldValue) {
        let look = &mut self.look;
        match (key, value) {
            (LEVELS, FieldValue::Bool(b)) => look.levels = b,
            (ORDER, FieldValue::Choice { selected, .. }) => {
                look.order = BomOrder::from_index(selected)
            }
            (SPLIT, FieldValue::Integer { value, .. }) => look.split = value.max(0) as usize,
            (DOWN, FieldValue::Bool(b)) => look.down = b,
            _ => {}
        }
    }

    pub fn text(&self, key: &str) -> String {
        match key {
            COLUMNS => self.look.columns_text(),
            _ => String::new(),
        }
    }

    pub fn set_text(&mut self, key: &str, text: &str) -> Result<(), &'static str> {
        if key == COLUMNS {
            self.look.columns = BomLook::read_columns(text)?;
        }
        Ok(())
    }
}
