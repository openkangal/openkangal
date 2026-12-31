// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld List (`asm_weld_list`, docs/design/welds.md): every weld of the
//! product with its size, its length and its metal, what wire that takes and
//! how long it burns, and all of them together.

use super::form::kind_of;
use crate::command::{
    more_heading, Cell, Command, Cx, Field, FieldValue, FileRequest, Flow, Request, SelItem, Sheet,
    SheetRow,
};
use crate::i18n::{tr, Lang};
use crate::product::{constraint_item, Product};
use crate::units::{NumberFormat, Quantity as Q};
use crate::welds::section::Work;
use crate::welds::words::{length_text, size_text};
use crate::welds::{Now, Seam, SeamId};

const WELDS: &str = "f_weld_list";
const TOTAL: &str = "f_weld_total";
const YIELD: &str = "f_weld_yield";
const RATE: &str = "f_weld_rate";
const SHARE: &str = "f_weld_share";
const SAVE: &str = "f_weld_save";
const COLUMNS: [&str; 10] = [
    "weld_col_number",
    "weld_col_kind",
    "weld_col_size",
    "weld_col_length",
    "weld_col_parts",
    "weld_col_process",
    "weld_col_metal",
    "weld_col_wire",
    "weld_col_time",
    "weld_col_note",
];

/// One weld of the list.
struct Line {
    id: SeamId,
    kind: &'static str,
    parts: String,
    process: String,
    size: String,
    pieces: String,
    now: Now,
}

impl Line {
    fn of(p: &Product, w: &Seam, now: &Now) -> Line {
        let part = |side: usize| {
            let component = w.sides[side].first().map(|r| r.component);
            let component = component.and_then(|c| p.component(c));
            component.map_or("", |c| c.instance.as_str())
        };
        let process = [w.process.as_str(), w.quality.as_str()];
        let process: Vec<&str> = process.into_iter().filter(|t| !t.is_empty()).collect();
        Line {
            id: w.id,
            kind: kind_of(&w.bead),
            parts: format!("{} - {}", part(0), part(1)),
            process: process.join(" / "),
            size: size_text(&w.bead),
            pieces: length_text(w, now),
            now: now.clone(),
        }
    }
}

pub struct WeldList {
    lines: Vec<Line>,
    chosen: Option<usize>,
    work: Work,
    lang: Lang,
    format: NumberFormat,
}

impl WeldList {
    pub fn new() -> WeldList {
        WeldList {
            lines: Vec::new(),
            chosen: None,
            work: Work::default(),
            lang: Lang::default(),
            format: NumberFormat::default(),
        }
    }

    /// The wire, kg, and the time, minutes, as texts; empty for a rate that is
    /// none.
    fn work_texts(&self, mass: f64) -> [String; 2] {
        if !self.work.is_usable() {
            return Default::default();
        }
        let [wire, minutes] = self.work.of(mass);
        [
            self.format.result(Q::Mass, wire),
            crate::command::number_text(minutes, 1),
        ]
    }

    fn cells(&self, l: &Line) -> Vec<String> {
        let there = l.now.runs_somewhere();
        let mut length = String::new();
        let mut metal: [String; 3] = Default::default();
        if there {
            length = self.format.result(Q::Length, l.now.length);
            if !l.pieces.is_empty() {
                length = format!("{length}: {}", l.pieces);
            }
            let [wire, time] = self.work_texts(l.now.mass);
            metal = [self.format.result(Q::Mass, l.now.mass), wire, time];
        }
        let [mass, wire, time] = metal;
        let note = l.now.problem.map_or("", |key| tr(self.lang, key));
        vec![
            l.now.number.to_string(),
            tr(self.lang, l.kind).to_owned(),
            l.size.clone(),
            length,
            l.parts.clone(),
            l.process.clone(),
            mass,
            wire,
            time,
            note.to_owned(),
        ]
    }

    fn total(&self) -> String {
        let sum = |of: fn(&Now) -> f64| self.lines.iter().map(|l| of(&l.now)).sum::<f64>();
        let mass = sum(|n| n.mass);
        let [wire, time] = self.work_texts(mass);
        let away = self.lines.iter().filter(|l| !l.now.runs_somewhere());
        let text = tr(self.lang, "weld_total")
            .replacen("{}", &self.format.result(Q::Length, sum(|n| n.length)), 1)
            .replacen("{}", &self.format.result(Q::Mass, mass), 1)
            .replacen("{}", &wire, 1)
            .replacen("{}", &time, 1);
        match away.count() {
            0 => text,
            n => {
                let missing = tr(self.lang, "weld_total_without").replace("{}", &n.to_string());
                format!("{text}. {missing}")
            }
        }
    }

    fn table(&self) -> String {
        let cell = |t: &String| format!("\"{}\"", t.replace('"', "\"\""));
        let line = |of: Vec<String>| of.iter().map(cell).collect::<Vec<_>>().join(",") + "\n";
        let heads = COLUMNS.map(|c| tr(self.lang, c).to_owned());
        let rows = self.lines.iter().map(|l| line(self.cells(l)));
        line(heads.into()) + &rows.collect::<String>()
    }
}

impl Command for WeldList {
    fn id(&self) -> &'static str {
        "asm_weld_list"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_weld_list"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        let Some(p) = cx.doc.product() else { return };
        let seams = &cx.constraints.seams;
        let line = |w: &Seam| {
            let now = seams.iter().find(|n| n.number == w.number)?;
            Some(Line::of(p, w, now))
        };
        self.lines = p.welds.iter().filter_map(line).collect();
        self.lines.sort_by_key(|l| l.now.number);
        self.chosen = self.chosen.filter(|i| *i < self.lines.len());
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let table = FieldValue::Table {
            rows: self.lines.len(),
            selected: self.chosen,
        };
        let enabled = !self.lines.is_empty();
        vec![
            row(WELDS, table),
            row(TOTAL, FieldValue::Text),
            row(SAVE, FieldValue::Button { enabled }),
            more_heading(),
            row(YIELD, FieldValue::Number(100.0 * self.work.yield_of_wire)),
            row(RATE, FieldValue::Number(self.work.rate)),
            row(SHARE, FieldValue::Number(100.0 * self.work.share)),
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let FieldValue::Number(v) = value else { return };
        match key {
            YIELD => self.work.yield_of_wire = 0.01 * v,
            RATE => self.work.rate = v,
            SHARE => self.work.share = 0.01 * v,
            _ => {}
        }
    }

    fn sheet(&self, _key: &str) -> Sheet {
        let row = |l: &Line| SheetRow::of(self.cells(l).into_iter().map(Cell::text).collect());
        Sheet {
            columns: COLUMNS.map(|c| tr(self.lang, c).to_owned()).into(),
            rows: self.lines.iter().map(row).collect(),
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            TOTAL => self.total(),
            _ => String::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == WELDS {
            self.chosen = row.filter(|i| *i < self.lines.len());
            let id = self.chosen.map(|i| constraint_item(self.lines[i].id));
            cx.selection = id.map(SelItem::Feature).into_iter().collect();
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == SAVE && !self.lines.is_empty() {
            cx.file_request = Some(FileRequest::Export {
                name: format!("{} welds", cx.doc.state.name),
                extension: "csv",
                bytes: self.table().into_bytes(),
            });
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        match self.work.is_usable() {
            true => Ok(Flow::Finish),
            false => Err("err_weld_work"),
        }
    }
}
