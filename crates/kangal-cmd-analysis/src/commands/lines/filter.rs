// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filter Design: the coils and capacitors of a filter from what it lets
//! through and holds back, and what the circuit made of them does.

use super::rounding::Series;
use super::{chart, numbers, DIALOG, GIGA};
use crate::command::{Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_waves::decibel;
use kangal_waves::filters::spread::{yields, Limit, Spread};
use kangal_waves::filters::{
    order_for, Branch, Circuit, Element, Filter, Pass, Quality, Response, MOST_ORDER,
};

const RESPONSE: &str = "f_ana_filter_response";
const RIPPLE: &str = "f_ana_filter_ripple";
const PASS: &str = "f_ana_filter_pass";
const EDGE: &str = "f_ana_filter_edge";
const FROM: &str = "f_ana_filter_from";
const TO: &str = "f_ana_filter_to";
const ORDER: &str = "f_ana_filter_order";
const STOP: &str = "f_ana_filter_stop";
const HELD: &str = "f_ana_filter_held";
const TAKE_ORDER: &str = "f_ana_filter_take_order";
const RESISTANCE: &str = "f_ana_filter_resistance";
const FIRST: &str = "f_ana_filter_first";
const COILS: &str = "f_ana_filter_coils";
const CAPACITORS: &str = "f_ana_filter_capacitors";
const SERIES: &str = "f_ana_filter_series";
const ELEMENTS: &str = "f_ana_filter_elements";
const CHART: &str = "f_ana_filter_chart";
const SAID: &str = "f_ana_filter_said";
const OFF: &str = "f_ana_filter_off";
const LOSE: &str = "f_ana_filter_lose";
const YIELD: &str = "f_ana_filter_yield";
const NOTE: &str = "f_ana_filter_note";
const SAVE: &str = "f_ana_filter_save";

const RESPONSES: &[&str] = &[
    "ana_filter_flat",
    "ana_filter_ripple",
    "ana_filter_steep",
    "ana_filter_flat_stop",
    "ana_filter_delay",
];
const RIPPLES: usize = 1;
const STEEP: usize = 2;
const PASSES: &[&str] = &[
    "ana_filter_below",
    "ana_filter_above",
    "ana_filter_between",
    "ana_filter_outside",
];
const FIRSTS: &[&str] = &["ana_filter_first_across", "ana_filter_first_along"];
const ROUNDED: &[&str] = &[
    "ana_filter_exact",
    "ana_filter_e12",
    "ana_filter_e24",
    "ana_filter_e96",
];
const POINTS: usize = 401;
/// Circuits that are drawn to be counted.
const DRAWS: usize = 4000;
/// The chart ends here, dB.
const DEEPEST: f64 = -100.0;

pub struct FilterDesign {
    response: usize,
    /// dB.
    ripple: f64,
    pass: usize,
    /// GHz: one edge, or two.
    edge: f64,
    band: [f64; 2],
    order: i64,
    stop: f64,
    held: f64,
    resistance: f64,
    /// Does the first element lie in the line?
    along: bool,
    /// How good coils and capacitors are; 0: they lose nothing.
    quality: [f64; 2],
    rounded: usize,
    /// How far off parts may be, %, and what may be lost at the edge, dB.
    off: f64,
    lose: f64,
    table: Table,
    chart: Chart,
    said: String,
    counted: String,
    is_made: bool,
}

impl Default for FilterDesign {
    fn default() -> Self {
        FilterDesign {
            response: 0,
            ripple: 0.5,
            pass: 0,
            edge: 1.0,
            band: [0.9, 1.1],
            order: 5,
            stop: 2.0,
            held: 30.0,
            resistance: 50.0,
            along: false,
            quality: [0.0; 2],
            rounded: 0,
            off: 5.0,
            lose: 3.5,
            table: Table::default(),
            chart: Chart::default(),
            said: String::new(),
            counted: String::new(),
            is_made: false,
        }
    }
}

impl FilterDesign {
    fn response(&self) -> Response {
        let (ripple, held) = (self.ripple, self.held);
        match self.response {
            0 => Response::Flat,
            RIPPLES => Response::Ripple(ripple),
            STEEP => Response::Steep { ripple, held },
            3 => Response::FlatStop(held),
            _ => Response::FlatDelay,
        }
    }

    fn passes(&self) -> Pass {
        let edge = GIGA * self.edge;
        let [a, b] = self.band.map(|f| GIGA * f);
        match self.pass {
            0 => Pass::Below(edge),
            1 => Pass::Above(edge),
            2 => Pass::Between(a, b),
            _ => Pass::Outside(a, b),
        }
    }

    fn filter(&self) -> Filter {
        Filter {
            response: self.response(),
            order: usize::try_from(self.order).unwrap_or(0),
            pass: self.passes(),
            resistance: self.resistance,
            starts_across: !self.along,
        }
    }

    fn quality(&self) -> Quality {
        let [coils, capacitors] = self.quality.map(|q| Some(q).filter(|q| *q > 0.0));
        Quality { coils, capacitors }
    }

    /// The circuit with values parts are sold in.
    fn circuit(&self) -> Option<Circuit> {
        let mut out = self.filter().circuit()?;
        let series = match self.rounded {
            0 => Series::Exact,
            1 => Series::E12,
            2 => Series::E24,
            _ => Series::E96,
        };
        let r = |v: f64| series.round(v);
        for b in &mut out.branches {
            b.element = match b.element {
                Element::Coil(l) => Element::Coil(r(l)),
                Element::Capacitor(c) => Element::Capacitor(r(c)),
                Element::InSeries(l, c) => Element::InSeries(r(l), r(c)),
                Element::SideBySide(l, c) => Element::SideBySide(r(l), r(c)),
            };
        }
        Some(out)
    }

    /// The least order that holds back what is wanted at the frequency of it.
    fn least_order(&self) -> Option<usize> {
        let x = self.passes().of_prototype(GIGA * self.stop).abs();
        (x > 1.0 && x.is_finite()).then(|| order_for(self.response(), x, self.held))?
    }

    /// GHz: what the chart shows.
    fn range(&self) -> [f64; 2] {
        let [a, b] = match self.pass {
            0 | 1 => [self.edge; 2],
            _ => self.band,
        };
        let wide = b - a;
        let ends = match self.pass {
            0 => [0.0, 3.0 * b],
            1 => [a / 3.0, 3.0 * a],
            _ => [a - 2.0 * wide, b + 2.0 * wide],
        };
        let [lo, hi] = [ends[0].min(self.stop), ends[1].max(self.stop)];
        [lo.max(1e-3 * hi), hi]
    }

    fn update(&mut self, cx: &Cx) {
        let (lang, f) = (cx.options.language, cx.options.reading_format());
        self.table = Table::default();
        self.chart = Chart::default();
        self.said = String::new();
        self.counted = String::new();
        let circuit = self.circuit();
        self.is_made = circuit.is_some();
        let Some(circuit) = circuit else { return };
        self.table = tabled(&circuit, lang, &f);
        let quality = self.quality();
        let level = |i: usize, ghz: f64| {
            let s = circuit.at(GIGA * ghz, &quality);
            decibel(s.at(i, 0)).max(DEEPEST)
        };
        let [lo, hi] = self.range();
        let at = |n: usize| lo + (hi - lo) * n as f64 / (POINTS - 1) as f64;
        let curve = |i: usize| (0..POINTS).map(|n| [at(n), level(i, at(n))]).collect();
        let heads = [
            (tr(lang, "ana_col_filter_frequency"), Q::WaveFrequency),
            (tr(lang, "ana_col_filter_level"), Q::Level),
        ];
        let lines = vec![
            (tr(lang, "ana_filter_through"), curve(1)),
            (tr(lang, "ana_filter_back"), curve(0)),
        ];
        self.chart = chart(&f, heads, lines);
        let wanted = match self.least_order() {
            Some(n) => tr(lang, "ana_filter_least").replace("{}", &n.to_string()),
            None => tr(lang, "ana_filter_no_order").to_owned(),
        };
        let held = f.result(Q::Level, -level(1, self.stop));
        let held = tr(lang, "ana_filter_holds").replace("{}", &held);
        self.said = format!("{held}; {wanted}");
        if self.off > 0.0 {
            self.counted = self.count(&circuit, lang);
        }
    }

    /// How many of many circuits hold what is wanted, and what matters most.
    fn count(&self, circuit: &Circuit, lang: Lang) -> String {
        let edges: &[f64] = match self.pass {
            0 | 1 => std::slice::from_ref(&self.edge),
            _ => &self.band,
        };
        let limit = |ghz: f64, most: bool, level: f64| Limit {
            frequency: GIGA * ghz,
            most,
            level,
        };
        let mut limits: Vec<Limit> = edges.iter().map(|e| limit(*e, true, self.lose)).collect();
        limits.push(limit(self.stop, false, self.held));
        let spread = Spread::Even(0.01 * self.off);
        let y = yields(circuit, &self.quality(), spread, &limits, DRAWS);
        let size = |s: &Vec<f64>| s.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let most = y.slopes.iter().enumerate();
        let most = most.max_by(|a, b| size(a.1).total_cmp(&size(b.1)));
        let Some((n, slope)) = most else {
            return String::new();
        };
        let part = format!("{:.1}", 100.0 * y.good);
        let error = format!("{:.1}", 100.0 * y.error);
        let slope = format!("{:.2}", 0.01 * size(slope));
        let words = [part, error, value_name(circuit, n, lang), slope];
        let text = tr(lang, "ana_filter_counted").to_owned();
        words.iter().fold(text, |t, w| t.replacen("{}", w, 1))
    }

    fn at(&mut self, key: &str) -> Option<&mut f64> {
        Some(match key {
            RIPPLE => &mut self.ripple,
            EDGE => &mut self.edge,
            FROM => &mut self.band[0],
            TO => &mut self.band[1],
            STOP => &mut self.stop,
            HELD => &mut self.held,
            RESISTANCE => &mut self.resistance,
            COILS => &mut self.quality[0],
            CAPACITORS => &mut self.quality[1],
            OFF => &mut self.off,
            LOSE => &mut self.lose,
            _ => return None,
        })
    }
}

/// The coil or capacitor a circuit's value `n` is, by the place of its row.
fn value_name(c: &Circuit, n: usize, lang: Lang) -> String {
    let (coil, capacitor) = ("ana_filter_coil", "ana_filter_capacitor");
    let of = |b: &Branch| match b.element {
        Element::Coil(_) => vec![coil],
        Element::Capacitor(_) => vec![capacitor],
        Element::InSeries(..) | Element::SideBySide(..) => vec![coil, capacitor],
    };
    let all = c.branches.iter().enumerate();
    let mut all = all.flat_map(|(i, b)| of(b).into_iter().map(move |name| (i, name)));
    all.nth(n).map_or_else(String::new, |(i, name)| {
        format!("{} {}", tr(lang, name), i + 1)
    })
}

fn tabled(c: &Circuit, lang: Lang, f: &NumberFormat) -> Table {
    let none = || Cell::text("-");
    let coil = |l: f64| Cell::text(f.result(Q::Inductance, 1e3 * l));
    let capacitor = |v: f64| Cell::text(f.result(Q::Capacitance, 1e12 * v));
    let end = |name: &str, r: f64| {
        let r = Cell::text(f.result(Q::Resistance, r));
        vec![Cell::text(tr(lang, name)), r, none(), none()]
    };
    let row = |(i, b): (usize, &Branch)| {
        let place = match b.across {
            true => "ana_filter_across",
            false => "ana_filter_along",
        };
        let (how, l, c) = match b.element {
            Element::Coil(l) => ("ana_filter_coil", coil(l), none()),
            Element::Capacitor(c) => ("ana_filter_capacitor", none(), capacitor(c)),
            Element::InSeries(l, c) => ("ana_filter_in_series", coil(l), capacitor(c)),
            Element::SideBySide(l, c) => ("ana_filter_side_by_side", coil(l), capacitor(c)),
        };
        let place = format!("{} {}", i + 1, tr(lang, place));
        vec![Cell::text(place), Cell::text(tr(lang, how)), l, c]
    };
    let mut rows = vec![end("ana_filter_source", c.source)];
    rows.extend(c.branches.iter().enumerate().map(row));
    rows.push(end("ana_filter_load", c.load));
    let heads = [
        "ana_col_filter_place",
        "ana_col_filter_element",
        "ana_col_filter_coil",
        "ana_col_filter_capacitor",
    ];
    Table {
        heads: heads.map(|k| tr(lang, k).to_owned()).into(),
        rows,
    }
}

impl Command for FilterDesign {
    fn id(&self) -> &'static str {
        "ana_filter"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_filter"
    }

    fn request(&self) -> Request {
        DIALOG
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.update(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let mut out = vec![row(RESPONSE, choice(RESPONSES, self.response))];
        if matches!(self.response, RIPPLES | STEEP) {
            out.extend(numbers(&[(RIPPLE, self.ripple)]));
        }
        out.push(row(PASS, choice(PASSES, self.pass)));
        match self.pass {
            0 | 1 => out.extend(numbers(&[(EDGE, self.edge)])),
            _ => out.extend(numbers(&[(FROM, self.band[0]), (TO, self.band[1])])),
        }
        let order = FieldValue::Integer {
            value: self.order,
            min: 1,
            max: MOST_ORDER as i64,
        };
        out.push(row(ORDER, order));
        out.extend(numbers(&[(STOP, self.stop), (HELD, self.held)]));
        let enabled = self.least_order().is_some();
        out.push(row(TAKE_ORDER, FieldValue::Button { enabled }));
        out.extend(numbers(&[(RESISTANCE, self.resistance)]));
        out.push(row(FIRST, choice(FIRSTS, usize::from(self.along))));
        let [coils, capacitors] = self.quality;
        out.extend(numbers(&[(COILS, coils), (CAPACITORS, capacitors)]));
        out.push(row(SERIES, choice(ROUNDED, self.rounded)));
        out.extend(numbers(&[(OFF, self.off), (LOSE, self.lose)]));
        if !self.is_made {
            out.push(row(NOTE, FieldValue::Info("ana_filter_none")));
            return out;
        }
        let list = FieldValue::List {
            rows: self.table.rows.len(),
            selected: None,
        };
        out.push(row(ELEMENTS, list));
        out.push(row(SAID, FieldValue::Text));
        if !self.counted.is_empty() {
            out.push(row(YIELD, FieldValue::Text));
        }
        out.push(row(CHART, FieldValue::Chart));
        out.push(row(SAVE, FieldValue::Button { enabled: true }));
        out
    }

    fn field_quantity(&self, key: &str) -> Option<Q> {
        match key {
            EDGE | FROM | TO | STOP => Some(Q::WaveFrequency),
            RIPPLE | HELD | LOSE => Some(Q::Level),
            RESISTANCE => Some(Q::Resistance),
            _ => None,
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            YIELD => self.counted.clone(),
            _ => self.said.clone(),
        }
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.table.list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.table.heads.clone()
    }

    fn chart(&self, _key: &str) -> Chart {
        self.chart.clone()
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (RESPONSE, FieldValue::Choice { selected, .. }) => {
                self.response = selected.min(RESPONSES.len() - 1);
            }
            (PASS, FieldValue::Choice { selected, .. }) => self.pass = selected,
            (FIRST, FieldValue::Choice { selected, .. }) => self.along = selected == 1,
            (SERIES, FieldValue::Choice { selected, .. }) => self.rounded = selected,
            (ORDER, FieldValue::Integer { value, .. }) => {
                self.order = value.clamp(1, MOST_ORDER as i64);
            }
            (_, FieldValue::Number(v)) if v.is_finite() => {
                if let Some(own) = self.at(key) {
                    *own = v;
                }
            }
            _ => {}
        }
        self.update(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            TAKE_ORDER => {
                if let Some(n) = self.least_order() {
                    self.order = n as i64;
                }
                self.update(cx);
            }
            SAVE => cx.file_request = Some(self.table.save("filter")),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_order_holds_back_what_is_wanted() {
        // Twice the edge: 6.02 dB for each order.
        let mut f = FilterDesign::default();
        assert_eq!(f.least_order(), Some(5));
        f.stop = 0.5;
        assert_eq!(f.least_order(), None);
        f.pass = 1;
        assert_eq!(f.least_order(), Some(5));
        for pass in 0..PASSES.len() {
            f.pass = pass;
            let [lo, hi] = f.range();
            assert!(lo > 0.0 && lo < hi && f.circuit().is_some());
        }
    }

    #[test]
    fn a_steep_filter_takes_odd_orders_and_is_counted() {
        let mut f = FilterDesign {
            response: STEEP,
            ripple: 0.1,
            held: 40.0,
            stop: 1.45,
            ..FilterDesign::default()
        };
        assert_eq!(f.least_order(), Some(5));
        let c = f.circuit().unwrap();
        // Three capacitors and two traps.
        assert_eq!(c.branches.len(), 5);
        f.lose = 1.0;
        let told = f.count(&c, Lang::En);
        assert!(!told.is_empty() && !told.contains("{}"), "{told}");
        f.order = 4;
        assert!(f.circuit().is_none());
    }

    #[test]
    fn a_filter_without_a_band_is_none() {
        let mut f = FilterDesign {
            pass: 2,
            ..FilterDesign::default()
        };
        f.band = [1.0, 1.0];
        assert!(f.circuit().is_none());
    }
}
