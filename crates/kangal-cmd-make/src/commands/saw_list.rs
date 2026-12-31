// SPDX-License-Identifier: AGPL-3.0-or-later
//! Saw List: the bars and plates of the part's frames with length, angles and count,
//! and the bars laid on stock lengths (docs/design/frame.md, "Saw list").

use super::{kept_rows, subject, words};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::doc::{FeatureId, FeatureKind};
use crate::frame::{self, saw};
use crate::i18n::{tr, Lang};
use crate::settings;
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_make::stock::{plan, Ask, Plan, Want};
use kangal_make::Limit;

const BARS: &str = "f_saw_bars";
const PLATES: &str = "f_saw_plates";
const STOCKS: [&str; 3] = ["f_saw_stock", "f_saw_stock2", "f_saw_stock3"];
const WIDTH: &str = "f_saw_width";
const TRIM: &str = "f_saw_trim";
const TIMES: &str = "f_saw_times";
const SAID: &str = "f_saw_said";
const PLAN: &str = "f_saw_plan";
const SAVE_BARS: &str = "f_saw_save_bars";
const SAVE_PLATES: &str = "f_saw_save_plates";
const SAVE_PLAN: &str = "f_saw_save_plan";
/// Kept for the next part.
const KEPT: &[&str] = &[STOCKS[0], STOCKS[1], STOCKS[2], WIDTH, TRIM];
/// The most frames made at once.
const MOST: i64 = 1000;

/// Equal bars of all frames.
struct Bar {
    row: saw::SawRow,
    material: String,
    /// kg of one.
    mass: f64,
}

struct Plate {
    row: saw::PlateRow,
    material: String,
    mass: f64,
}

/// The bars of one profile and material on their stocks.
struct Group {
    profile: String,
    material: String,
    /// The numbers of its rows.
    bars: Vec<usize>,
    plan: Plan,
}

/// What the plans were made from.
#[derive(Clone, PartialEq)]
struct Asked {
    stocks: [f64; 3],
    saw: f64,
    trim: f64,
    times: i64,
}

pub struct SawList {
    bars: Vec<Bar>,
    plates: Vec<Plate>,
    /// Frames that could not be read, by name.
    failed: Vec<String>,
    ask: Asked,
    groups: Vec<Group>,
    /// What `groups` was made from.
    seen: Option<Asked>,
    name: String,
    lang: Lang,
    format: NumberFormat,
}

impl Default for SawList {
    fn default() -> Self {
        SawList {
            bars: Vec::new(),
            plates: Vec::new(),
            failed: Vec::new(),
            ask: Asked {
                stocks: [6000.0, 0.0, 0.0],
                saw: 3.0,
                trim: 0.0,
                times: 1,
            },
            groups: Vec::new(),
            seen: None,
            name: String::new(),
            lang: Lang::default(),
            format: NumberFormat::default(),
        }
    }
}

impl SawList {
    fn read(&mut self, cx: &Cx) {
        self.name.clone_from(&cx.doc.state.name);
        self.bars.clear();
        self.plates.clear();
        self.failed.clear();
        for f in &cx.doc.state.features {
            let FeatureKind::Frame(data) = &f.kind else {
                continue;
            };
            let body_of = |id: FeatureId| cx.build.body(cx.build.home(id));
            let body = cx.doc.body_of(f.id).unwrap_or(f.id);
            let (_, density, _) = subject::stuff(cx, body);
            let material = subject::material(cx, body);
            let input = cx.build.input(&cx.doc, Some(f.id));
            let input = input.as_deref();
            let made = frame::every(&cx.doc, &cx.build, data, Some(f.id), input, &body_of);
            let read = made.and_then(|made| saw::list(data, &made));
            let Ok((mut bars, mut plates)) = read else {
                self.failed.push(f.name.clone());
                continue;
            };
            // A bar whose body was deleted is not wanted.
            let kinds = cx.doc.pieces_of(f.id).into_iter();
            let kinds = kinds.filter_map(|p| cx.doc.feature(p).map(|p| &p.kind));
            let there: Vec<&[u32]> = kinds
                .filter_map(|k| match k {
                    FeatureKind::Piece(p) => Some(&p.behind[..]),
                    _ => None,
                })
                .chain([&data.own[..]])
                .collect();
            let wanted = |key: &Vec<u32>| there.contains(&&key[..]);
            bars.iter_mut().for_each(|r| r.bars.retain(wanted));
            bars.retain(|r| !r.bars.is_empty());
            plates.iter_mut().for_each(|r| r.plates.retain(wanted));
            plates.retain(|r| !r.plates.is_empty());
            let mass = |volume: f64| volume * 1e-9 * density;
            self.bars.extend(bars.into_iter().map(|row| Bar {
                mass: mass(row.volume),
                material: material.clone(),
                row,
            }));
            self.plates.extend(plates.into_iter().map(|row| Plate {
                mass: mass(row.volume),
                material: material.clone(),
                row,
            }));
        }
    }

