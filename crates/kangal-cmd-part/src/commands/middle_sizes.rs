// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copy with Middle Sizes (docs/design/middle-sizes.md): lists the sizes that
//! carry a tolerance beside the middle of their limits, and opens a copy of
//! the part made at these middles.

use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::Lang;
use crate::middle_sizes::{at_middle, toleranced};
use crate::params::ParamError;

const SIZES: &str = "f_mid_sizes";
const STAY: &str = "f_mid_stay";

#[derive(Default)]
pub struct MiddleSizes {
    /// Of each size its name, the size, the deviations and the middle.
    rows: Vec<String>,
    /// The sizes that stay as typed, each with the reason.
    left: Vec<(String, ParamError)>,
}

impl Command for MiddleSizes {
    fn id(&self) -> &'static str {
        "middle_sizes"
    }

    fn prompt(&self) -> &'static str {
        "prompt_middle_sizes"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        let list = |key, rows| Field {
            key,
            value: FieldValue::List {
                rows,
                selected: None,
            },
        };
        let mut out = vec![list(SIZES, self.rows.len())];
        if !self.left.is_empty() {
            out.push(list(STAY, self.left.len()));
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            SIZES => self.rows.iter().map(ListRow::plain).collect(),
            STAY => {
                let said = |(name, why): &(String, ParamError)| {
                    ListRow::plain(format!("{name}: {}", why.text(Lang::default())))
                };
                self.left.iter().map(said).collect()
            }
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        if key != SIZES {
            return Vec::new();
        }
        ["mid_name", "mid_typed", "mid_deviations", "mid_middle"]
            .iter()
            .map(|k| crate::i18n::tr(lang, k).to_owned())
            .collect()
    }

    fn sync(&mut self, cx: &mut Cx) {
        let f = cx.options.number_format();
        let made = at_middle(&cx.doc);
        self.left = made
            .left
            .into_iter()
            .map(|(t, why)| (cx.doc.param_label(&t.parameter), why))
            .collect();
        self.rows = toleranced(&cx.doc)
            .iter()
            .map(|t| {
                let text = |v| f.param_text(t.kind, v);
                let deviations = match t.class.is_empty() {
                    true => format!("{} / {}", text(t.upper), text(t.lower)),
                    false => t.class.clone(),
                };
                [
                    cx.doc.param_label(&t.parameter),
                    text(t.nominal),
                    deviations,
                    text(t.middle()),
                ]
                .join("\t")
            })
            .collect();
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match self.rows.is_empty() {
            true => Err("err_middle_none"),
            false => Ok(()),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.rows.is_empty() {
            return Err("err_middle_none");
        }
        // The workspace has the documents: it opens the copy.
        cx.chain.copy_at_middle = true;
        Ok(Flow::Finish)
    }
}
