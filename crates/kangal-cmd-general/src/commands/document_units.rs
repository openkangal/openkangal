// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Document Units: the unit system the document keeps in its file
//! (docs/design/document-units.md). No number of the document changes. The
//! decimal sign is offered beside it, since that is where people look for it;
//! it is the person's own and goes to the options, not into the file.

use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelItem};
use crate::i18n::{tr, Lang};
use crate::session::document_units::{at, place, CHOICES, COMMAND, ROW};
use crate::units::settings::{choose_sign, sign, SIGN, SIGNS};
use crate::units::UnitSystem;

#[derive(Default)]
pub struct DocumentUnits {
    units: Option<UnitSystem>,
    sign: usize,
}

impl Command for DocumentUnits {
    fn id(&self) -> &'static str {
        COMMAND
    }

    fn prompt(&self) -> &'static str {
        "prompt_document_units"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.units = cx.doc.units();
        self.sign = sign(&cx.options);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, options, selected| Field {
            key,
            value: FieldValue::Choice { options, selected },
        };
        vec![
            row(ROW, CHOICES, place(self.units)),
            row(SIGN.key, SIGNS, self.sign),
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let FieldValue::Choice { selected, .. } = value else {
            return;
        };
        if key == ROW {
            self.units = at(selected);
        } else if key == SIGN.key {
            self.sign = selected;
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        match key == SIGN.key {
            true => tr(lang, "o_decimal_sign_help").to_owned(),
            false => String::new(),
        }
    }

    fn pick(&mut self, _cx: &mut Cx, _item: &SelItem) -> Flow {
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if cx.doc.units() != self.units {
            cx.doc.checkpoint();
            cx.doc.set_units(self.units);
        }
        // No step of the document: undo leaves it.
        choose_sign(&mut cx.options, self.sign);
        Ok(Flow::Finish)
    }
}