    fn times(&self) -> usize {
        self.ask.times.clamp(1, MOST) as usize
    }

    /// Lays the bars of each profile on stock lengths.
    fn lay(&mut self) {
        if self.seen.as_ref() == Some(&self.ask) {
            return;
        }
        self.seen = Some(self.ask.clone());
        let ask = Ask {
            stocks: self.ask.stocks.into_iter().filter(|s| *s > 0.0).collect(),
            saw: self.ask.saw,
            trim: self.ask.trim,
        };
        let mut kinds: Vec<Vec<usize>> = Vec::new();
        for (i, b) in self.bars.iter().enumerate() {
            let same = |k: &&mut Vec<usize>| {
                let q = &self.bars[k[0]];
                q.row.profile == b.row.profile
                    && q.material == b.material
                    && (q.row.area - b.row.area).abs() < 1e-6 * b.row.area
            };
            match kinds.iter_mut().find(same) {
                Some(k) => k.push(i),
                None => kinds.push(vec![i]),
            }
        }
        let times = self.times();
        let laid = kinds.into_iter().filter_map(|bars| {
            let want = |i: &usize| Want {
                length: self.bars[*i].row.length,
                count: self.bars[*i].row.bars.len() * times,
            };
            let wanted: Vec<Want> = bars.iter().map(want).collect();
            let first = &self.bars[bars[0]];
            Some(Group {
                profile: first.row.profile.clone(),
                material: first.material.clone(),
                plan: plan(&ask, &wanted)?,
                bars,
            })
        });
        self.groups = laid.collect();
    }

    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn bar_table(&self) -> Table {
        let f = &self.format;
        let angle = |v: Option<f64>, none: &str| match v {
            Some(v) => Cell::of(f, Q::Angle, v),
            None => Cell::text(none),
        };
        let shaped = self.word("saw_shaped");
        let row = |(n, b): (usize, &Bar)| {
            vec![
                Cell::text((n + 1).to_string()),
                Cell::text((b.row.bars.len() * self.times()).to_string()),
                Cell::text(b.row.profile.clone()),
                Cell::of(f, Q::Length, b.row.length),
                angle(b.row.ends[0], &shaped),
                angle(b.row.ends[1], &shaped),
                angle(b.row.twist, "-"),
                Cell::text(b.material.clone()),
                Cell::of(f, Q::Mass, b.mass),
            ]
        };
        Table {
            heads: vec![
                self.word("saw_col_number"),
                self.word("saw_col_count"),
                self.word("saw_col_profile"),
                head(&self.word("saw_col_length"), f, Q::Length),
                head(&self.word("saw_col_begin"), f, Q::Angle),
                head(&self.word("saw_col_end"), f, Q::Angle),
                head(&self.word("saw_col_twist"), f, Q::Angle),
                self.word("saw_col_material"),
                head(&self.word("saw_col_mass"), f, Q::Mass),
            ],
            rows: self.bars.iter().enumerate().map(row).collect(),
        }
    }

    fn plate_table(&self) -> Table {
        let f = &self.format;
        let row = |p: &Plate| {
            let [a, b, t] = p.row.size;
            vec![
                Cell::text((p.row.plates.len() * self.times()).to_string()),
                Cell::text(self.word(p.row.what)),
                Cell::of(f, Q::Length, a),
                Cell::of(f, Q::Length, b),
                Cell::of(f, Q::Length, t),
                Cell::text(p.material.clone()),
                Cell::of(f, Q::Mass, p.mass),
            ]
        };
        Table {
            heads: vec![
                self.word("saw_col_count"),
                self.word("saw_col_plate"),
                head(&self.word("saw_col_length"), f, Q::Length),
                head(&self.word("saw_col_width"), f, Q::Length),
                head(&self.word("saw_col_thickness"), f, Q::Length),
                self.word("saw_col_material"),
                head(&self.word("saw_col_mass"), f, Q::Mass),
            ],
            rows: self.plates.iter().map(row).collect(),
        }
    }

    fn plan_table(&self) -> Table {
        let f = &self.format;
        let mut rows = Vec::new();
        for g in &self.groups {
            for own in &g.plan.fillings {
                let pieces = (own.pieces.iter().zip(&g.bars)).filter(|p| *p.0 > 0);
                let named = pieces.map(|(n, i)| {
                    let length = f.result_number(Q::Length, self.bars[*i].row.length);
                    format!("{n} x {length} (#{})", i + 1)
                });
                rows.push(vec![
                    Cell::text(own.times.to_string()),
                    Cell::text(g.profile.clone()),
                    Cell::of(f, Q::Length, own.stock),
                    Cell::text(named.collect::<Vec<_>>().join(" + ")),
                    Cell::of(f, Q::Length, own.rest),
                ]);
            }
        }
        Table {
            heads: vec![
                self.word("saw_col_count"),
                self.word("saw_col_profile"),
                head(&self.word("saw_col_stock"), f, Q::Length),
                self.word("saw_col_pieces"),
                head(&self.word("saw_col_rest"), f, Q::Length),
            ],
            rows,
        }
    }

