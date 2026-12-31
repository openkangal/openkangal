// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clashes in Motion (docs/design/kinematics.md): which parts run into each
//! other while a command goes through its range, and from where to where.

use super::super::absent_rows::{AbsentRows, ABSENT};
use super::motion_text;
use super::range::Range;
use crate::asm_flexible::AsBuilt;
use crate::command::{
    number_text, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request, SelItem,
};
use crate::i18n::{tr, Lang};
use crate::kinematics::analysis::part_name;
use crate::kinematics::clashing::{clashing, Stretch};
use crate::kinematics::clashing_between::clashing_between;
use crate::product::view_id;
use crate::units::Quantity;

const STEPS: &str = "f_kin_cross_steps";
const BETWEEN: &str = "f_kin_cross_between";
const RUN: &str = "f_kin_cross_run";
const FOUND: &str = "f_kin_cross_found";
const NOTE: &str = "f_kin_cross_note";
const EXPORT: &str = "f_kin_cross_export";

pub struct ClashesInMotion {
    range: Range,
    /// What was found, with the names of the parts and the row in words.
    found: Option<Vec<(Stretch, [String; 2], String)>>,
    chosen: Option<usize>,
    /// How far apart the places looked at are, in words.
    apart: String,
    /// Also what begins and ends between two places is looked for; it takes
    /// longer.
    between: bool,
    /// Stretches between two places that it could not decide.
    open: usize,
    /// It ended before the end of the range.
    short: bool,
    absent: AbsentRows,
}

impl Default for ClashesInMotion {
    fn default() -> Self {
        ClashesInMotion {
            range: Range::new(72, 2000),
            found: None,
            chosen: None,
            apart: String::new(),
            between: false,
            open: 0,
            short: false,
            absent: AbsentRows::default(),
        }
    }
}

impl ClashesInMotion {
    pub fn new() -> Self {
        Self::default()
    }

    fn clear(&mut self) {
        self.found = None;
        self.chosen = None;
    }

    fn compute(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let (Some(p), Some(built)) = (cx.doc.product(), AsBuilt::of(cx)) else {
            return Err("err_asm_not_product");
        };
        let motion = self.range.motion().ok_or("err_kin_not_ready")?;
        self.absent = AbsentRows::of(cx, &[]);
        let positions = self.range.positions();
        let at = self.range.chosen();
        let found = match self.between {
            true => clashing_between(p, &built, at, &positions),
            false => clashing(p, &built, at, &positions).map(|found| (found, 0)),
        };
        let (found, open) = found.ok_or("err_kin_cancelled")?;
        self.open = open;
        let step = match &positions[..] {
            [a, b, ..] => (b.value - a.value).abs(),
            _ => 0.0,
        };
        self.apart = motion_text(cx, motion, step);
        self.short = positions.len() <= self.range.steps();
        let rows = found.into_iter().map(|s| {
            let names = [s.parts.0, s.parts.1].map(|c| part_name(p, &built, c));
            let key = match s.open {
                [true, true] => "kin_cross_all",
                [true, false] => "kin_cross_first",
                [false, true] => "kin_cross_last",
                [false, false] => "kin_cross_row",
            };
            let [from, to] = [s.from, s.to].map(|v| motion_text(cx, motion, v));
            let mut text = tr(Lang::En, key)
                .replacen("{a}", &names[0], 1)
                .replacen("{b}", &names[1], 1)
                .replacen("{from}", &from, 1)
                .replacen("{to}", &to, 1);
            if let Some((depth, at)) = s.deepest {
                let depth = cx.options.reading_format().text(Quantity::Length, depth);
                text += &tr(Lang::En, "kin_cross_deepest")
                    .replacen("{depth}", &depth, 1)
                    .replacen("{at}", &motion_text(cx, motion, at), 1);
            }
            (s, names, text)
        });
        self.found = Some(rows.collect());
        self.chosen = None;
        Ok(())
    }

    fn table(&self, cx: &Cx) -> String {
        let f = cx.options.reading_format();
        let (head, one) = self.range.column(&f);
        let (unit, mm) = f.column(Quantity::Length);
        let mut out =
            format!("part,other part,from {head},to {head},depth ({unit}),deepest at {head}\n");
        // A name with a comma in it stays one cell.
        let cell = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
        for (s, [a, b], _) in self.found.iter().flatten() {
            let [from, to] = [s.from, s.to].map(|v| number_text(v / one, 6));
            let deepest = s.deepest.map(|(d, at)| [d / mm, at / one]);
            let [depth, at] =
                deepest.map_or_else(Default::default, |d| d.map(|v| number_text(v, 6)));
            let names = [cell(a), cell(b)].join(",");
            out += &format!("{names},{from},{to},{depth},{at}\n");
        }
        out
    }
}

impl Command for ClashesInMotion {
    fn id(&self) -> &'static str {
        "kin_clashes"
    }

    fn prompt(&self) -> &'static str {
        "prompt_kin_cross"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.range.begin(cx)?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let button = |key| field(key, FieldValue::Button { enabled: true });
        let mut out: Vec<Field> = self.range.fields(STEPS).into();
        out.push(field(BETWEEN, FieldValue::Bool(self.between)));
        out.push(button(RUN));
        if let Some(found) = &self.found {
            out.extend(self.absent.field());
            if !found.is_empty() {
                let list = FieldValue::List {
                    rows: found.len(),
                    selected: self.chosen,
                };
                out.push(field(FOUND, list));
            }
            out.push(field(NOTE, FieldValue::Text));
            if !found.is_empty() {
                out.push(button(EXPORT));
            }
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            ABSENT => self.absent.rows(),
            FOUND => {
                let found = self.found.iter().flatten();
                found.map(|(.., text)| ListRow::plain(text)).collect()
            }
            _ => self.range.rows(),
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let Some(found) = self.found.as_ref().filter(|_| key == NOTE) else {
            return String::new();
        };
        let mut out = String::new();
        if found.is_empty() {
            out += tr(lang, "kin_cross_none");
            out.push(' ');
        }
        let every = match (self.between, self.open) {
            (false, _) => "kin_cross_every",
            (true, 0) => "kin_cross_between",
            (true, _) => "kin_cross_open",
        };
        out += &tr(lang, every).replacen("{}", &self.apart, 1).replacen(
            "{n}",
            &self.open.to_string(),
            1,
        );
        if self.short {
            out.push(' ');
            out += tr(lang, "kin_cross_short");
        }
        out
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            ABSENT => {}
            FOUND => {
                let rows = self.found.as_ref().map_or(0, Vec::len);
                self.chosen = row.filter(|r| *r < rows);
            }
            _ => {
                if self.range.choose(row) {
                    self.clear();
                }
            }
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (STEPS, FieldValue::Integer { value, .. }) => self.range.set_steps(value),
            (BETWEEN, FieldValue::Bool(on)) => self.between = on,
            _ => return,
        }
        self.clear();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            RUN => self.compute(cx)?,
            EXPORT => {
                cx.file_request = Some(FileRequest::Export {
                    name: format!("{} clashes in motion", cx.doc.state.name),
                    extension: "csv",
                    bytes: self.table(cx).into_bytes(),
                });
                cx.note = self.absent.note();
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        let found = self.found.as_ref();
        let chosen = self.chosen.and_then(|i| found?.get(i));
        chosen.map_or_else(Vec::new, |(s, ..)| {
            let parts = [s.parts.0, s.parts.1];
            parts.map(|c| SelItem::Feature(view_id(c, 0))).to_vec()
        })
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
