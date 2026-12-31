// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compare Open Documents (docs/design/shape-compare.md): two open parts,
//! products or drawings over each other. It changes neither.

use super::compare_view::CompareView;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, Scene};
use crate::compare_bridge::OpenDoc;
use crate::i18n::Lang;

#[derive(Default)]
pub struct CompareShapes {
    docs: Vec<OpenDoc>,
    older: Option<usize>,
    newer: Option<usize>,
    view: CompareView,
}

impl CompareShapes {
    /// The two chosen, when they can be compared.
    fn chosen(&self) -> Option<(&OpenDoc, &OpenDoc)> {
        let of = |k: Option<usize>| self.docs.get(k?);
        let (a, b) = (of(self.older)?, of(self.newer)?);
        (a.doc != b.doc && a.kind == b.kind).then_some((a, b))
    }
}

impl Command for CompareShapes {
    fn id(&self) -> &'static str {
        "compare_shapes"
    }
    fn prompt(&self) -> &'static str {
        "prompt_compare_shapes"
    }
    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.docs = cx.compare.docs.clone();
        // The document in front is the newer one, unless there is no other
        // of its kind.
        self.newer = (self.docs.iter()).position(|d| Some(d.doc) == cx.compare.active);
        let kind = self.newer.map(|k| self.docs[k].kind);
        let other = |(k, d): (usize, &OpenDoc)| Some(k) != self.newer && Some(d.kind) == kind;
        self.older = self.docs.iter().enumerate().position(other);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let list = |key, selected| Field {
            key,
            value: FieldValue::List {
                rows: self.docs.len(),
                selected,
            },
        };
        let mut out = vec![
            list("f_shc_older", self.older),
            list("f_shc_newer", self.newer),
            Field {
                key: "f_shc_compare",
                value: FieldValue::Button {
                    enabled: self.chosen().is_some(),
                },
            },
        ];
        out.extend(self.view.fields());
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        self.view.text(key, lang).unwrap_or_default()
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if !matches!(key, "f_shc_older" | "f_shc_newer") {
            return self.view.rows(key).unwrap_or_default();
        }
        let row = |d: &OpenDoc| ListRow {
            key: "",
            items: Vec::new(),
            text: Some(format!("{}  [{}]", d.name, d.kind)),
        };
        self.docs.iter().map(row).collect()
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        self.view.list_columns(key, lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.view.sync(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.view.set_field(key, value);
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let doc = row.filter(|&k| k < self.docs.len());
        match key {
            "f_shc_older" => self.older = doc,
            "f_shc_newer" => self.newer = doc,
            _ => return self.view.select_row(key, row),
        }
        self.view.clear();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_shc_compare" {
            cx.compare.order = self.chosen().map(|(a, b)| (a.doc, b.doc));
        }
        self.view.press(cx, key);
        Ok(Flow::Continue)
    }

    fn scene(&self) -> Option<&Scene> {
        self.view.scene()
    }

    fn sheet_instead(&self) -> Option<&kangal_kernel::draw2d::Sheet> {
        self.view.sheet()
    }

    /// The colours are what the view says.
    fn paints_selection(&self) -> bool {
        self.view.scene().is_none()
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
