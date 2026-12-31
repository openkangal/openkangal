// SPDX-License-Identifier: AGPL-3.0-or-later
//! New Mechanism, Joints from Constraints and Fixed Part
//! (docs/design/kinematics.md "Commands").

use super::joint::part;
use super::{mechanism_in_use, select};
use crate::asm_constraint::refresh;
use crate::asm_flexible::AsBuilt;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::product::{view_id, ComponentId};

/// A request of a command without a dialog.
const AT_ONCE: Request = Request {
    pick: None,
    point: false,
    dialog: false,
};

/// New Mechanism: an empty one in the active product, at once.
pub struct NewMechanism;

impl Command for NewMechanism {
    fn id(&self) -> &'static str {
        "kin_mechanism"
    }

    fn prompt(&self) -> &'static str {
        "ready"
    }

    fn request(&self) -> Request {
        AT_ONCE
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let owner = cx.constraints.active;
        cx.doc.product().ok_or("err_asm_not_product")?;
        cx.doc.checkpoint();
        if let Some(id) = cx.doc.product_mut().map(|p| p.add_mechanism(owner)) {
            select(cx, id);
        }
        Ok(Flow::Finish)
    }
}

/// Joints from Constraints: each two parts with constraints between them
/// get the joint those leave, at once.
pub struct JointsFromConstraints;

impl Command for JointsFromConstraints {
    fn id(&self) -> &'static str {
        "kin_from_constraints"
    }

    fn prompt(&self) -> &'static str {
        "ready"
    }

    fn request(&self) -> Request {
        AT_ONCE
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let owner = cx.constraints.active;
        let mut p = cx.doc.product().ok_or("err_asm_not_product")?.clone();
        let to = match mechanism_in_use(cx) {
            Some(id) => id,
            None => p.add_mechanism(owner),
        };
        let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
        let done = p.joints_from_constraints(&built, to)?;
        if done.made == 0 {
            return Err("err_kin_none_made");
        }
        cx.doc.checkpoint();
        if let Some(now) = cx.doc.product_mut() {
            *now = p;
        }
        refresh(cx);
        select(cx, to);
        cx.note = Some(if done.skipped == 0 {
            ("note_kin_converted", done.made.to_string())
        } else {
            ("note_kin_skipped", done.skipped.to_string())
        });
        Ok(Flow::Finish)
    }
}

/// Fixed Part: the part of the mechanism that stays where it is.
#[derive(Default)]
pub struct FixedPart {
    part: Option<ComponentId>,
    refused: Option<&'static str>,
}

impl FixedPart {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Command for FixedPart {
    fn id(&self) -> &'static str {
        "kin_fixed"
    }

    fn prompt(&self) -> &'static str {
        "prompt_kin_part"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.part = mechanism_in_use(cx)
            .and_then(|id| cx.doc.product()?.mechanism(id))
            .and_then(|m| m.fixed);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_kin_fixed",
            value: FieldValue::Slot {
                filled: self.part.map(|c| Pick::Feature(view_id(c, 0))),
                active: true,
            },
        }]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_kin_fixed", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.part = None;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        match part(cx, item) {
            Ok(c) => self.part = Some(c),
            Err(why) => self.refused = Some(why),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let part = self.part.ok_or("err_kin_pick_part")?;
        let to = mechanism_in_use(cx);
        let owner = cx.constraints.active;
        let old = to
            .and_then(|id| cx.doc.product()?.mechanism(id))
            .and_then(|m| m.fixed);
        if old == Some(part) {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        let p = cx.doc.product_mut().ok_or("err_asm_not_product")?;
        let to = to.unwrap_or_else(|| p.add_mechanism(owner));
        if let Some(m) = p.mechanism_mut(to) {
            m.fixed = Some(part);
        }
        select(cx, to);
        Ok(Flow::Finish)
    }
}
