// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Open Parts of a File (docs/design/import.md, "Choosing before
//! reading"): the products of a STEP file with a tick each, told before any
//! shape is read; what is not ticked is not translated.

use crate::command::{Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request};
use crate::import::step::Listed;
use crate::product_file::{Order, Read, OPEN};
use std::collections::HashSet;
use std::sync::Arc;

const FILE: &str = "f_pf_file";
const LIST: &str = "f_pf_products";
const WRITE: &str = "f_pf_open";

#[derive(Default)]
pub struct OpenParts {
    file: Option<Arc<Read>>,
    listed: Option<Result<Arc<Vec<Listed>>, String>>,
    /// The products that are not wanted.
    left_out: HashSet<u64>,
}

impl OpenParts {
    fn products(&self) -> &[Listed] {
        match &self.listed {
            Some(Ok(all)) => all,
            _ => &[],
        }
    }

    /// The rows of the product in `row` and of all below it.
    fn below(&self, row: usize) -> &[Listed] {
        let all = &self.products()[row..];
        let depth = all[0].depth;
        let more = all[1..].iter().take_while(|p| p.depth > depth).count();
        &all[..=more]
    }

    /// So many shapes are read, of so many.
    fn shapes(&self) -> (usize, usize) {
        let mut seen = HashSet::new();
        let each = self.products().iter().filter(|p| seen.insert(p.id));
        let (mut some, mut all) = (0, 0);
        for p in each {
            all += p.shapes;
            if !self.left_out.contains(&p.id) {
                some += p.shapes;
            }
        }
        (some, all)
    }

    /// Is all of the product in `row`, some of it or nothing wanted?
    fn tick(&self, row: usize) -> &'static str {
        let shapes = self.below(row).iter().filter(|p| p.shapes > 0);
        let out = shapes.clone().filter(|p| self.left_out.contains(&p.id));
        match (out.count(), shapes.count()) {
            (0, _) => "pf_in",
            (n, all) if n == all => "pf_out",
            _ => "pf_some",
        }
    }
}

impl Command for OpenParts {
    fn id(&self) -> &'static str {
        OPEN
    }

    fn prompt(&self) -> &'static str {
        match self.products().is_empty() {
            true => "prompt_pf_file",
            false => "prompt_pf_choose",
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
        cx.product_file = Default::default();
        cx.file_request = Some(FileRequest::Import);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let there = &cx.product_file;
        let same = match (&self.file, &there.file) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.file = there.file.clone();
            self.listed = there.listed.clone();
            self.left_out.clear();
        }
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let mut out = vec![field(FILE, FieldValue::Button { enabled: true })];
        if self.listed.is_some() {
            out.push(field("f_pf_state", FieldValue::Text));
        }
        if !self.products().is_empty() {
            let list = FieldValue::List {
                rows: self.products().len(),
                selected: None,
            };
            out.push(field(LIST, list));
            let enabled = self.shapes().0 > 0;
            out.push(field(WRITE, FieldValue::Button { enabled }));
        }
        out
    }

    fn text(&self, key: &str, lang: crate::i18n::Lang) -> String {
        if key != "f_pf_state" {
            return String::new();
        }
        match (&self.listed, &self.file) {
            (Some(Err(why)), _) => why.clone(),
            (Some(Ok(_)), Some(file)) => {
                let (some, all) = self.shapes();
                let name = file.name.rsplit(['/', '\\']).next().unwrap_or(&file.name);
                let text = crate::i18n::tr(lang, "pf_state").replace("{file}", name);
                (text.replace("{n}", &some.to_string())).replace("{all}", &all.to_string())
            }
            _ => String::new(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LIST {
            return Vec::new();
        }
        let one = |(row, p): (usize, &Listed)| {
            let times = match p.times {
                1 => String::new(),
                n => format!("  x{n}"),
            };
            ListRow {
                key: self.tick(row),
                items: Vec::new(),
                text: Some(format!("{}{}{times}", "    ".repeat(p.depth), p.name)),
            }
        };
        self.products().iter().enumerate().map(one).collect()
    }

    /// A click takes a product and all below it out, or in again.
    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let count = self.products().len();
        let Some(row) = row.filter(|r| key == LIST && *r < count) else {
            return;
        };
        let ids: Vec<u64> = self.below(row).iter().map(|p| p.id).collect();
        match self.tick(row) {
            "pf_in" => self.left_out.extend(ids),
            _ => ids.iter().for_each(|id| {
                self.left_out.remove(id);
            }),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            FILE => cx.file_request = Some(FileRequest::Import),
            WRITE if self.shapes().0 > 0 => {
                cx.product_file.order = Some(Order::Open(self.left_out.clone()));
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
