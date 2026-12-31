// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rename of a component's instance name and part number
//! (docs/design/assembly.md, docs/design/part-number.md): the dialog holds
//! the component (a selection box), its instance name and its part number
//! (editable rows). OK renames it, as one undo step. The product itself
//! (the tree's top row) has a part number only. Both are also shown
//! in the component's Properties (Product tab). A part number another
//! document of the product holds is refused; the part number of a part or
//! product document is changed in that document (by the workspace).

use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::part_number::{self, Edit, Owner};
use crate::product::{component_of, is_root_item, root_item, view_id, ComponentId, Source};

/// The command `asm_rename`.
#[derive(Default)]
pub struct RenameComponent {
    target: Option<ComponentId>,
    /// The product itself is chosen (its part number only).
    root: bool,
    name: String,
    part_number: String,
}

impl RenameComponent {
    pub fn new() -> Self {
        Self::default()
    }

    /// What holds the part number of the chosen row.
    fn owner(&self, cx: &Cx) -> Option<Owner> {
        if self.root {
            return Some(Owner::Document(cx.doc.meta.id.clone()));
        }
        let p = cx.doc.product()?;
        let comp = p.component(self.target?)?;
        Some(match &comp.source {
            Source::Document(id) => Owner::Document(id.clone()),
            Source::Component { .. } => Owner::Own(cx.doc.meta.id.clone(), comp.id),
        })
    }

    /// The part number the chosen row has now.
    fn current_part_number(&self, cx: &Cx) -> String {
        if self.root {
            return part_number::of(&cx.doc).to_owned();
        }
        let owner = self.owner(cx);
        if let Some(k) = cx
            .constraints
            .part_numbers
            .iter()
            .find(|k| Some(&k.owner) == owner.as_ref())
        {
            return k.part_number.clone();
        }
        let Some(p) = cx.doc.product() else {
            return String::new();
        };
        self.target
            .and_then(|c| p.component(c))
            .map_or_else(String::new, |comp| p.reference_name(comp).to_owned())
    }

    /// Why OK cannot change the part number, if it cannot.
    fn check_part_number(&self, cx: &Cx) -> Result<(), &'static str> {
        let pn = self.part_number.trim();
        if pn.is_empty() {
            return Err("err_part_number_empty");
        }
        let owner = self.owner(cx).ok_or("err_asm_rename_none")?;
        if pn != self.current_part_number(cx)
            && part_number::taken(&cx.constraints.part_numbers, &owner, pn)
        {
            return Err("err_part_number_taken");
        }
        Ok(())
    }

    /// Why OK cannot rename now, if it cannot.
    fn check(&self, cx: &Cx) -> Result<ComponentId, &'static str> {
        let c = self.target.ok_or("err_asm_rename_none")?;
        let name = self.name.trim();
        if name.is_empty() {
            return Err("err_asm_rename_empty");
        }
        let p = cx.doc.product().ok_or("err_asm_rename_none")?;
        let siblings = p.children(p.parent_of(c)).unwrap_or_default();
        if siblings.iter().any(|s| s.id != c && s.instance == name) {
            return Err("err_asm_rename_taken");
        }
        Ok(c)
    }
}

impl Command for RenameComponent {
    fn id(&self) -> &'static str {
        "asm_rename"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_rename"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.target
            .map(|c| SelItem::Feature(view_id(c, 0)))
            .into_iter()
            .collect()
    }

    fn fields(&self) -> Vec<Field> {
        let filled = if self.root {
            Some(Pick::Feature(root_item()))
        } else {
            self.target.map(|c| Pick::Feature(view_id(c, 0)))
        };
        let mut out = vec![Field {
            key: "f_component",
            value: FieldValue::Slot {
                filled,
                active: true,
            },
        }];
        if !self.root {
            out.push(Field {
                key: "f_instance_name",
                value: FieldValue::Edit,
            });
        }
        if self.root || self.target.is_some() {
            out.push(Field {
                key: "f_part_number",
                value: FieldValue::Edit,
            });
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_component", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.target = None;
            self.root = false;
            self.name.clear();
            self.part_number.clear();
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) | SelItem::Sub { feature: f, .. } = item {
            if is_root_item(*f) {
                self.root = true;
                self.target = None;
                self.name.clear();
                self.part_number = self.current_part_number(cx);
                return Flow::Continue;
            }
            let c = component_of(*f);
            if let Some(comp) = cx.doc.product().and_then(|p| p.component(c)) {
                self.root = false;
                self.target = Some(c);
                self.name = comp.instance.clone();
                self.part_number = self.current_part_number(cx);
            }
        }
        Flow::Continue
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_instance_name" => self.name.clone(),
            "f_part_number" => self.part_number.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_instance_name" => self.name = text.to_owned(),
            "f_part_number" => self.part_number = text.to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !self.root {
            self.check(cx)?;
        }
        if self.root || self.target.is_some() {
            self.check_part_number(cx)?;
        }
        let pn = self.part_number.trim().to_owned();
        let pn_changed = pn != self.current_part_number(cx);
        if self.root {
            if pn_changed {
                cx.doc.checkpoint();
                cx.doc.state.properties.part_number = Some(pn);
            }
            cx.selection = vec![SelItem::Feature(root_item())];
            return Ok(Flow::Finish);
        }
        let c = self.check(cx)?;
        let name = self.name.trim().to_owned();
        let same = cx
            .doc
            .product()
            .and_then(|p| p.component(c))
            .is_some_and(|comp| comp.instance == name);
        let owner = self.owner(cx);
        if !same || (pn_changed && matches!(owner, Some(Owner::Own(..)))) {
            cx.doc.checkpoint();
        }
        if let Some(comp) = cx.doc.product_mut().and_then(|p| p.component_mut(c)) {
            if !same {
                comp.instance = name;
            }
            if pn_changed {
                if let Source::Component { name, .. } = &mut comp.source {
                    *name = pn.clone();
                }
            }
        }
        // A document's part number is changed in that document.
        if pn_changed {
            if let Some(owner @ Owner::Document(_)) = owner {
                cx.constraints.part_number_edits.push(Edit::Set {
                    owner,
                    part_number: pn,
                });
            }
        }
        cx.selection = vec![SelItem::Feature(view_id(c, 0))];
        Ok(Flow::Finish)
    }
}
