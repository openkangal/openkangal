// SPDX-License-Identifier: AGPL-3.0-or-later
//! Manufacturing Check: every way of making the part side by side, with what
//! speaks against each, a rough time and price, and what these rest on.

use super::judge::{judge, Ask, Judged, Known};
use super::values::Values;
use super::way::Process;
use super::{check, subject, words};
use crate::build::Shape;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, RowSign, SelFilter, SelItem,
    Sheet,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::settings;
use crate::table::{Cell, Table};
use crate::units::NumberFormat;
use kangal_make::cost::Estimate;
use kangal_make::Shop;

const BODY: &str = "f_make_body";
const WAYS: &str = "f_make_ways";
const FACTS: &str = "f_make_facts";
const PRICE: &str = "f_make_price";
const LINES: &str = "f_make_lines";
const OPEN: &str = "f_make_open";
const RESTS: &str = "f_make_rests";
const ORIGIN: &str = "f_make_origin";
const SAVE: &str = "f_make_save";

/// One way and how the part fares.
pub(super) struct Fared {
    pub process: Process,
    pub way: usize,
    pub judged: Judged,
}

impl Fared {
    /// The text key of the way.
    pub fn name(&self) -> &'static str {
        self.process.names()[self.way]
    }

    /// Nothing says that it cannot be made so.
    pub fn can(&self) -> bool {
        words::counts(&self.judged.found)[0] == 0
    }
}

/// `body` made in every way. A part that is no sheet has none for it.
pub(super) fn every_way(cx: &Cx, body: FeatureId, shop: &Shop) -> Vec<Fared> {
    let mut out = Vec::new();
    for process in Process::ALL {
        for (n, way) in process.ways().iter().enumerate() {
            let ask = Ask::usual(cx, body, *way, shop);
            if let Ok(judged) = judge(cx, body, &ask, shop) {
                out.push(Fared {
                    process,
                    way: n,
                    judged,
                });
            }
        }
    }
    out
}

/// The cheapest of the ways nothing speaks against for good, among those
/// whose cost is known; when none is, the quickest.
pub(super) fn best(all: &[Fared], shop: &Shop) -> Option<usize> {
    let can = || all.iter().enumerate().filter(|f| f.1.can());
    let cost = |f: &Fared| f.judged.estimate.priced(shop).total().whole();
    let priced = can().filter_map(|(i, f)| Some((i, cost(f)?)));
    let timed = || can().map(|(i, f)| (i, f.judged.estimate.minutes()));
    let least = |a: &(usize, f64), b: &(usize, f64)| a.1.total_cmp(&b.1);
    let found = priced.min_by(least).or_else(|| timed().min_by(least));
    found.map(|f| f.0)
}

/// What a piece takes and costs, line by line.
pub(super) fn line_rows(e: &Estimate, shop: &Shop, lang: Lang) -> Vec<Vec<Cell>> {
    let priced = e.priced(shop);
    let row = |(l, (item, money)): (&kangal_make::cost::Line, &(_, Option<f64>))| {
        let time = match e.minutes_of(l) {
            minutes if minutes > 0.0 => words::time(minutes),
            _ => "-".to_owned(),
        };
        let item: &kangal_make::cost::Item = item;
        let money = match money {
            Some(money) => words::money(*money),
            None => tr(lang, "make_not_known").to_owned(),
        };
        vec![
            Cell::text(tr(lang, &format!("mi_{}", item.key()))),
            Cell::text(time),
            Cell::text(money),
        ]
    };
    e.lines.iter().zip(&priced.lines).map(row).collect()
}

pub struct Overview {
    body: Option<FeatureId>,
    shop: Shop,
    /// The shape, what else is known of it and the shop the ways were judged
    /// for.
    seen: Option<(Shape, (f64, Known), Shop)>,
    all: Vec<Fared>,
    chosen: usize,
    values: Values,
    name: String,
    material: String,
    lang: Lang,
    reading: NumberFormat,
    typing: NumberFormat,
}

