// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cost over a Price or Count: what a piece costs in every way it can be
//! made while one price, or the pieces in a batch, changes, and from where on
//! which way is the cheapest (docs/design/cost.md, "What if").

use super::judge::Known;
use super::overview::{every_way, Fared};
use super::values;
use super::{subject, words};
use crate::build::Shape;
use crate::command::{
    Axis, Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
    Series,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::settings;
use crate::table::{Cell, Table};
use kangal_make::cost::over::{cheapest, places, Along, Choice};
use kangal_make::{Limit, Shop};

const BODY: &str = "f_make_body";
const ALONG: &str = "f_make_along";
const FROM: &str = "f_make_from";
const TO: &str = "f_make_to";
const TABLE: &str = "f_make_over_table";
const CHART: &str = "f_make_over_chart";
const SAID: &str = "f_make_over_said";
const SAVE: &str = "f_make_save";

/// Rows of the table, and places a line of the chart goes through.
const ROWS: usize = 7;
const PLACES: usize = 41;

pub struct CostOver {
    body: Option<FeatureId>,
    /// With the price of the body's own material.
    shop: Shop,
    seen: Option<(Shape, (f64, Known), Shop)>,
    /// The ways the part can be made in.
    ways: Vec<Fared>,
    along: Along,
    range: [f64; 2],
    name: String,
    lang: Lang,
}

impl Default for CostOver {
    fn default() -> Self {
        CostOver {
            body: None,
            shop: Shop::default(),
            seen: None,
            ways: Vec::new(),
            along: Along::Pieces,
            range: [1.0, 1000.0],
            name: String::new(),
            lang: Lang::default(),
        }
    }
}

impl CostOver {
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.name.clone_from(&cx.doc.state.name);
        let body = self.body.filter(|b| subject::is_solid(cx, *b));
        let Some((body, shape)) = body.and_then(|b| Some((b, cx.build.shape(b)?))) else {
            (self.seen, self.ways) = (None, Vec::new());
            return;
        };
        self.shop = settings::shop(cx).for_material(&subject::material(cx, body));
        let own = (subject::stuff(cx, body).1, Known::of(cx, body, &self.shop));
        let same = |(s, k, shop): &(Shape, (f64, Known), Shop)| {
            Shape::ptr_eq(s, shape) && *k == own && *shop == self.shop
        };
        if self.seen.as_ref().is_some_and(same) {
            return;
        }
        self.ways = every_way(cx, body, &self.shop);
        self.ways.retain(Fared::can);
        if !self.all_along().contains(&self.along) {
            self.take(Along::Pieces);
        }
        let whole = !kangal_kernel::interrupt::stopped();
        self.seen = whole.then(|| (shape.clone(), own, self.shop.clone()));
    }

    /// What can change: the count, and every price a way asks for.
    fn all_along(&self) -> Vec<Along> {
        let mut out = vec![Along::Pieces];
        let lines = self.ways.iter().flat_map(|w| &w.judged.estimate.lines);
        for limit in lines.flat_map(|l| l.charge.prices()) {
            if !out.contains(&Along::Price(limit)) {
                out.push(Along::Price(limit));
            }
        }
        out
    }

    /// Goes along `along`, over a range about what the price is now.
    fn take(&mut self, along: Along) {
        self.along = along;
        self.range = match along {
            Along::Pieces => [1.0, 1000.0],
            Along::Price(l) => match self.shop.price(l).amount {
                Some(now) if now > 0.0 => [0.5 * now, 2.0 * now],
                _ => [1.0, 10.0],
            },
        };
    }

    fn choices<'a>(&'a self) -> Vec<Choice<'a>> {
        let choice = |w: &'a Fared| Choice {
            estimate: &w.judged.estimate,
            shop: &self.shop,
        };
        self.ways.iter().map(choice).collect()
    }

    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn along_name(&self, along: Along) -> String {
        match along {
            Along::Pieces => values::name(Limit::Pieces, self.lang),
            Along::Price(l) => values::name(l, self.lang),
        }
    }

    fn table(&self) -> Table {
        let choices = self.choices();
        let mut heads = vec![self.along_name(self.along)];
        heads.extend(self.ways.iter().map(|w| self.word(w.name())));
        let cost = |c: &Choice, x: f64| match c.at(self.along, x) {
            Some(cost) => Cell::Number {
                shown: words::money(cost),
                value: cost,
            },
            None => Cell::text(self.word("make_not_known")),
        };
        let row = |x: f64| {
            let mut out = vec![Cell::Number {
                shown: crate::command::number_text(x, 2),
                value: x,
            }];
            out.extend(choices.iter().map(|c| cost(c, x)));
            out
        };
        let at = places(self.along, self.range, ROWS);
        Table {
            heads,
            rows: at.into_iter().map(row).collect(),
        }
    }

    fn curves(&self) -> Chart {
        let at = places(self.along, self.range, PLACES);
        let series = self.ways.iter().zip(self.choices()).filter_map(|(w, c)| {
            let points = at.iter().map(|x| Some([*x, c.at(self.along, *x)?]));
            let points: Option<Vec<[f64; 2]>> = points.collect();
            Some(Series {
                name: self.word(w.name()),
                points: points?,
            })
        });
        let cost = match self.shop.currency.as_str() {
            "" => self.word("make_col_money"),
            money => format!("{} ({money})", self.word("make_col_money")),
        };
        // Moulds for one piece would press all other lines onto the axis.
        let pieces = self.along == Along::Pieces;
        Chart {
            x: Axis {
                title: self.along_name(self.along),
                logarithmic: pieces,
            },
            y: Axis {
                title: cost,
                logarithmic: pieces,
            },
            series: series.collect(),
        }
    }

    /// Which way is the cheapest from where on, and which are left out.
    fn said(&self) -> String {
        let name = |i: usize| self.word(self.ways[i].name());
        let choices = self.choices();
        let mut out = Vec::new();
        for (n, (x, way)) in cheapest(&choices, self.along, self.range)
            .iter()
            .enumerate()
        {
            let at = crate::command::number_text(*x, 2);
            let key = match n {
                0 => "make_over_first",
                _ => "make_over_then",
            };
            out.push(words::filled(&self.word(key), &[at, name(*way)]));
        }
        let unknown = |c: &Choice| c.at(self.along, self.range[0]).is_none();
        let left: Vec<String> = (0..choices.len())
            .filter(|i| unknown(&choices[*i]))
            .map(name)
            .collect();
        if !left.is_empty() {
            let said = words::filled(&self.word("make_over_unknown"), &[left.join("; ")]);
            out.push(said);
        }
        out.push(self.word("make_rough"));
        out.join("\n")
    }
}