    fn said(&self) -> String {
        let length = |v: f64| self.format.result(Q::Length, v);
        let mut out = Vec::new();
        if self.bars.is_empty() {
            out.push(self.word("saw_none"));
        }
        for g in &self.groups {
            let own = g.bars.iter().map(|i| {
                let row = &self.bars[*i].row;
                row.length * (row.bars.len() * self.times()) as f64
            });
            let long = g.plan.too_long.iter().map(|i| {
                let row = &self.bars[g.bars[*i]].row;
                row.length * (row.bars.len() * self.times()) as f64
            });
            let used = own.sum::<f64>() - long.sum::<f64>();
            let waste = match g.plan.bought > 0.0 {
                true => 100.0 * (1.0 - used / g.plan.bought),
                false => 0.0,
            };
            let proven = match g.plan.is_best() {
                true => self.word("saw_best"),
                false => words::filled(&self.word("saw_not_proven"), &[length(g.plan.bound)]),
            };
            let values = [
                format!("{} {}", g.profile, g.material)
                    .trim_end()
                    .to_owned(),
                g.plan.stocks().to_string(),
                length(g.plan.bought),
                format!("{waste:.1} %"),
                proven,
            ];
            out.push(words::filled(&self.word("saw_result"), &values));
            for i in &g.plan.too_long {
                let long = self.bars[g.bars[*i]].row.length;
                out.push(words::filled(&self.word("saw_too_long"), &[length(long)]));
            }
        }
        if !self.failed.is_empty() {
            let names = self.failed.join(", ");
            out.push(words::filled(&self.word("saw_failed"), &[names]));
        }
        out.join("\n")
    }
}

impl Command for SawList {
    fn id(&self) -> &'static str {
        "make_saw_list"
    }

    fn prompt(&self) -> &'static str {
        "prompt_make_saw_list"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_make_part_only");
        }
        self.ask.saw = settings::shop(cx).get(Limit::SawWidth);
        kept_rows::recall(cx, self, KEPT);
        self.read(cx);
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        self.lay();
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let list = |rows| FieldValue::List {
            rows,
            selected: None,
        };
        let save = |rows: usize| FieldValue::Button { enabled: rows > 0 };
        let mut out = vec![
            row(BARS, list(self.bars.len())),
            row(SAVE_BARS, save(self.bars.len())),
        ];
        if !self.plates.is_empty() {
            out.push(row(PLATES, list(self.plates.len())));
            out.push(row(SAVE_PLATES, save(self.plates.len())));
        }
        out.push(row(
            TIMES,
            FieldValue::Integer {
                value: self.ask.times,
                min: 1,
                max: MOST,
            },
        ));
        for (key, v) in STOCKS.into_iter().zip(self.ask.stocks) {
            out.push(row(key, FieldValue::Length(v)));
        }
        out.push(row(WIDTH, FieldValue::Length(self.ask.saw)));
        out.push(row(TRIM, FieldValue::Length(self.ask.trim)));
        let plans = self.plan_table().rows.len();
        out.push(row(SAID, FieldValue::Text));
        out.push(row(PLAN, list(plans)));
        out.push(row(SAVE_PLAN, save(plans)));
        out
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            BARS => self.bar_table().list(),
            PLATES => self.plate_table().list(),
            PLAN => self.plan_table().list(),
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            BARS => self.bar_table().heads,
            PLATES => self.plate_table().heads,
            PLAN => self.plan_table().heads,
            _ => Vec::new(),
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.said(),
            _ => String::new(),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            BARS => "f_saw_bars_help",
            "f_saw_stock2" | "f_saw_stock3" => "f_saw_stock2_help",
            TRIM => "f_saw_trim_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (TIMES, FieldValue::Integer { value, .. }) => self.ask.times = value.clamp(1, MOST),
            (WIDTH, FieldValue::Length(v)) if v >= 0.0 => self.ask.saw = v,
            (TRIM, FieldValue::Length(v)) if v >= 0.0 => self.ask.trim = v,
            (key, FieldValue::Length(v)) if v >= 0.0 => {
                if let Some(i) = STOCKS.iter().position(|k| *k == key) {
                    self.ask.stocks[i] = v;
                }
            }
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let (table, what) = match key {
            SAVE_BARS => (self.bar_table(), "saw_file_bars"),
            SAVE_PLATES => (self.plate_table(), "saw_file_plates"),
            SAVE_PLAN => (self.plan_table(), "saw_file_plan"),
            _ => return Ok(Flow::Continue),
        };
        if table.rows.is_empty() {
            return Err("err_saw_none");
        }
        let name = format!("{} {}", self.name, self.word(what));
        cx.file_request = Some(table.save(&name));
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        Ok(Flow::Finish)
    }
}
