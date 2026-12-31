// SPDX-License-Identifier: AGPL-3.0-or-later
//! Save as Template: the features, a name, the elements they stand on and
//! the values to ask for, each with a name of its own. With exactly the
//! features of a template selected it edits that template.

use super::{dialog, remember, row};
use crate::command::{
    Cell, Command, Cx, Field, FieldValue, FileRequest, Flow, Pick, Request, SelFilter, SelItem,
    Sheet, SheetRow,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::template::{Template, TemplateSource, TemplateValue, Value};
use crate::units::NumberFormat;
use std::sync::Arc;

const NAME: &str = "f_tpl_name";
const COMMENT: &str = "f_tpl_comment";
const WORDS: &str = "f_tpl_words";
const FEATURES: &str = "f_tpl_features";
const INPUTS: &str = "f_tpl_inputs";
const VALUES: &str = "f_tpl_values";
const FILE: &str = "f_tpl_save_file";
const YES: &str = "tpl_yes";
const NO: &str = "tpl_no";

pub struct SaveTemplate {
    items: Vec<SelItem>,
    shown: Option<Pick>,
    template: Template,
    /// Every number of the features; those in the template are asked for.
    numbers: Vec<Value>,
    units: NumberFormat,
    lang: Lang,
}

impl SaveTemplate {
    /// The empty dialog; the session offers the selection to its box next.
    pub fn new(cx: &Cx) -> Self {
        let mut made = SaveTemplate {
            items: Vec::new(),
            shown: None,
            template: Template {
                name: cx.doc.state.organisation.next_template_name(),
                ..Template::default()
            },
            numbers: Vec::new(),
            units: NumberFormat::default(),
            lang: Lang::En,
        };
        let selected: Vec<FeatureId> = cx.selected_features().collect();
        let set = cx.doc.copy_set(&selected);
        let templates = &cx.doc.state.organisation.templates;
        if let Some(kept) = templates.iter().find(|t| t.features == set) {
            made.template = kept.clone();
        }
        made
    }

    /// The template of the features held now, with the names given so far.
    fn renew(&mut self, cx: &Cx) {
        let ids: Vec<FeatureId> = self
            .items
            .iter()
            .filter_map(|i| match i {
                SelItem::Feature(f) => Some(*f),
                _ => None,
            })
            .collect();
        let features = cx.doc.copy_set(&ids);
        if features == self.template.features {
            return;
        }
        let mut new = cx.doc.new_template(&self.template.name, &ids);
        new.comment.clone_from(&self.template.comment);
        new.words.clone_from(&self.template.words);
        // Other features of the same template: its next version.
        new.id.clone_from(&self.template.id);
        new.mark.clone_from(&self.template.mark);
        new.version = self.template.version;
        for input in &mut new.inputs {
            let old = self.template.inputs.iter();
            if let Some(old) = old.into_iter().find(|o| o.element == input.element) {
                input.name.clone_from(&old.name);
            }
        }
        for value in &mut new.values {
            let old = self.template.values.iter();
            if let Some(old) = old.into_iter().find(|o| o.param == value.param) {
                value.name.clone_from(&old.name);
            }
        }
        self.template = new;
    }

    fn asked(&self, number: &Value) -> Option<usize> {
        let mut values = self.template.values.iter();
        values.position(|v| v.param == number.param)
    }

    /// Offers number `at` under `name`, or no longer (`None`).
    fn offer(&mut self, at: usize, name: Option<String>) {
        let Some(number) = self.numbers.get(at) else {
            return;
        };
        match (self.asked(number), name) {
            (Some(i), Some(name)) => self.template.values[i].name = name,
            (Some(i), None) => {
                self.template.values.remove(i);
            }
            (None, Some(name)) => self.template.values.push(TemplateValue {
                name,
                param: number.param.clone(),
            }),
            (None, None) => {}
        }
    }

    fn ready(&self) -> Result<(), &'static str> {
        if self.template.features.is_empty() {
            return Err("err_template_empty");
        }
        Ok(())
    }

    /// The template with its values in the order of the features.
    fn finished(&self) -> Template {
        let mut template = self.template.clone();
        let place = |v: &TemplateValue| self.numbers.iter().position(|n| n.param == v.param);
        template.values.sort_by_key(place);
        template
    }

    fn input_rows(&self) -> Vec<SheetRow> {
        let inputs = self.template.inputs.iter();
        inputs
            .map(|i| SheetRow::of(vec![Cell::typed(i.name.clone(), true)]))
            .collect()
    }

    fn value_rows(&self) -> Vec<SheetRow> {
        let word = |key| tr(self.lang, key).to_owned();
        let row = |n: &Value| {
            let asked = self.asked(n).map(|i| &self.template.values[i]);
            let name = asked.map_or(&n.name, |v| &v.name).clone();
            SheetRow::of(vec![
                Cell::typed(name, asked.is_some()),
                Cell::text(self.units.param_text(n.kind, n.now)),
                Cell::chosen(
                    word(if asked.is_some() { YES } else { NO }),
                    [word(YES), word(NO)],
                    true,
                ),
            ])
        };
        self.numbers.iter().map(row).collect()
    }
}

