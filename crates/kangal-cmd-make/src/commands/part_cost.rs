// SPDX-License-Identifier: AGPL-3.0-or-later
//! Part Cost: what a body costs, kept in the part as parameters that
//! formulas, checks, graphs and part lists read (docs/design/cost.md). Its
//! prices are typed here or given by a parameter.

use super::judge::Known;
use super::overview::line_rows;
use super::prices::Of;
use super::values::Values;
use super::way::{KEYS, NAMES};
use super::{costing, subject, words};
use crate::build::Shape;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem, Sheet,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::params::costing::Costing;
use crate::params::ParamId;
use crate::settings;
use crate::table::{Cell, Table};
use crate::units::NumberFormat;
use kangal_make::cost::{Estimate, Share};
use kangal_make::{Limit, Shop};

const BODY: &str = "f_make_body";
const KNOWN: &str = "f_make_costs";
const NEW: &str = "f_make_cost_new";
const NAME: &str = "f_make_cost_name";
const WAY: &str = "f_make_cost_way";
const COATED: &str = "f_make_coated";
const COUNTED: &str = "f_make_counted";
const SPLIT: &str = "f_make_split";
const PRICE: &str = "f_make_price";
const LINES: &str = "f_make_lines";
const RESTS: &str = "f_make_rests";
const LINK: &str = "f_make_link";
const ORIGIN: &str = "f_make_origin";
const TAKE: &str = "f_make_take";
const DELETE: &str = "f_make_cost_delete";

/// What the estimate was made for.
#[derive(Clone, PartialEq)]
struct Seen {
    way: String,
    coated: bool,
    density: f64,
    known: Known,
    shop: Shop,
}

pub struct PartCost {
    /// As it will be kept; id 0: a new one.
    draft: Costing,
    has_body: bool,
    shop: Shop,
    split: bool,
    values: Values,
    /// The costings of the part: id, name and cost.
    known: Vec<(ParamId, String)>,
    estimate: Result<Estimate, &'static str>,
    seen: Option<(Shape, Seen)>,
    /// The shop with what parameters give.
    asked: Shop,
    lacks: Vec<String>,
    /// The name of the parameter that gives the chosen value.
    link: String,
    lang: Lang,
    typing: NumberFormat,
}

impl Default for PartCost {
    fn default() -> Self {
        PartCost {
            draft: Costing::new(FeatureId(0), KEYS[0]),
            has_body: false,
            shop: Shop::default(),
            split: false,
            values: Values::default(),
            known: Vec::new(),
            estimate: Err("err_make_no_solid"),
            seen: None,
            asked: Shop::default(),
            lacks: Vec::new(),
            link: String::new(),
            lang: Lang::default(),
            typing: NumberFormat::default(),
        }
    }
}

impl PartCost {
    fn way(&self) -> usize {
        let at = KEYS.iter().position(|k| *k == self.draft.way);
        at.unwrap_or(0)
    }

    /// A costing that is not in the part yet, with the shop's present values.
    fn begin_new(&mut self, cx: &Cx) {
        let way = std::mem::take(&mut self.draft.way);
        self.draft = Costing::new(self.draft.body, &way);
        self.split = false;
        self.shop = settings::shop(cx);
    }

    fn open(&mut self, own: Costing) {
        self.has_body = true;
        self.shop = costing::shop_of(&own);
        self.split = own.results.len() > 1;
        self.draft = own;
    }

