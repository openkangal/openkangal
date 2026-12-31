// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > All Drawings (docs/design/hand-over.md, "All drawings in one
//! run"): the drawings of what is in front and of all below it, as PDF, DXF
//! or both. It changes no document.

use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::drawings_out::{Found, From, Order, Outcome};
use crate::i18n::{tr, Lang};
use std::collections::BTreeSet;

pub struct ExportDrawings {
    found: Vec<Found>,
    /// Documents without a drawing.
    without: Vec<String>,
    /// The drawings that are not to be written, by permanent id.
    left_out: BTreeSet<String>,
    pdf: bool,
    dxf: bool,
    result: Option<Vec<Outcome>>,
}

impl Default for ExportDrawings {
    fn default() -> Self {
        ExportDrawings {
            found: Vec::new(),
            without: Vec::new(),
            left_out: BTreeSet::new(),
            pdf: true,
            dxf: false,
            result: None,
        }
    }
}

impl ExportDrawings {
    fn chosen(&self) -> Vec<String> {
        let taken = |f: &&Found| !self.left_out.contains(&f.id);
        let ids = self.found.iter().filter(taken);
        ids.map(|f| f.id.clone()).collect()
    }

    fn can_write(&self) -> bool {
        (self.pdf || self.dxf) && !self.chosen().is_empty()
    }
}

fn place_text(from: &From) -> String {
    match from {
        From::Open => tr(Lang::En, "dwo_open").to_owned(),
        From::Vault(label) => tr(Lang::En, "dwo_vault").replace("{}", label),
        From::File(at) => at.clone(),
    }
}

impl Command for ExportDrawings {
    fn id(&self) -> &'static str {
        "export_drawings"
    }

    fn prompt(&self) -> &'static str {
        "prompt_export_drawings"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sync(cx);
        self.result = None;
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let out = &mut cx.drawings_out;
        self.found = out.found.clone();
        self.without = out.without().into_iter().map(str::to_owned).collect();
        if let Some(result) = out.result.take() {
            self.result = Some(result);
        }
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let list = |rows| FieldValue::List {
            rows,
            selected: None,
        };
        let mut out = vec![field("f_dwo_found", list(self.found.len()))];
        if !self.without.is_empty() {
            out.push(field("f_dwo_without", list(self.without.len())));
        }
        out.push(field("f_dwo_pdf", FieldValue::Bool(self.pdf)));
        out.push(field("f_dwo_dxf", FieldValue::Bool(self.dxf)));
        let enabled = self.can_write();
        out.push(field("f_dwo_write", FieldValue::Button { enabled }));
        if let Some(rows) = &self.result {
            out.push(field("f_dwo_result", list(rows.len())));
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let row = |key, text: String| ListRow {
            key,
            items: Vec::new(),
            text: Some(text),
        };
        match key {
            "f_dwo_found" => {
                let one = |f: &Found| {
                    let shows = f.shows.join(", ");
                    let text = format!("{}  [{shows}]  {}", f.name, place_text(&f.from));
                    match self.left_out.contains(&f.id) {
                        true => row("dwo_out", text),
                        false => row("dwo_in", text),
                    }
                };
                self.found.iter().map(one).collect()
            }
            "f_dwo_without" => {
                let names = self.without.iter();
                names.map(|n| row("", n.clone())).collect()
            }
            "f_dwo_result" => {
                let rows = self.result.iter().flatten();
                rows.map(|r| row("", r.cells().join("\t"))).collect()
            }
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        let heads = ["dwo_shows", "dwo_drawing", "dwo_files", "dwo_missing"];
        match key {
            "f_dwo_result" => heads.iter().map(|k| tr(lang, k).to_owned()).collect(),
            _ => Vec::new(),
        }
    }

    /// A click takes a drawing out or in again.
    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let row = row.filter(|_| key == "f_dwo_found");
        let Some(f) = row.and_then(|k| self.found.get(k)) else {
            return;
        };
        if !self.left_out.remove(&f.id) {
            self.left_out.insert(f.id.clone());
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_dwo_pdf", FieldValue::Bool(on)) => self.pdf = on,
            ("f_dwo_dxf", FieldValue::Bool(on)) => self.dxf = on,
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_dwo_write" && self.can_write() {
            self.result = None;
            cx.drawings_out.order = Some(Order {
                ids: self.chosen(),
                pdf: self.pdf,
                dxf: self.dxf,
            });
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
