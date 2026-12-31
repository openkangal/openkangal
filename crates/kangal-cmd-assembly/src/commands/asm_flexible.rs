// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flexible/Rigid Sub-Assembly (`asm_flexible`, docs/design/assembly.md
//! "Flexible sub-assemblies"): an instance of a product document lets its
//! own components move, or is one rigid body again. The workspace carries
//! it out (workspace_flexible.rs): it needs the document's components.

use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::product::{component_of, view_id, ComponentId, LinkKind};

#[derive(Default)]
pub struct FlexibleSubAssembly {
    target: Option<ComponentId>,
    /// Why the last click was refused (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl FlexibleSubAssembly {
    pub fn new() -> Self {
        Self::default()
    }
}

/// The instance of a product document `item` stands for.
fn sub_product(cx: &Cx, item: &SelItem) -> Option<ComponentId> {
    let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
        return None;
    };
    let p = cx.doc.product()?;
    let c = component_of(*f);
    crate::product::component_at(p, *f)?;
    let link = p.link(p.component(c)?.document()?)?;
    (link.kind == LinkKind::Product).then_some(c)
}

impl Command for FlexibleSubAssembly {
    fn id(&self) -> &'static str {
        "asm_flexible"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_flexible"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut on: Vec<ComponentId> = Vec::new();
        for item in &cx.selection {
            on.extend(sub_product(cx, item).filter(|c| !on.contains(c)));
        }
        if on.is_empty() {
            return Ok(Flow::Continue);
        }
        cx.constraints.flexible = Some(on);
        Ok(Flow::Finish)
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_component",
            value: FieldValue::Slot {
                filled: self.target.map(|c| Pick::Feature(view_id(c, 0))),
                active: true,
            },
        }]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_component", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.target = None;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        match sub_product(cx, item) {
            Some(c) => self.target = Some(c),
            None => self.refused = Some("err_asm_flexible_pick"),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let c = self.target.ok_or("err_asm_flexible_pick")?;
        cx.constraints.flexible = Some(vec![c]);
        Ok(Flow::Finish)
    }
}
