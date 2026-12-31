// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filter of Lines: the pieces of line or the couplings a filter or a coupler
//! is made of, and what they do over the frequency.

use super::{chart, numbers, DIALOG, GIGA};
use crate::command::{Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_waves::filters::coupling::{Couplings, MOST};
use kangal_waves::filters::on_lines::{Coupled, Coupler, Stepped};
use kangal_waves::filters::{Response, MOST_ORDER};
use kangal_waves::{decibel, LIGHT};

const KIND: &str = "f_ana_pieces_kind";
const RESPONSE: &str = "f_ana_filter_response";
const RIPPLE: &str = "f_ana_filter_ripple";
const ORDER: &str = "f_ana_filter_order";
const EDGE: &str = "f_ana_filter_edge";
const MIDDLE: &str = "f_ana_pieces_middle";
const BAND: &str = "f_ana_pieces_band";
const RESISTANCE: &str = "f_ana_filter_resistance";
const LOW: &str = "f_ana_pieces_low";
const HIGH: &str = "f_ana_pieces_high";
const ECHO: &str = "f_ana_pieces_echo";
const FIRST_ZERO: &str = "f_ana_pieces_zero";
const SECOND_ZERO: &str = "f_ana_pieces_zero_2";
const HANDED: &str = "f_ana_pieces_handed";
const RESULTS: &str = "f_ana_pieces_results";
const CHART: &str = "f_ana_pieces_chart";
const MIND: &str = "f_ana_pieces_mind";
const NOTE: &str = "f_ana_filter_note";
const SAVE: &str = "f_ana_filter_save";

const KINDS: &[&str] = &[
    "ana_pieces_stepped",
    "ana_pieces_coupled",
    "ana_pieces_resonators",
    "ana_pieces_halves",
    "ana_pieces_square",
    "ana_pieces_beside",
];
const STEPPED: usize = 0;
const COUPLED: usize = 1;
const RESONATORS: usize = 2;
const RESPONSES: &[&str] = &["ana_filter_flat", "ana_filter_ripple", "ana_filter_delay"];
const POINTS: usize = 401;
/// The chart ends here, dB.
const DEEPEST: f64 = -100.0;

pub struct FilterOfLines {
    kind: usize,
    response: usize,
    /// dB.
    ripple: f64,
    order: i64,
    /// GHz: the edge of a stepped line, else the middle.
    middle: f64,
    /// GHz.
    band: f64,
    resistance: f64,
    low: f64,
    high: f64,
    /// dB: what may come back of resonators.
    echo: f64,
    /// GHz at which nothing goes through; 0: none.
    zeros: [f64; 2],
    /// dB handed to the strip beside.
    handed: f64,
    table: Table,
    chart: Chart,
    mind: &'static str,
    is_made: bool,
}

impl Default for FilterOfLines {
    fn default() -> Self {
        FilterOfLines {
            kind: STEPPED,
            response: 0,
            ripple: 0.5,
            order: 5,
            middle: 2.0,
            band: 0.1,
            resistance: 50.0,
            low: 20.0,
            high: 120.0,
            echo: 20.0,
            zeros: [0.0; 2],
            handed: 10.0,
            table: Table::default(),
            chart: Chart::default(),
            mind: "",
            is_made: false,
        }
    }
}

/// A result: its rows, and what is told beside them.
struct Made {
    heads: Vec<&'static str>,
    rows: Vec<Vec<Cell>>,
    mind: &'static str,
    /// Curves by the key of their names: levels at a frequency in GHz.
    curves: Vec<&'static str>,
    at: Box<dyn Fn(f64) -> Option<Vec<f64>>>,
}

impl FilterOfLines {
    fn response(&self) -> Response {
        match self.response {
            0 => Response::Flat,
            1 => Response::Ripple(self.ripple),
            _ => Response::FlatDelay,
        }
    }

    fn order(&self) -> usize {
        usize::try_from(self.order).unwrap_or(0)
    }

    fn made(&self, lang: Lang, f: &NumberFormat) -> Option<Made> {
        if !(self.middle > 0.0) {
            return None;
        }
        match self.kind {
            STEPPED => self.stepped(lang, f),
            COUPLED => self.coupled(lang, f),
            RESONATORS => self.resonators(lang, f),
            _ => self.coupler(lang, f),
        }
    }

    fn stepped(&self, lang: Lang, f: &NumberFormat) -> Option<Made> {
        let limits = [self.low, self.high];
        let own = Stepped::of(self.response(), self.order(), self.resistance, limits)?;
        // mm, of a line in air.
        let wave = LIGHT / (GIGA * self.middle);
        let end = |key: &str, r: f64| {
            let none = || Cell::text("-");
            vec![
                Cell::text(tr(lang, key)),
                Cell::text(f.result(Q::Resistance, r)),
                none(),
                none(),
            ]
        };
        let mut rows = vec![end("ana_filter_source", own.source)];
        rows.extend(own.pieces.iter().enumerate().map(|(i, p)| {
            let part = p.angle / std::f64::consts::TAU;
            vec![
                Cell::text((i + 1).to_string()),
                Cell::text(f.result(Q::Resistance, p.impedance)),
                Cell::text(f.result(Q::Angle, p.angle)),
                Cell::text(f.result(Q::Length, part * wave)),
            ]
        }));
        rows.push(end("ana_filter_load", own.load));
        let mind = match own.is_short() {
            true => "ana_pieces_short",
            false => "ana_pieces_long",
        };
        let edge = self.middle;
        Some(Made {
            heads: vec![
                "ana_col_pieces_piece",
                "ana_col_pieces_impedance",
                "ana_col_pieces_angle",
                "ana_col_pieces_length",
            ],
            rows,
            mind,
            curves: vec!["ana_filter_through", "ana_filter_back"],
            at: Box::new(move |ghz| {
                let s = own.at(ghz / edge)?;
                Some(vec![decibel(s.at(1, 0)), decibel(s.at(0, 0))])
            }),
        })
    }

    fn coupled(&self, lang: Lang, f: &NumberFormat) -> Option<Made> {
        let band = self.band / self.middle;
        let own = Coupled::of(self.response(), self.order(), self.resistance, band)?;
        let wave = LIGHT / (GIGA * self.middle);
        let row = |(i, [alike, against]): (usize, &[f64; 2])| {
            vec![
                Cell::text(format!("{} {}", tr(lang, "ana_pieces_pair"), i + 1)),
                Cell::text(f.result(Q::Resistance, *alike)),
                Cell::text(f.result(Q::Resistance, *against)),
                Cell::text(f.result(Q::Length, 0.25 * wave)),
            ]
        };
        let middle = self.middle;
        Some(Made {
            heads: vec![
                "ana_col_pieces_piece",
                "ana_col_pieces_alike",
                "ana_col_pieces_against",
                "ana_col_pieces_length",
            ],
            rows: own.pairs.iter().enumerate().map(row).collect(),
            mind: "ana_pieces_coupled_mind",
            curves: vec!["ana_filter_through", "ana_filter_back"],
            at: Box::new(move |ghz| {
                let s = own.at(ghz / middle)?;
                Some(vec![decibel(s.at(1, 0)), decibel(s.at(0, 0))])
            }),
        })
    }

    fn resonators(&self, lang: Lang, f: &NumberFormat) -> Option<Made> {
        let (middle, width) = (self.middle, self.band / self.middle);
        if !(width > 0.0 && width < 1.0) {
            return None;
        }
        let of_prototype = move |ghz: f64| (ghz / middle - middle / ghz) / width;
        let zeros = self.zeros.iter().filter(|z| **z > 0.0);
        let zeros: Vec<f64> = zeros.map(|z| of_prototype(*z)).collect();
        let own = Couplings::of(self.order(), self.echo, &zeros)?;
        let last = own.size - 1;
        let name = |i: usize| match i {
            0 => tr(lang, "ana_filter_source").to_owned(),
            i if i == last => tr(lang, "ana_filter_load").to_owned(),
            i => i.to_string(),
        };
        let mut rows = Vec::new();
        for (i, j) in (0..own.size).flat_map(|i| (i..own.size).map(move |j| (i, j))) {
            let m = own.at(i, j);
            if m == 0.0 {
                continue;
            }
            // Between resonators as a part of the frequency; at the ends the
            // quality the load gives the resonator; of one its own frequency.
            let ends = usize::from(i == 0) + usize::from(j == last);
            let (what, value) = match (i == j, ends) {
                (true, _) => {
                    let tuned = middle * (1.0 - 0.5 * m * width);
                    ("ana_pieces_tuned", f.result(Q::WaveFrequency, tuned))
                }
                (_, 0) => ("ana_pieces_handing", f.result(Q::Real, m * width)),
                (_, 1) => {
                    let quality = 1.0 / (width * m * m);
                    ("ana_pieces_outer", f.result(Q::Real, quality))
                }
                _ => ("ana_pieces_past", f.result(Q::Real, m)),
            };
            rows.push(vec![
                Cell::text(match i == j {
                    true => name(i),
                    false => format!("{} - {}", name(i), name(j)),
                }),
                Cell::text(f.result(Q::Real, m)),
                Cell::text(tr(lang, what)),
                Cell::text(value),
            ]);
        }
        Some(Made {
            heads: vec![
                "ana_col_pieces_between",
                "ana_col_pieces_coupling",
                "ana_col_pieces_meaning",
                "ana_col_line_value",
            ],
            rows,
            mind: "ana_pieces_resonators_mind",
            curves: vec!["ana_filter_through", "ana_filter_back"],
            at: Box::new(move |ghz| {
                let [back, through] = own.answers(of_prototype(ghz))?;
                Some(vec![decibel(through), decibel(back)])
            }),
        })
    }

    fn coupler(&self, lang: Lang, f: &NumberFormat) -> Option<Made> {
        let beside = Coupler::Beside(10f64.powf(-0.05 * self.handed));
        let (own, names, curves, mind) = match self.kind {
            3 => (
                Coupler::Halves,
                ["ana_pieces_quarters", "ana_pieces_between_ends"],
                vec!["ana_filter_back", "ana_pieces_half", "ana_pieces_ends"],
                "ana_pieces_halves_mind",
            ),
            4 => (
                Coupler::Square,
                ["ana_pieces_along", "ana_pieces_cross"],
                vec![
                    "ana_filter_back",
                    "ana_pieces_on",
                    "ana_pieces_over",
                    "ana_pieces_nothing",
                ],
                "ana_pieces_square_mind",
            ),
            _ => (
                beside,
                ["ana_line_alike", "ana_line_against"],
                vec![
                    "ana_filter_back",
                    "ana_pieces_on",
                    "ana_pieces_over",
                    "ana_pieces_nothing",
                ],
                "ana_pieces_beside_mind",
            ),
        };
        let refer = self.resistance;
        let values = own.values(refer)?;
        let row = |(name, r): (&str, &f64)| {
            vec![
                Cell::text(tr(lang, name)),
                Cell::text(f.result(Q::Resistance, *r)),
            ]
        };
        let middle = self.middle;
        let is_halves = own == Coupler::Halves;
        Some(Made {
            heads: vec!["ana_col_line_what", "ana_col_line_value"],
            rows: names.into_iter().zip(&values).map(row).collect(),
            mind,
            curves,
            at: Box::new(move |ghz| {
                let s = own.at(ghz / middle, refer)?;
                let to = |i: usize| decibel(s.at(i, 0));
                Some(match is_halves {
                    true => vec![to(0), to(1), decibel(s.at(2, 1))],
                    false => (0..4).map(to).collect(),
                })
            }),
        })
    }

    /// GHz: what the chart shows.
    fn range(&self) -> [f64; 2] {
        let m = self.middle;
        match self.kind {
            STEPPED => [3e-3 * m, 3.0 * m],
            COUPLED | RESONATORS => {
                let far = self.zeros.iter().filter(|z| **z > 0.0);
                let far = far.map(|z| 1.2 * (z - m).abs());
                let wide = far.fold(2.0 * self.band, f64::max).min(0.9 * m);
                [m - wide, m + wide]
            }
            _ => [0.2 * m, 1.8 * m],
        }
    }

    fn update(&mut self, cx: &Cx) {
        let (lang, f) = (cx.options.language, cx.options.reading_format());
        self.table = Table::default();
        self.chart = Chart::default();
        let made = self.made(lang, &f);
        self.is_made = made.is_some();
        let Some(made) = made else { return };
        self.mind = made.mind;
        self.table = Table {
            heads: made.heads.iter().map(|k| tr(lang, k).to_owned()).collect(),
            rows: made.rows,
        };
        let [lo, hi] = self.range();
        let at = |n: usize| lo + (hi - lo) * n as f64 / (POINTS - 1) as f64;
        let all: Vec<(f64, Vec<f64>)> = (0..POINTS)
            .filter_map(|n| Some((at(n), (made.at)(at(n))?)))
            .collect();
        let curve = |i: usize| all.iter().map(|(x, v)| [*x, v[i].max(DEEPEST)]).collect();
        let lines = made.curves.iter().enumerate();
        let lines = lines.map(|(i, key)| (tr(lang, key), curve(i))).collect();
        let heads = [
            (tr(lang, "ana_col_filter_frequency"), Q::WaveFrequency),
            (tr(lang, "ana_col_filter_level"), Q::Level),
        ];
        self.chart = chart(&f, heads, lines);
    }

    fn at(&mut self, key: &str) -> Option<&mut f64> {
        Some(match key {
            RIPPLE => &mut self.ripple,
            EDGE | MIDDLE => &mut self.middle,
            BAND => &mut self.band,
            RESISTANCE => &mut self.resistance,
            LOW => &mut self.low,
            HIGH => &mut self.high,
            ECHO => &mut self.echo,
            FIRST_ZERO => &mut self.zeros[0],
            SECOND_ZERO => &mut self.zeros[1],
            HANDED => &mut self.handed,
            _ => return None,
        })
    }
}

impl Command for FilterOfLines {
    fn id(&self) -> &'static str {
        "ana_line_filter"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_line_filter"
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
        let mut out = vec![row(KIND, choice(KINDS, self.kind))];
        if matches!(self.kind, STEPPED | COUPLED) {
            out.push(row(RESPONSE, choice(RESPONSES, self.response)));
            if self.response == 1 {
                out.extend(numbers(&[(RIPPLE, self.ripple)]));
            }
        }
        if self.kind <= RESONATORS {
            let most = if self.kind == RESONATORS {
                MOST
            } else {
                MOST_ORDER
            };
            let value = FieldValue::Integer {
                value: self.order,
                min: 1,
                max: most as i64,
            };
            out.push(row(ORDER, value));
        }
        match self.kind {
            STEPPED => out.extend(numbers(&[
                (EDGE, self.middle),
                (LOW, self.low),
                (HIGH, self.high),
            ])),
            COUPLED => out.extend(numbers(&[(MIDDLE, self.middle), (BAND, self.band)])),
            RESONATORS => out.extend(numbers(&[
                (MIDDLE, self.middle),
                (BAND, self.band),
                (ECHO, self.echo),
                (FIRST_ZERO, self.zeros[0]),
                (SECOND_ZERO, self.zeros[1]),
            ])),
            3 | 4 => out.extend(numbers(&[(MIDDLE, self.middle)])),
            _ => out.extend(numbers(&[(MIDDLE, self.middle), (HANDED, self.handed)])),
        }
        if self.kind != RESONATORS {
            out.extend(numbers(&[(RESISTANCE, self.resistance)]));
        }
        if !self.is_made {
            out.push(row(NOTE, FieldValue::Info("ana_pieces_none")));
            return out;
        }
        let list = FieldValue::List {
            rows: self.table.rows.len(),
            selected: None,
        };
        out.push(row(RESULTS, list));
        out.push(row(CHART, FieldValue::Chart));
        out.push(row(MIND, FieldValue::Info(self.mind)));
        out.push(row(SAVE, FieldValue::Button { enabled: true }));
        out
    }

    fn field_quantity(&self, key: &str) -> Option<Q> {
        match key {
            EDGE | MIDDLE | BAND | FIRST_ZERO | SECOND_ZERO => Some(Q::WaveFrequency),
            RIPPLE | ECHO | HANDED => Some(Q::Level),
            RESISTANCE | LOW | HIGH => Some(Q::Resistance),
            _ => None,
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
            (KIND, FieldValue::Choice { selected, .. }) => {
                self.kind = selected.min(KINDS.len() - 1);
            }
            (RESPONSE, FieldValue::Choice { selected, .. }) => {
                self.response = selected.min(RESPONSES.len() - 1);
            }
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
        if key == SAVE {
            cx.file_request = Some(self.table.save("filter of lines"));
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
    fn every_kind_gives_rows_and_curves() {
        let f = NumberFormat::default();
        for kind in 0..KINDS.len() {
            let mut own = FilterOfLines {
                kind,
                ..FilterOfLines::default()
            };
            let made = own.made(Lang::En, &f).unwrap();
            assert!(made.rows.iter().all(|r| r.len() == made.heads.len()));
            let [lo, hi] = own.range();
            assert!(lo > 0.0 && hi > lo);
            let levels = (made.at)(0.99 * own.middle).unwrap();
            assert_eq!(levels.len(), made.curves.len(), "{kind}");
            for field in own.fields() {
                if let FieldValue::Number(_) = field.value {
                    assert!(own.at(field.key).is_some(), "{}", field.key);
                }
            }
        }
    }

    /// A zero beside the band adds a coupling past two resonators.
    #[test]
    fn a_zero_is_a_coupling_across() {
        let f = NumberFormat::default();
        let mut own = FilterOfLines {
            kind: RESONATORS,
            order: 4,
            ..FilterOfLines::default()
        };
        let plain = own.made(Lang::En, &f).unwrap().rows.len();
        assert_eq!(plain, 5);
        own.zeros = [1.9, 2.1];
        assert!(own.made(Lang::En, &f).unwrap().rows.len() > plain);
        own.zeros = [2.0, 0.0];
        assert!(own.made(Lang::En, &f).is_none(), "a zero in the band");
    }
}
