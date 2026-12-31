// SPDX-License-Identifier: AGPL-3.0-or-later
//! New Version from File (`asm_new_version`, docs/design/hand-over.md, "A new
//! version of a product"): what a newer STEP file of the product in front has
//! otherwise, part by part, and what of it is taken over.

use crate::command::{Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::product_file::{Compared, Fate, Order, PartRow, RENEW};
use std::collections::BTreeSet;
use std::sync::Arc;

const FILE: &str = "f_pf_file";
const LIST: &str = "f_pnv_parts";
const TAKE: &str = "f_pnv_take";

#[derive(Default)]
pub struct NewVersion {
    compared: Option<Result<Arc<Compared>, String>>,
    /// The rows that are not taken over.
    left: BTreeSet<usize>,
    done: Option<Vec<String>>,
}

impl NewVersion {
    fn rows_found(&self) -> &[PartRow] {
        match &self.compared {
            Some(Ok(c)) => &c.rows,
            _ => &[],
        }
    }

    fn taken(&self) -> Vec<usize> {
        let rows = self.rows_found().iter().enumerate();
        let taken = rows.filter(|(k, r)| r.fate.is_choice() && !self.left.contains(k));
        taken.map(|(k, _)| k).collect()
    }
}

impl Command for NewVersion {
    fn id(&self) -> &'static str {
        RENEW
    }

    fn prompt(&self) -> &'static str {
        match (self.done.is_some(), self.rows_found().is_empty()) {
            (true, _) => "prompt_pnv_done",
            (_, true) => "prompt_pnv_file",
            _ => "prompt_pnv_choose",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_product() {
            return Err("err_pnv_product");
        }
        cx.product_file = Default::default();
        cx.file_request = Some(FileRequest::Import);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let there = &mut cx.product_file;
        if let Some(done) = there.done.take() {
            self.done = Some(done);
            return;
        }
        let same = match (&self.compared, &there.compared) {
            (Some(Ok(a)), Some(Ok(b))) => Arc::ptr_eq(a, b),
            (Some(Err(a)), Some(Err(b))) => a == b,
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.compared = there.compared.clone();
            self.left.clear();
            self.done = None;
        }
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let list = |rows| FieldValue::List {
            rows,
            selected: None,
        };
        let mut out = vec![field(FILE, FieldValue::Button { enabled: true })];
        if self.compared.is_some() {
            out.push(field("f_pnv_state", FieldValue::Text));
        }
        if !self.rows_found().is_empty() {
            out.push(field(LIST, list(self.rows_found().len())));
            let enabled = self.done.is_none();
            out.push(field(TAKE, FieldValue::Button { enabled }));
        }
        if let Some(done) = &self.done {
            out.push(field("f_pnv_done", list(done.len())));
        }
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key != "f_pnv_state" {
            return String::new();
        }
        match &self.compared {
            Some(Err(why)) => why.clone(),
            Some(Ok(c)) => {
                let as_it_was = |r: &&PartRow| r.fate == Fate::Same;
                let same = c.rows.iter().filter(as_it_was).count();
                let text = tr(lang, "pnv_state").replace("{file}", &c.file);
                let text = text.replace("{n}", &(c.rows.len() - same).to_string());
                text.replace("{all}", &c.rows.len().to_string())
            }
            None => String::new(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            LIST => {
                let one = |(k, r): (usize, &PartRow)| {
                    let tick = match (r.fate.is_choice(), self.left.contains(&k)) {
                        (false, _) => "",
                        (_, true) => "pnv_leave",
                        (_, false) => "pnv_take",
                    };
                    let cells = [&*r.old_name, &*r.new_name, tr(Lang::En, r.fate.key())];
                    ListRow {
                        key: tick,
                        items: Vec::new(),
                        text: Some(cells.join("\t")),
                    }
                };
                self.rows_found().iter().enumerate().map(one).collect()
            }
            "f_pnv_done" => {
                let lines = self.done.iter().flatten();
                lines.map(|l| ListRow::plain(l.clone())).collect()
            }
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        let heads = ["pnv_here", "pnv_file", "pnv_what"];
        match key {
            LIST => heads.iter().map(|k| tr(lang, k).to_owned()).collect(),
            _ => Vec::new(),
        }
    }

    /// A click leaves a row out, or takes it again.
    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let Some(row) = row.filter(|_| key == LIST && self.done.is_none()) else {
            return;
        };
        let choice = self.rows_found().get(row).map(|r| r.fate.is_choice());
        if choice == Some(true) && !self.left.remove(&row) {
            self.left.insert(row);
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            FILE => cx.file_request = Some(FileRequest::Import),
            TAKE if self.done.is_none() && !self.rows_found().is_empty() => {
                cx.product_file.order = Some(Order::Renew(self.taken()));
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // The file is not kept.
        cx.product_file = Default::default();
        Ok(Flow::Finish)
    }
}
