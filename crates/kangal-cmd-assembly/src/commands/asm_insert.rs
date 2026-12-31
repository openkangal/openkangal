// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insert at a Position (`asm_insert_at`, docs/design/
//! product-drawing-options.md): where the components go, how many of each,
//! beside each other or at one place and whether the first is fixed; OK
//! asks for the files and the workspace puts them there
//! (`workspace_bill.rs`). Existing Component stays the short way.

use super::asm_pick::{choose, slot, Chosen};
use super::kept_rows;
use crate::asm_constraint::Element;
use crate::asm_requests::Insertion;
use crate::command::{
    Command, Cx, Field, FieldValue, FileRequest, Flow, Overlay, Request, SelFilter, SelItem,
};
use glam::DVec3;

const AXES: [&str; 3] = ["f_asm_ins_x", "f_asm_ins_y", "f_asm_ins_z"];
/// The rows kept from one run to the next.
const KEPT: &[&str] = &["f_asm_ins_beside", "f_asm_ins_gap"];
/// The most instances of one file.
const MOST: i64 = 100;

pub struct InsertAt {
    at: DVec3,
    element: Option<Chosen>,
    each: i64,
    beside: bool,
    gap: f64,
    fix: bool,
    refused: Option<&'static str>,
}

impl Default for InsertAt {
    fn default() -> Self {
        InsertAt {
            at: DVec3::ZERO,
            element: None,
            each: 1,
            beside: true,
            gap: 10.0,
            fix: false,
            refused: None,
        }
    }
}

impl InsertAt {
    pub fn new() -> Self {
        Self::default()
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        let (chosen, _) = choose(cx, item)?;
        self.at = match chosen.element.ok_or("err_asm_pick_element")? {
            Element::Point(p) => p,
            Element::Line { origin, .. }
            | Element::Plane { origin, .. }
            | Element::Frame { origin, .. }
            | Element::Cone { tip: origin, .. }
            | Element::Cylinder { origin, .. } => origin,
            Element::Sphere { center, .. } => center,
        };
        self.element = Some(chosen);
        Ok(())
    }
}

impl Command for InsertAt {
    fn id(&self) -> &'static str {
        "asm_insert_at"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_insert_at"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.element.iter().map(|e| e.item.clone()).collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        // The first component of a product is what the others go on.
        self.fix = p.components.is_empty();
        kept_rows::recall(cx, self, KEPT);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![row("f_asm_ins_at", slot(self.element.as_ref(), true))];
        let place = AXES.into_iter().zip(self.at.to_array());
        out.extend(place.map(|(key, v)| row(key, FieldValue::Length(v))));
        out.push(row(
            "f_asm_ins_each",
            FieldValue::Integer {
                value: self.each,
                min: 1,
                max: MOST,
            },
        ));
        out.push(row("f_asm_ins_beside", FieldValue::Bool(self.beside)));
        out.push(row("f_asm_ins_gap", FieldValue::Length(self.gap)));
        out.push(row("f_asm_ins_fix", FieldValue::Bool(self.fix)));
        out
    }

    fn field_enabled(&self, key: &str) -> bool {
        key != "f_asm_ins_gap" || self.beside
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_asm_ins_at", FieldValue::Slot { filled: None, .. }) => self.element = None,
            ("f_asm_ins_each", FieldValue::Integer { value, .. }) => {
                self.each = value.clamp(1, MOST)
            }
            ("f_asm_ins_beside", FieldValue::Bool(b)) => self.beside = b,
            ("f_asm_ins_gap", FieldValue::Length(v)) if v.is_finite() => self.gap = v,
            ("f_asm_ins_fix", FieldValue::Bool(b)) => self.fix = b,
            (_, FieldValue::Length(v)) if v.is_finite() => {
                if let Some(k) = AXES.iter().position(|a| *a == key) {
                    self.at[k] = v;
                    // A place typed is no longer the element's.
                    self.element = None;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.take(cx, item).err();
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn overlay(&self) -> Overlay {
        Overlay {
            points: vec![self.at],
            ..Overlay::default()
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        cx.constraints.insertion = Some(Insertion {
            at: self.at,
            each: self.each,
            beside: self.beside,
            gap: self.gap,
            fix: self.fix,
        });
        cx.file_request = Some(FileRequest::OpenComponents);
        Ok(Flow::Finish)
    }
}
