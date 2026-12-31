// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Part Number Conflict panel (`asm_part_number_conflict`,
//! docs/design/part-number.md): Existing Component would insert a document
//! whose part number another document of the product holds. The panel
//! offers a new part number (Rename: the inserted document takes it), the
//! document already there (Keep: an instance of it goes in instead), or
//! nothing (Cancel). The workspace opens it and carries out the answer
//! (`part_number::Edit::Resolve`).

use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};
use crate::i18n::tr;
use crate::part_number::{self, Conflict, Edit, Owner, Resolution};

#[derive(Default)]
pub struct PartNumberConflict {
    conflict: Option<Conflict>,
    name: String,
}

impl PartNumberConflict {
    pub fn new() -> Self {
        Self::default()
    }

    fn answer(&self, cx: &mut Cx, r: Resolution) -> Result<Flow, &'static str> {
        cx.constraints.part_number_edits.push(Edit::Resolve(r));
        Ok(Flow::Finish)
    }

    fn rename(&self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let c = self
            .conflict
            .as_ref()
            .ok_or("err_part_number_conflict_none")?;
        let name = self.name.trim();
        if name.is_empty() {
            return Err("err_part_number_empty");
        }
        let me = Owner::Document(c.inserted.clone());
        if name == c.part_number || part_number::taken(&cx.constraints.part_numbers, &me, name) {
            return Err("err_part_number_taken");
        }
        self.answer(cx, Resolution::Rename(name.to_owned()))
    }
}

impl Command for PartNumberConflict {
    fn id(&self) -> &'static str {
        "asm_part_number_conflict"
    }

    fn prompt(&self) -> &'static str {
        "prompt_part_number_conflict"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let c = cx
            .constraints
            .part_number_conflict
            .clone()
            .ok_or("err_part_number_conflict_none")?;
        self.name = c.proposed.clone();
        self.conflict = Some(c);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let keep = self
            .conflict
            .as_ref()
            .is_some_and(|c| matches!(c.existing, Owner::Document(_)));
        vec![
            Field {
                key: "f_pnc_what",
                value: FieldValue::Text,
            },
            Field {
                key: "f_pnc_new",
                value: FieldValue::Edit,
            },
            Field {
                key: "f_pnc_rename",
                value: FieldValue::Button { enabled: true },
            },
            Field {
                key: "f_pnc_keep",
                value: FieldValue::Button { enabled: keep },
            },
        ]
    }

    fn text(&self, key: &str, lang: crate::i18n::Lang) -> String {
        match (key, &self.conflict) {
            ("f_pnc_what", Some(c)) => tr(lang, "pnc_what")
                .replacen("{}", &c.inserted_name, 1)
                .replacen("{}", &c.part_number, 1),
            ("f_pnc_new", _) => self.name.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_pnc_new" {
            self.name = text.to_owned();
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_pnc_rename" => self.rename(cx),
            "f_pnc_keep" => {
                let keep = self
                    .conflict
                    .as_ref()
                    .is_some_and(|c| matches!(c.existing, Owner::Document(_)));
                if !keep {
                    return Err("err_part_number_keep");
                }
                self.answer(cx, Resolution::Keep)
            }
            _ => Ok(Flow::Continue),
        }
    }

    /// OK renames, as the panel's first choice.
    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.rename(cx)
    }
}