impl Default for Overview {
    fn default() -> Self {
        Overview {
            body: None,
            shop: Shop::default(),
            seen: None,
            all: Vec::new(),
            chosen: 0,
            values: Values::default(),
            name: String::new(),
            material: String::new(),
            lang: Lang::default(),
            reading: NumberFormat::default(),
            typing: NumberFormat::default(),
        }
    }
}

impl Overview {
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.reading = cx.options.reading_format();
        self.typing = cx.options.number_format();
        self.name.clone_from(&cx.doc.state.name);
        let body = self.body.filter(|b| subject::is_solid(cx, *b));
        let Some((body, shape)) = body.and_then(|b| Some((b, cx.build.shape(b)?))) else {
            (self.seen, self.all) = (None, Vec::new());
            self.values = Values::default();
            return;
        };
        let own = (subject::stuff(cx, body).1, Known::of(cx, body, &self.shop));
        self.material = subject::material(cx, body);
        let same = |(s, k, shop): &(Shape, (f64, Known), Shop)| {
            Shape::ptr_eq(s, shape) && *k == own && *shop == self.shop
        };
        if self.seen.as_ref().is_some_and(same) {
            return;
        }
        self.all = every_way(cx, body, &self.shop);
        self.chosen = self.chosen.min(self.all.len().saturating_sub(1));
        self.show_rests();
        let whole = !kangal_kernel::interrupt::stopped();
        self.seen = whole.then(|| (shape.clone(), own, self.shop.clone()));
    }

    /// The values the chosen estimate rests on.
    fn show_rests(&mut self) {
        let chosen = self.values.chosen.take();
        let own = self.all.get(self.chosen);
        let limits = own.map_or_else(Vec::new, |f| f.judged.estimate.assumptions());
        self.values = Values::plain(limits).of_material(&self.material, &self.shop);
        self.values.chosen = chosen;
    }

    /// The shop with the price of the body's own material.
    fn asked(&self) -> Shop {
        self.shop.for_material(&self.material)
    }

    fn cost(&self, sum: &crate::price::Sum) -> String {
        words::amount(sum, &self.shop.currency, self.lang)
    }

    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn ways(&self) -> Table {
        let asked = self.asked();
        let row = |f: &Fared| {
            let [cannot, costly] = words::counts(&f.judged.found);
            let e = &f.judged.estimate;
            vec![
                Cell::text(self.word(f.name())),
                Cell::text(cannot.to_string()),
                Cell::text(costly.to_string()),
                Cell::text(words::time(e.minutes())),
                Cell::text(self.cost(&e.priced(&asked).total())),
            ]
        };
        let heads = [
            "make_col_way",
            "make_col_cannot",
            "make_col_costly",
            "make_col_time",
            "make_col_money",
        ];
        Table {
            heads: heads.map(|k| self.word(k)).to_vec(),
            rows: self.all.iter().map(row).collect(),
        }
    }

    fn lines(&self) -> Table {
        let own = self.all.get(self.chosen).map(|f| &f.judged.estimate);
        let rows = own.map_or_else(Vec::new, |e| line_rows(e, &self.asked(), self.lang));
        Table {
            heads: ["make_col_item", "make_col_time", "make_col_money"]
                .map(|k| self.word(k))
                .to_vec(),
            rows,
        }
    }

    fn best(&self) -> Option<usize> {
        best(&self.all, &self.asked())
    }

    /// Both tables and the values, for a file.
    fn report(&self) -> Table {
        let mut out = self.ways();
        out.rows.push(Vec::new());
        let lines = self.lines();
        out.rows
            .push(lines.heads.into_iter().map(Cell::text).collect());
        out.rows.extend(lines.rows);
        out.rows.push(Vec::new());
        let own = self.all.get(self.chosen);
        for l in own.map_or_else(Vec::new, |f| f.judged.estimate.assumptions()) {
            out.rows.push(vec![
                Cell::text(super::values::name(l, self.lang)),
                Cell::text(super::values::text(
                    &self.asked(),
                    l,
                    &self.typing,
                    self.lang,
                )),
            ]);
        }
        out
    }
}