    /// The costing of `body` that counts, else a new one.
    fn choose_body(&mut self, cx: &Cx, body: FeatureId) {
        let own = |c: &&Costing| c.body == body;
        let mut all = cx.doc.costs().iter().filter(own);
        let counted = all.clone().find(|c| !c.alternative);
        match counted.or_else(|| all.next()).cloned() {
            Some(own) => self.open(own),
            None => {
                self.draft.body = body;
                self.has_body = true;
                self.begin_new(cx);
            }
        }
    }

    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.typing = cx.options.number_format();
        let name = |c: &Costing| (c.id, c.name.clone());
        self.known = cx.doc.costs().iter().map(name).collect();
        let body = self.draft.body;
        self.draft.shop = shop_value(&self.shop);
        let material = subject::material(cx, body);
        (self.asked, self.lacks) = costing::asked(&cx.doc, &self.draft, &material);
        let shape = cx.build.shape(body).filter(|_| self.has_body);
        let Some(shape) = shape else {
            self.seen = None;
            self.estimate = Err("err_make_no_solid");
            self.values = Values::default();
            return;
        };
        let now = Seen {
            way: self.draft.way.clone(),
            coated: self.draft.coated,
            density: subject::stuff(cx, body).1,
            known: Known::of(cx, body, &self.asked),
            shop: self.asked.clone(),
        };
        let same = |s: &(Shape, Seen)| Shape::ptr_eq(&s.0, shape) && s.1 == now;
        if !self.seen.as_ref().is_some_and(same) {
            let (way, coated) = (&self.draft.way, self.draft.coated);
            self.estimate = costing::estimate(cx, body, way, coated, &self.asked);
            let whole = !kangal_kernel::interrupt::stopped();
            self.seen = whole.then(|| (shape.clone(), now));
        }
        self.show_values(cx, &material);
    }

    fn show_values(&mut self, cx: &Cx, material: &str) {
        let chosen = self.values.chosen.take();
        let own = self.estimate.as_ref();
        let mut limits = own.map_or_else(|_| Vec::new(), Estimate::assumptions);
        // Work by hand is there to be given a time.
        if !limits.is_empty() && !limits.contains(&Limit::HandTime) {
            limits.push(Limit::HandTime);
        }
        let given = self.draft.links.iter();
        let given = given.map(|(key, r)| (key.clone(), cx.doc.param_label(r)));
        // A material whose price a parameter gives is no price of the shop.
        let own = Values::plain(limits);
        let linked = |l: &Limit| self.draft.links.contains_key(l.about().key);
        self.values = match Limit::ALL.iter().any(|l| l.is_from_stock() && linked(l)) {
            true => own,
            false => own.of_material(material, &self.shop),
        };
        self.values.given = given.collect();
        self.values.chosen = chosen;
        let link = self.chosen_key().and_then(|k| self.values.given.get(k));
        self.link = link.cloned().unwrap_or_default();
    }

    /// The key of the chosen value, when a parameter can give it.
    fn chosen_key(&self) -> Option<&'static str> {
        match self.values.chosen.as_ref()? {
            Of::Limit(l) => Some(l.about().key),
            // The price of the material goes in through that of its kind.
            Of::Material(_) => {
                let own = self.estimate.as_ref().ok()?;
                let mut limits = own.assumptions().into_iter();
                limits.find(|l| l.is_from_stock()).map(|l| l.about().key)
            }
            Of::Money(_) => None,
        }
    }

    fn lines(&self) -> Table {
        let own = self.estimate.as_ref();
        Table {
            heads: ["make_col_item", "make_col_time", "make_col_money"]
                .map(|k| tr(self.lang, k).to_owned())
                .to_vec(),
            rows: own.map_or_else(|_| Vec::new(), |e| line_rows(e, &self.asked, self.lang)),
        }
    }

    fn said(&self, lang: Lang) -> String {
        let mut out = match &self.estimate {
            Ok(e) => words::price(e, &self.asked, lang),
            Err(why) => tr(lang, why).to_owned(),
        };
        if !self.lacks.is_empty() {
            let names: Vec<&str> = self.lacks.iter().map(|l| tr(lang, l)).collect();
            let missing = words::filled(tr(lang, "make_missing"), &[names.join("; ")]);
            out = format!("{out}\n{missing}");
        }
        out
    }
}

/// A shop as a costing keeps it.
fn shop_value(shop: &Shop) -> serde_json::Value {
    serde_json::from_str(&shop.to_text()).unwrap_or_default()
}