impl Command for CostOver {
    fn id(&self) -> &'static str {
        "make_cost_over"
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
        self.body = subject::first(cx);
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let there = !self.ways.is_empty();
        let mut out = vec![row(
            BODY,
            FieldValue::Slot {
                filled: self.body.map(Pick::Feature),
                active: true,
            },
        )];
        if there {
            let all = self.all_along();
            let selected = all.iter().position(|a| *a == self.along);
            let rows = all.len();
            out.push(row(ALONG, FieldValue::List { rows, selected }));
            out.push(row(FROM, FieldValue::Number(self.range[0])));
            out.push(row(TO, FieldValue::Number(self.range[1])));
            out.push(row(SAID, FieldValue::Text));
            out.push(row(CHART, FieldValue::Chart));
            let rows = places(self.along, self.range, ROWS).len();
            out.push(row(
                TABLE,
                FieldValue::List {
                    rows,
                    selected: None,
                },
            ));
        }
        out.push(row(SAVE, FieldValue::Button { enabled: there }));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            ALONG => {
                let all = self.all_along().into_iter();
                let rows = all.map(|a| vec![Cell::text(self.along_name(a))]).collect();
                let heads = Vec::new();
                Table { heads, rows }.list()
            }
            _ => self.table().list(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            TABLE => self.table().heads,
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let along = row.and_then(|r| self.all_along().get(r).copied());
        if let (ALONG, Some(along)) = (key, along) {
            self.take(along);
        }
    }

    fn chart(&self, _key: &str) -> Chart {
        self.curves()
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.said(),
            _ => String::new(),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        match key {
            ALONG => tr(lang, "f_make_along_help").to_owned(),
            _ => String::new(),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let least = match self.along {
            Along::Pieces => 1.0,
            Along::Price(_) => 0.0,
        };
        match (key, value) {
            (BODY, FieldValue::Slot { filled: None, .. }) => self.body = None,
            (FROM, FieldValue::Number(v)) => {
                self.range[0] = v.max(least);
                self.range[1] = self.range[1].max(self.range[0]);
            }
            (TO, FieldValue::Number(v)) => {
                self.range[1] = v.max(least);
                self.range[0] = self.range[0].min(self.range[1]);
            }
            _ => {}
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
        if key == SAVE && !self.ways.is_empty() {
            let name = format!("{} cost", self.name);
            cx.file_request = Some(self.table().save(&name));
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
