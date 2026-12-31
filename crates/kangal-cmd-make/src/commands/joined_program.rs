// SPDX-License-Identifier: AGPL-3.0-or-later
//! One Program of Kept Paths: drills and flat cutters of several paths in one
//! file, in the order the person gave them, and what each finds of the raw
//! piece (docs/design/tool-paths.md, "One program of several paths"). It
//! changes no document.

use super::clamped::Clamped;
use super::kept_path::{state, State};
use super::kept_work::{is_joined, made};
use super::program::{hits, picture, Program, Work, KEPT as PROGRAM};
use super::words::filled;
use super::{kept_rows, subject};
use crate::build::Shape;
use crate::command::{
    more_heading, Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, RowSign,
    SelFilter, SelItem,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::shop_notes::{KeptPath, KeptValue};
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_paths::moves::Move;
use kangal_paths::steps::{Raw, Tip};
use std::collections::BTreeSet;

const ROWS: &str = "f_joi_list";
const BODY: &str = "f_joi_raw";
const ABOVE: &str = "f_joi_above";
const SAID: &str = "f_joi_said";
const PICTURE: &str = "f_tpa_picture";
const WRITE: &str = "f_tpa_write";

/// The row of Mill Program that tells how high the raw piece is.
const MILL_RAW: &str = "f_mil_raw";

struct Step {
    path: KeptPath,
    made: Result<(Vec<Work>, Clamped), String>,
    /// mm3, of what the steps before it left; `None`: it is not in the program.
    removed: Option<f64>,
}

impl Step {
    fn can_go(&self) -> bool {
        is_joined(&self.path.command)
    }
}

#[derive(Default)]
pub struct JoinedProgram {
    steps: Vec<Step>,
    /// By name.
    without: BTreeSet<String>,
    /// The paths and their states `steps` was made from.
    from: Vec<(KeptPath, State)>,
    body: Option<FeatureId>,
    /// Of that body.
    raw: Option<Shape>,
    /// Typed; else the highest one told in a path.
    above: Option<f64>,
    name: String,
    program: Program,
    /// All tools one after the other, and why they may not be written.
    works: Vec<Work>,
    wrong: String,
    left: f64,
    reading: NumberFormat,
    lang: Lang,
}

/// Gives every tool a number of its own; the same tool keeps it.
fn number(works: &mut [Work], first: u32) {
    let mut known: Vec<(String, [f64; 2])> = Vec::new();
    for w in works {
        let size = [w.radius, w.end];
        for m in &mut w.moves {
            let Move::Tool { number, name, .. } = m else {
                continue;
            };
            let same = |k: &(String, [f64; 2])| k.0 == *name && k.1 == size;
            let at = known.iter().position(same).unwrap_or_else(|| {
                known.push((name.clone(), size));
                known.len() - 1
            });
            *number = first + at as u32;
        }
    }
}

fn end_of(moves: &[Move], before: Option<DVec3>) -> Option<DVec3> {
    let goes = |m: &&Move| {
        let rests = matches!(m, Move::Tool { .. } | Move::Note(_) | Move::Wait(_));
        !rests
    };
    let to = |at: Option<DVec3>, m: &Move| Some(m.end(at.unwrap_or(DVec3::ZERO)));
    moves.iter().filter(goes).fold(before, to)
}

impl JoinedProgram {
    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn is_in(&self, step: &Step) -> bool {
        step.can_go() && !self.without.contains(&step.path.name)
    }

    /// Makes the paths anew when one of them or the part is another.
    fn read(&mut self, cx: &mut Cx) {
        let paths = cx.doc.state.shop.paths.clone();
        let from: Vec<_> = (paths.iter()).map(|p| (p.clone(), state(cx, p))).collect();
        if from == self.from {
            return;
        }
        self.from = from;
        self.steps = (paths.into_iter())
            .map(|path| Step {
                made: made(cx, &path),
                path,
                removed: None,
            })
            .collect();
        self.renew();
    }

    fn told_above(&self) -> f64 {
        let of = |s: &Step| match s.path.rows.get(MILL_RAW) {
            Some(KeptValue::Length(v)) if self.is_in(s) => *v,
            _ => 0.0,
        };
        self.steps.iter().map(of).fold(0.0, f64::max)
    }

    fn raw_piece(&self, on: &Clamped, cell: f64) -> Result<Raw, String> {
        let Some(shape) = &self.raw else {
            let above = self.above.unwrap_or_else(|| self.told_above());
            return Ok(Raw::block(on.lo, on.hi + DVec3::Z * above, cell));
        };
        if Shape::ptr_eq(shape, &on.shape) {
            return Err(self.word("joi_own_body"));
        }
        // As fine as it is shown: the travel height is far above that.
        let tris = shape.mesh.tris.iter();
        let all: Vec<_> = tris.map(|t| t.p.map(|p| on.place(p))).collect();
        Raw::body(&all, cell).ok_or_else(|| self.word("err_tpa_shape"))
    }

    fn renew(&mut self) {
        self.works.clear();
        self.wrong.clear();
        self.steps.iter_mut().for_each(|s| s.removed = None);
        match self.joined() {
            Ok((works, wrong, removed, left)) => {
                self.works = works;
                self.wrong = wrong;
                self.left = left;
                for (i, v) in removed {
                    self.steps[i].removed = Some(v);
                }
            }
            Err(why) => self.wrong = why,
        }
    }

    /// All tools, what is wrong, what each step takes away, what is left.
    #[allow(clippy::type_complexity)]
    fn joined(&self) -> Result<(Vec<Work>, String, Vec<(usize, f64)>, f64), String> {
        let name = |s: &Step| s.path.name.clone();
        let mut all = Vec::new();
        for (i, s) in self.steps.iter().enumerate().filter(|s| self.is_in(s.1)) {
            match &s.made {
                Ok(m) => all.push((i, s, m)),
                Err(why) => {
                    let said = self.word("joi_not_made");
                    return Err(filled(&said, &[name(s), why.clone()]));
                }
            }
        }
        let Some((_, first, (_, on))) = all.first().copied() else {
            return Err(self.word("joi_none"));
        };
        if let Some((_, s, _)) = all.iter().find(|(_, _, m)| !m.1.is_as(on)) {
            let said = self.word("joi_other_way");
            return Err(filled(&said, &[name(s), name(first)]));
        }
        let least = (all.iter().flat_map(|(_, _, m)| &m.0))
            .map(|w| w.radius)
            .fold(f64::MAX, f64::min);
        let mut raw = self.raw_piece(on, (least / 8.0).max(0.1))?;
        let length = |v: f64| self.reading.result(Q::Length, v);
        let (mut works, mut wrong) = (Vec::new(), Vec::new());
        let (mut removed, mut at) = (Vec::new(), None);
        for (i, s, (own, _)) in all {
            let was = raw.volume();
            let mut own: Vec<Work> = (own.iter())
                .map(|w| Work {
                    moves: w.moves.clone(),
                    ..*w
                })
                .collect();
            // Also the way from where the step before ended.
            if let (Some(from), Some(w)) = (at, own.first_mut()) {
                w.moves.insert(0, Move::Rapid(from));
            }
            let mut said = hits(&own, on, &self.reading, self.lang);
            if let (Some(_), Some(w)) = (at, own.first_mut()) {
                w.moves.remove(0);
            }
            for w in &mut own {
                let tip = Tip {
                    radius: w.radius,
                    end: w.end,
                };
                let crash = raw.run(&w.moves, &tip, at);
                if let Some(c) = crash.first().filter(|_| said.is_empty()) {
                    let values = [length(c.deep), length(c.place.x), length(c.place.y)];
                    said = filled(&self.word("mil_crash"), &values);
                }
                at = end_of(&w.moves, at);
            }
            if !said.is_empty() {
                wrong.push(format!("{}: {said}", name(s)));
            }
            if let Some(w) = own.first_mut() {
                w.moves.insert(0, Move::Note(name(s)));
            }
            removed.push((i, was - raw.volume()));
            works.extend(own);
        }
        number(&mut works, self.program.first_tool);
        Ok((works, wrong.join("\n"), removed, raw.volume()))
    }

    fn table(&self) -> Table {
        let f = &self.reading;
        let row = |s: &Step| {
            let volume = match s.removed {
                Some(v) => f.result(Q::Volume, v),
                None => String::new(),
            };
            let state = match &s.made {
                Ok(_) => self.word("pal_same"),
                Err(why) => why.clone(),
            };
            let sign = match self.is_in(s) {
                true => "sho_in",
                false => "sho_out",
            };
            let cells = [
                self.word(sign),
                s.path.name.clone(),
                self.word(&s.path.command),
                volume,
                state,
            ];
            cells.map(Cell::text).to_vec()
        };
        Table {
            heads: [
                "joi_col_in",
                "pal_col_name",
                "pal_col_kind",
                "joi_col_removed",
                "pal_col_state",
            ]
            .map(|k| self.word(k))
            .to_vec(),
            rows: self.steps.iter().map(row).collect(),
        }
    }

    /// Every tool with its number, once.
    fn tools(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        for m in self.works.iter().flat_map(|w| &w.moves) {
            if let Move::Tool { number, name, .. } = m {
                let own = format!("T{number} {name}");
                if !out.contains(&own) {
                    out.push(own);
                }
            }
        }
        out.join(", ")
    }

    fn said(&self) -> String {
        let mut out = Vec::new();
        if !self.works.is_empty() {
            out.push(filled(&self.word("joi_tools"), &[self.tools()]));
            let removed: f64 = self.steps.iter().filter_map(|s| s.removed).sum();
            let values = [removed, self.left].map(|v| self.reading.result(Q::Volume, v));
            out.push(filled(&self.word("joi_removed"), &values));
            out.push(self.program.time(&self.works, self.lang));
        }
        out.extend(self.deeper());
        out.push(match self.wrong.is_empty() {
            true => self.word("joi_air"),
            false => self.wrong.clone(),
        });
        out.join("\n")
    }

    /// Told when more metal lies on the part than a path was made for.
    ///
    /// Decision: a word and no refusal. The first cut takes the metal off in one go,
    /// which the machine can do or not; the program itself runs into nothing.
    fn deeper(&self) -> Option<String> {
        let (told, above) = (self.told_above(), self.above?);
        if self.raw.is_some() || told <= 0.0 || above <= told + 1e-6 {
            return None;
        }
        let values = [told, above].map(|v| self.reading.result(Q::Length, v));
        Some(filled(&self.word("joi_deeper"), &values))
    }

    /// The part the paths are for: the first in the program.
    fn on(&self) -> Option<&Clamped> {
        let mut own = self.steps.iter().filter(|s| self.is_in(s));
        own.find_map(|s| s.made.as_ref().ok()).map(|m| &m.1)
    }

    /// Takes the shape of the raw piece as it is now; was it another?
    fn take_body(&mut self, cx: &Cx) -> bool {
        let now = self.body.and_then(|b| cx.build.shape(b)).cloned();
        let same = match (&self.raw, &now) {
            (Some(a), Some(b)) => Shape::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        self.raw = now;
        if self.raw.is_none() {
            self.body = None;
        }
        !same
    }
}

impl Command for JoinedProgram {
    fn id(&self) -> &'static str {
        "make_joined_program"
    }

    fn prompt(&self) -> &'static str {
        match self.steps.is_empty() {
            true => "prompt_pal_none",
            false => "prompt_joi",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Body),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_make_part_only");
        }
        kept_rows::recall(cx, self, PROGRAM);
        self.sync(cx);
        self.name = format!("{} {}", cx.doc.state.name, self.word("joi_file"));
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.reading = cx.options.reading_format();
        self.read(cx);
        if self.take_body(cx) {
            self.renew();
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(body) = subject::picked(cx, item) {
            self.body = Some(body);
            if self.take_body(cx) {
                self.renew();
            }
        }
        Flow::Continue
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let list = FieldValue::List {
            rows: self.steps.len(),
            selected: None,
        };
        let body = FieldValue::Slot {
            filled: self.body.map(Pick::Feature),
            active: true,
        };
        let mut out = vec![row(ROWS, list), row(BODY, body)];
        if self.body.is_none() {
            let above = self.above.unwrap_or_else(|| self.told_above());
            out.push(row(ABOVE, FieldValue::Length(above)));
        }
        out.push(row(SAID, FieldValue::Text));
        if !self.works.is_empty() {
            out.push(row(PICTURE, FieldValue::Chart));
        }
        let enabled = !self.works.is_empty() && self.wrong.is_empty();
        out.push(row(WRITE, FieldValue::Button { enabled }));
        out.push(more_heading());
        out.extend(self.program.joined_rows());
        out
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.table().list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.table().heads
    }

    fn list_sign(&self, _key: &str, row: usize) -> Option<RowSign> {
        let step = self.steps.get(row).filter(|s| self.is_in(s))?;
        step.made.is_err().then_some(RowSign::Bad)
    }

    /// A click takes a path out or in again.
    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let step = row.filter(|_| key == ROWS).and_then(|i| self.steps.get(i));
        if let Some(name) = step.filter(|s| s.can_go()).map(|s| s.path.name.clone()) {
            if !self.without.remove(&name) {
                self.without.insert(name);
            }
            self.renew();
        }
    }

    fn chart(&self, _key: &str) -> Chart {
        let on = self.on();
        on.map_or_else(Chart::default, |on| picture(&self.works, on, self.lang))
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.said(),
            key => self.program.text(key).unwrap_or_default(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.program.set_text(key, text);
        Ok(())
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            ROWS => "f_joi_list_help",
            BODY => "f_joi_raw_help",
            ABOVE => "f_joi_above_help",
            key => return Program::row_help(key, lang),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (BODY, FieldValue::Slot { filled: None, .. }) => {
                self.body = None;
                self.raw = None;
            }
            (ABOVE, FieldValue::Length(v)) if v >= 0.0 => self.above = Some(v),
            (key, value) => {
                self.program.set(key, &value);
            }
        }
    }

    fn set_field_in(&mut self, _cx: &mut Cx, key: &str, value: FieldValue) {
        self.set_field(key, value);
        self.renew();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == WRITE {
            if self.works.is_empty() {
                return Err("joi_none");
            }
            if !self.wrong.is_empty() {
                return Err("err_joi_wrong");
            }
            self.ok(cx)?;
            self.program.save(cx, &self.name, &self.works)?;
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, PROGRAM);
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_that_comes_again_keeps_its_number() {
        let work = |name: &str, radius: f64| Work {
            radius,
            end: 0.0,
            moves: vec![Move::Tool {
                number: 1,
                name: name.into(),
                turns: 1000.0,
                coolant: Default::default(),
            }],
        };
        let mut all = [work("a", 3.0), work("b", 5.0), work("a", 3.0)];
        number(&mut all, 4);
        let numbers = all.map(|w| match w.moves[0] {
            Move::Tool { number, .. } => number,
            _ => 0,
        });
        assert_eq!(numbers, [4, 5, 4]);
    }
}