impl Command for PartCost {
    fn id(&self) -> &'static str {
        "make_cost"
    }

    fn prompt(&self) -> &'static str {
        "prompt_make_cost"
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
        if let Some(body) = subject::first(cx) {
            self.choose_body(cx, body);
        }
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let button = |key, enabled| row(key, FieldValue::Button { enabled });
        let body = self.has_body.then_some(Pick::Feature(self.draft.body));
        let mut out = vec![row(
            BODY,
            FieldValue::Slot {
                filled: body,
                active: true,
            },
        )];
        if !self.known.is_empty() {
            let rows = self.known.len();
            let selected = self.known.iter().position(|k| k.0 == self.draft.id);
            out.push(row(KNOWN, FieldValue::List { rows, selected }));
            out.push(button(NEW, self.has_body && selected.is_some()));
        }
        if !self.has_body {
            return out;
        }
        out.push(row(NAME, FieldValue::Edit));
        out.push(row(
            WAY,
            FieldValue::Choice {
                options: NAMES,
                selected: self.way(),
            },
        ));
        out.push(row(COATED, FieldValue::Bool(self.draft.coated)));
        out.push(row(COUNTED, FieldValue::Bool(!self.draft.alternative)));
        out.push(row(SPLIT, FieldValue::Bool(self.split)));
        out.push(row(PRICE, FieldValue::Text));
        if self.estimate.is_ok() {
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
                if self.chosen_key().is_some() {
                    out.push(row(LINK, FieldValue::Edit));
                }
            }
            out.push(button(TAKE, true));
        }
        if self.draft.id != ParamId(0) {
            out.push(button(DELETE, true));
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            LINES => self.lines().list(),
            _ => {
                let row = |k: &(ParamId, String)| vec![Cell::text(k.1.clone())];
                let rows = self.known.iter().map(row).collect();
                let heads = Vec::new();
                Table { heads, rows }.list()
            }
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            LINES => self.lines().heads,
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            RESTS => self.values.select(row),
            KNOWN => {
                let id = row.and_then(|r| self.known.get(r)).map(|k| k.0);
                if let Some(own) = id.and_then(|id| cx.doc.costing(id)).cloned() {
                    self.open(own);
                }
            }
            _ => {}
        }
        self.read(cx);
    }

    fn sheet(&self, _key: &str) -> Sheet {
        self.values.sheet(&self.shop, &self.typing, self.lang)
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        _key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        self.values.set(&mut self.shop, cell, text, &self.typing)?;
        self.read(cx);
        Ok(())
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            NAME => self.draft.name.clone(),
            PRICE => self.said(lang),
            LINK => self.link.clone(),
            ORIGIN => self.values.origin(&self.shop, &self.typing, lang),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        match key {
            NAME => self.draft.name = text.to_owned(),
            LINK => {
                let key = self.chosen_key().ok_or("err_make_cell")?;
                if text.is_empty() {
                    self.draft.links.remove(key);
                } else {
                    let name = text.trim_matches('`');
                    let from = cx.doc.resolve_param(name).ok_or("err_make_link")?;
                    let own = cx.doc.costing_of(&from);
                    if own.is_some_and(|(c, _)| c.id == self.draft.id) {
                        return Err("err_make_link_own");
                    }
                    self.draft.links.insert(key.to_owned(), from);
                }
                self.read(cx);
            }
            _ => {}
        }
        Ok(())
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            PRICE => "f_make_price_help",
            RESTS => "f_make_cost_rests_help",
            LINK => "f_make_link_help",
            COUNTED => "f_make_counted_help",
            SPLIT => "f_make_split_help",
            TAKE => "f_make_take_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (BODY, FieldValue::Slot { filled: None, .. }) => self.has_body = false,
            (WAY, FieldValue::Choice { selected, .. }) => {
                if let Some(way) = KEYS.get(selected) {
                    self.draft.way = (*way).to_owned();
                }
            }
            (COATED, FieldValue::Bool(on)) => self.draft.coated = on,
            (COUNTED, FieldValue::Bool(on)) => self.draft.alternative = !on,
            (SPLIT, FieldValue::Bool(on)) => self.split = on,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(body) = subject::picked(cx, item) {
            self.choose_body(cx, body);
        }
        self.read(cx);
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            NEW => self.begin_new(cx),
            TAKE => self.shop = settings::shop(cx),
            DELETE if self.draft.id != ParamId(0) => {
                cx.doc.checkpoint();
                let gone = cx.doc.delete_param(self.draft.id);
                gone.map_err(|_| "err_make_cost")?;
                return Ok(Flow::Finish);
            }
            _ => {}
        }
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !self.has_body {
            return Err("err_make_no_solid");
        }
        self.draft.shop = shop_value(&self.shop);
        let shares: Vec<&str> = Share::ALL.iter().map(|s| s.key()).collect();
        let shares: &[&str] = if self.split { &shares } else { &[] };
        // On a copy: a refused change leaves nothing behind.
        let mut trial = cx.doc.without_history();
        let kept = trial.set_costing(self.draft.clone(), shares);
        kept.map_err(|why| match why {
            crate::params::ParamError::Formula(_) => "err_make_link_own",
            _ => "err_make_cost_name",
        })?;
        if trial.state != cx.doc.state {
            cx.doc.checkpoint();
            cx.doc.state = trial.state;
        }
        Ok(Flow::Finish)
    }
}