impl Command for SaveTemplate {
    fn id(&self) -> &'static str {
        "template_save"
    }

    fn prompt(&self) -> &'static str {
        if self.items.is_empty() {
            "prompt_template_save"
        } else {
            "prompt_template_save_ok"
        }
    }

    fn request(&self) -> Request {
        dialog(SelFilter::TreeNode)
    }

    fn held(&self) -> Vec<SelItem> {
        self.items.clone()
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.ready())
    }

    fn fields(&self) -> Vec<Field> {
        let table = |rows| FieldValue::Table {
            rows,
            selected: None,
        };
        let enabled = self.ready().is_ok();
        let mut rows = vec![
            row(NAME, FieldValue::Edit),
            row(COMMENT, FieldValue::Edit),
            row(WORDS, FieldValue::Edit),
            row(
                FEATURES,
                FieldValue::Slot {
                    filled: self.shown,
                    active: true,
                },
            ),
        ];
        if enabled {
            rows.push(row(INPUTS, table(self.template.inputs.len())));
            rows.push(row(VALUES, table(self.numbers.len())));
        }
        rows.push(row(FILE, FieldValue::Button { enabled }));
        rows
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            NAME => self.template.name.clone(),
            COMMENT => self.template.comment.clone(),
            WORDS => self.template.words.clone(),
            _ => String::new(),
        }
    }

    fn sheet(&self, key: &str) -> Sheet {
        let heads = |keys: &[&'static str]| keys.iter().map(|k| tr(self.lang, k).into()).collect();
        match key {
            INPUTS => Sheet {
                columns: heads(&["tpl_col_name"]),
                rows: self.input_rows(),
            },
            VALUES => Sheet {
                columns: heads(&["tpl_col_name", "tpl_col_value", "tpl_col_asked"]),
                rows: self.value_rows(),
            },
            _ => Sheet::default(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        match key {
            NAME if text.is_empty() => return Err("err_organise_name"),
            NAME => text.clone_into(&mut self.template.name),
            COMMENT => text.clone_into(&mut self.template.comment),
            WORDS => text.clone_into(&mut self.template.words),
            _ => {}
        }
        Ok(())
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        key: &str,
        (line, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        let text = text.trim();
        if text.is_empty() {
            return Err("err_organise_name");
        }
        match (key, column) {
            (INPUTS, 0) => {
                if let Some(input) = self.template.inputs.get_mut(line) {
                    text.clone_into(&mut input.name);
                }
            }
            (VALUES, 0) => self.offer(line, Some(text.to_owned())),
            (VALUES, 2) => {
                let asked = text == tr(self.lang, YES);
                let name = self.numbers.get(line).map(|n| n.name.clone());
                self.offer(line, name.filter(|_| asked));
            }
            _ => {}
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (FEATURES, FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.items.clear();
        }
    }

    fn pick(&mut self, _cx: &mut Cx, item: &SelItem) -> Flow {
        // A face stands for the feature that made it.
        let item = match item {
            SelItem::Sub { feature, .. } => SelItem::Feature(*feature),
            other => other.clone(),
        };
        crate::commands::organise::toggle(&mut self.items, &item);
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.items
            .retain(|i| matches!(i, SelItem::Feature(f) if cx.doc.feature(*f).is_some()));
        self.shown = crate::commands::organise::shown(cx, &self.items);
        self.renew(cx);
        self.numbers = cx.doc.numbers_of(&self.template);
        self.units = cx.options.number_format();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == FILE {
            self.ready()?;
            let mut template = self.finished();
            cx.doc.settle_template(&mut template);
            // OK keeps the same one in the part.
            self.template = template.clone();
            let document = cx.doc.template_document(&template);
            cx.file_request = Some(FileRequest::Export {
                name: self.template.name.clone(),
                extension: crate::format::EXTENSION,
                bytes: document.to_json().into_bytes(),
            });
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.ready()?;
        let mut template = self.finished();
        // Saved over one of its name: that one's next version.
        if let Some(old) = cx.doc.state.organisation.template(&template.name) {
            if template.id.is_empty() {
                template.id.clone_from(&old.id);
                template.mark.clone_from(&old.mark);
                template.version = old.version;
            }
        }
        cx.doc.settle_template(&mut template);
        cx.doc.checkpoint();
        cx.doc.state.organisation.put_template(template.clone());
        let document = Arc::new(cx.doc.without_history());
        remember(cx, TemplateSource::new(document, template));
        Ok(Flow::Finish)
    }
}