impl Command for Overview {
    fn id(&self) -> &'static str {
        "make_check"
    }

    fn prompt(&self) -> &'static str {
        "prompt_make_body"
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
        self.shop = settings::shop(cx);
        self.body = subject::first(cx);
        self.read(cx);
        if let Some(best) = self.best() {
            self.chosen = best;
            self.show_rests();
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let there = !self.all.is_empty();
        let selected = there.then_some(self.chosen);
        let mut out = vec![
            row(
                BODY,
                FieldValue::Slot {
                    filled: self.body.map(Pick::Feature),
                    active: true,
                },
            ),
            row(
                WAYS,
                FieldValue::List {
                    rows: self.all.len(),
                    selected,
                },
            ),
        ];
        if there {
            out.push(row(FACTS, FieldValue::Text));
            out.push(row(OPEN, FieldValue::Button { enabled: true }));
            out.push(row(PRICE, FieldValue::Text));
            let rows = self.lines().rows.len();
            out.push(row(
                LINES,
                FieldValue::List {
                    rows,
                    selected: None,
                },
            ));
            let (rows, selected) = (self.values.rows(), self.values.selected());
            out.push(row(RESTS, FieldValue::Table { rows, selected }));
            if selected.is_some() {
                out.push(row(ORIGIN, FieldValue::Text));
            }
        }
        out.push(row(SAVE, FieldValue::Button { enabled: there }));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            LINES => self.lines().list(),
            _ => self.ways().list(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            LINES => self.lines().heads,
            _ => self.ways().heads,
        }
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        if key != WAYS {
            return None;
        }
        match words::counts(&self.all.get(row)?.judged.found) {
            [0, _] if self.best() == Some(row) => Some(RowSign::Best),
            [0, 0] => Some(RowSign::Good),
            [0, _] => Some(RowSign::Warning),
            _ => Some(RowSign::Bad),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (WAYS, Some(row)) if row < self.all.len() => {
                self.chosen = row;
                self.show_rests();
            }
            (RESTS, row) => self.values.select(row),
            _ => {}
        }
    }

    fn sheet(&self, _key: &str) -> Sheet {
        self.values.sheet(&self.shop, &self.typing, self.lang)
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        _key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        self.values.set(&mut self.shop, cell, text, &self.typing)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let own = self.all.get(self.chosen).map(|f| &f.judged);
        match key {
            FACTS => own.map_or_else(String::new, |j| words::facts(j, &self.reading, lang)),
            PRICE => own.map_or_else(String::new, |j| {
                words::price(&j.estimate, &self.asked(), lang)
            }),
            ORIGIN => self.values.origin(&self.shop, &self.typing, lang),
            _ => String::new(),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            WAYS => "f_make_ways_help",
            PRICE => "f_make_price_help",
            RESTS => "f_make_limits_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (BODY, FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.body = None;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(body) = subject::picked(cx, item) {
            self.body = Some(body);
        }
        self.read(cx);
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let own = self.all.get(self.chosen);
        match (key, own, self.body) {
            (SAVE, Some(_), _) => {
                let name = format!("{} manufacturing", self.name);
                cx.file_request = Some(self.report().save(&name));
            }
            // The check of its process, with this way and this body chosen.
            (OPEN, Some(f), Some(body)) => {
                let command = f.process.command();
                let way = FieldValue::Choice {
                    options: f.process.names(),
                    selected: f.way,
                };
                let rows = cx.memory.rows.entry(command).or_default();
                rows.retain(|r| r.0 != check::WAY);
                rows.push((check::WAY, way, String::new()));
                settings::keep(cx, &self.shop)?;
                cx.select_only(body);
                cx.follow_up = Some(command);
                return Ok(Flow::Finish);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        settings::keep(cx, &self.shop)?;
        Ok(Flow::Finish)
    }
}
