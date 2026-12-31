// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fix Together (Constraint group): the selected elements become one
//! rigid set. They keep their shapes and their places relative to one another;
//! the set as a whole may still move and turn (three freedoms), so it can be
//! placed by a few constraints to the rest of the sketch. Constraints between
//! elements of the set are held by it and no longer solved on their own
//! (docs/design/sketch-fix-together.md).
//!
//! The dialog opens at once with its Elements box (the selection fills
//! it); OK makes the constraint in one undo step. An empty box does
//! nothing.
use super::modify::ElementBox;
use crate::command::{Command, Cx, Field, Flow, Request, SelFilter, SelItem};
use crate::constrain::on_current_branch;
use crate::sketch::{ConstraintKind, Ref};

const ELEMENTS: &str = "ft_elements";
const COUNT: &str = "ft_count";

#[derive(Default)]
pub struct FixTogether {
    elems: ElementBox,
}

impl Command for FixTogether {
    fn id(&self) -> &'static str {
        "fix_together"
    }

    fn prompt(&self) -> &'static str {
        "prompt_fix_together"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::SketchGeometry),
            point: false,
            dialog: true,
        }
    }

    /// The session offers the selection to `pick` right after, which
    /// fills the box.
    fn begin(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![self.elems.slot(ELEMENTS, true), self.elems.count(COUNT)]
    }

    fn set_field(&mut self, key: &str, value: crate::command::FieldValue) {
        if let (ELEMENTS, crate::command::FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.elems.ids.clear();
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if matches!(item, SelItem::Element { sketch, .. } if Some(*sketch) == cx.active_sketch) {
            self.elems.pick(item);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(sketch_id) = cx.active_sketch else {
            return Ok(Flow::Finish);
        };
        if self.elems.ids.is_empty() {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            let elements: Vec<Ref> = self
                .elems
                .ids
                .iter()
                .filter(|id| s.element(**id).is_some())
                .map(|id| Ref::curve(*id))
                .collect();
            let kind = on_current_branch(
                s,
                ConstraintKind::FixTogether {
                    elements,
                    values: Vec::new(),
                },
            );
            s.constrain(kind);
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}
