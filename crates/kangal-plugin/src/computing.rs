// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a plugin's dialog below its own (docs/design/
//! plugin-computations.md): the numbers, tables and charts its script showed,
//! one of its values varied, and keeping all of it in the part.

use crate::command::Ready;
use crate::manifest::RowKind;
use crate::rows::{number_of, Described, Held};
use kangal_core::command::{Axis, Chart, Cx, Field, FieldValue, FileRequest, ListRow, Series};
use kangal_core::computation::{Computation, Shown};
use kangal_core::computed_shown::{chart, csv, head_text, table, value_text, Read};
use kangal_core::i18n::{tr, Lang};
use kangal_core::plugin_script::{Keeps, Sweep, Trial};
use kangal_core::units::{NumberFormat, Quantity};
use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

pub(crate) const KEPT: &str = "f_plugin_kept";
pub(crate) const FORGET: &str = "f_plugin_forget";
pub(crate) const RESULTS: &str = "f_plugin_results";
pub(crate) const SAVE: &str = "f_plugin_save";
pub(crate) const CUT: &str = "f_plugin_cut";
pub(crate) const VARY: &str = "f_plugin_vary";
pub(crate) const FROM: &str = "f_plugin_from";
pub(crate) const TO: &str = "f_plugin_to";
pub(crate) const COUNT: &str = "f_plugin_count";
pub(crate) const SWEPT: &str = "f_plugin_swept";
pub(crate) const SWEPT_CHART: &str = "f_plugin_swept_chart";
pub(crate) const KEEP: &str = "f_plugin_keep";
pub(crate) const NAME: &str = "f_plugin_name";
pub(crate) const AS_PARAMETERS: &str = "f_plugin_as_parameters";
/// The names of the tables and charts, and these, as many as a script shows.
pub(crate) const TABLES: [[&str; 2]; 10] = [
    ["f_plugin_table_name_1", "f_plugin_table_1"],
    ["f_plugin_table_name_2", "f_plugin_table_2"],
    ["f_plugin_table_name_3", "f_plugin_table_3"],
    ["f_plugin_table_name_4", "f_plugin_table_4"],
    ["f_plugin_table_name_5", "f_plugin_table_5"],
    ["f_plugin_table_name_6", "f_plugin_table_6"],
    ["f_plugin_table_name_7", "f_plugin_table_7"],
    ["f_plugin_table_name_8", "f_plugin_table_8"],
    ["f_plugin_table_name_9", "f_plugin_table_9"],
    ["f_plugin_table_name_10", "f_plugin_table_10"],
];
pub(crate) const CHARTS: [[&str; 2]; 10] = [
    ["f_plugin_chart_name_1", "f_plugin_chart_1"],
    ["f_plugin_chart_name_2", "f_plugin_chart_2"],
    ["f_plugin_chart_name_3", "f_plugin_chart_3"],
    ["f_plugin_chart_name_4", "f_plugin_chart_4"],
    ["f_plugin_chart_name_5", "f_plugin_chart_5"],
    ["f_plugin_chart_name_6", "f_plugin_chart_6"],
    ["f_plugin_chart_name_7", "f_plugin_chart_7"],
    ["f_plugin_chart_name_8", "f_plugin_chart_8"],
    ["f_plugin_chart_name_9", "f_plugin_chart_9"],
    ["f_plugin_chart_name_10", "f_plugin_chart_10"],
];
/// The first option of [`VARY`].
pub(crate) const NOTHING: &str = "plugin_vary_nothing";

/// The texts of these rows.
pub(crate) const TEXT: &[(&str, &str, &str)] = &[
    (KEPT, "Computations in this part", ""),
    ("plugin_kept_new", "New computation", ""),
    (FORGET, "Delete This Computation", ""),
    (RESULTS, "Results", ""),
    ("plugin_col_result", "Result", ""),
    ("plugin_col_value", "Value", ""),
    (SAVE, "Save as a Table...", ""),
    (CUT, "Results", ""),
    ("plugin_cut", "Too long for a preview: OK computes it", ""),
    (VARY, "Vary a value", ""),
    (NOTHING, "Nothing", ""),
    (FROM, "From", ""),
    (TO, "To", ""),
    (COUNT, "Values", ""),
    (SWEPT, "Results by value", ""),
    (SWEPT_CHART, "The result chosen above, by value", ""),
    (KEEP, "Keep in the part", ""),
    (NAME, "Name", ""),
    (AS_PARAMETERS, "Results are parameters of the part", ""),
    ("err_plugin_name", "The computation needs a name", ""),
];

/// So many values a sweep has at most.
const MOST: i64 = 21;
/// A sweep begins and ends this part of the value beside it.
const BESIDE: f64 = 0.2;
/// Of a temperature, K: a part of it says nothing.
const WARMER: f64 = 20.0;

/// The state of these rows.
pub(crate) struct Computing {
    of: &'static Ready,
    /// The computations of this command in the part: id and name.
    kept: Vec<(u64, String)>,
    /// The part can keep one.
    in_part: bool,
    /// The one the dialog is on; 0: a new one.
    id: u64,
    name: String,
    keep: bool,
    as_parameters: bool,
    /// The version that made it, when it is another one.
    pub other: Option<String>,
    /// The row that is varied, by its place in the dialog.
    vary: Option<usize>,
    /// In the units of the description.
    from: f64,
    to: f64,
    count: i64,
    /// The result the chart of the sweep is of.
    charted: usize,
    format: NumberFormat,
}

/// These options for as long as the program runs, as a choice needs them. A
/// dialog has few such lists, each is made once.
fn options(keys: Vec<&'static str>) -> &'static [&'static str] {
    static MADE: Mutex<BTreeSet<&'static [&'static str]>> = Mutex::new(BTreeSet::new());
    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(own) = made.get(keys.as_slice()) {
        return *own;
    }
    let own: &'static [&'static str] = Vec::leak(keys);
    made.insert(own);
    own
}

impl Computing {
    pub fn new(of: &'static Ready) -> Computing {
        Computing {
            of,
            kept: Vec::new(),
            in_part: false,
            id: 0,
            name: String::new(),
            keep: true,
            as_parameters: true,
            other: None,
            vary: None,
            from: 0.0,
            to: 0.0,
            count: 9,
            charted: 0,
            format: NumberFormat::default(),
        }
    }

    fn is_own(&self, c: &Computation) -> bool {
        c.of.plugin == self.of.plugin.id && c.of.command == self.of.what.id
    }

    /// Follows the part and the options.
    pub fn sync(&mut self, cx: &Cx) {
        self.format = cx.options.reading_format();
        if !self.of.what.computes {
            return;
        }
        self.in_part = cx.doc.is_part() && cx.read_only.is_none();
        let all = &cx.doc.state.computations;
        let own = all.iter().filter(|c| self.is_own(c));
        self.kept = own.map(|c| (c.id, c.name.clone())).collect();
        // Undo took it away.
        if !self.kept.iter().any(|k| k.0 == self.id) {
            self.id = 0;
            self.other = None;
        }
        if self.name.is_empty() && self.id == 0 {
            self.name = self.fresh_name(cx);
        }
    }

    fn fresh_name(&self, cx: &Cx) -> String {
        let base = self.of.what.name.trim_end_matches(['.', '\u{2026}', ' ']);
        cx.doc.free_computation_name(base, 0)
    }

    /// Row `row` of the kept ones was chosen: `held` holds its values.
    fn choose(&mut self, cx: &Cx, row: usize, held: &mut [Held]) {
        let id = row.checked_sub(1).and_then(|i| self.kept.get(i));
        let Some(c) = id.and_then(|k| cx.doc.computation(k.0)) else {
            self.id = 0;
            self.other = None;
            self.name = self.fresh_name(cx);
            return;
        };
        for (d, held) in self.of.rows.iter().zip(held) {
            // A row it did not have has its first value.
            *held = Held::first(d);
            if let Some(row) = c.of.rows.iter().find(|r| r.row == d.name) {
                held.remember(d, row);
            }
        }
        self.id = c.id;
        self.name.clone_from(&c.name);
        self.as_parameters = c.as_parameters;
        self.keep = true;
        let own = &self.of.plugin.version;
        self.other = (*own != c.of.version).then(|| c.of.version.clone());
    }

    /// A click in a list; true when the values of the dialog are others now.
    pub fn select(&mut self, cx: &Cx, key: &str, row: Option<usize>, held: &mut [Held]) -> bool {
        match (key, row) {
            (KEPT, Some(row)) => {
                self.choose(cx, row, held);
                true
            }
            (RESULTS, Some(row)) => {
                self.charted = row;
                false
            }
            _ => false,
        }
    }

    // ---- the sweep ------------------------------------------------------------

    fn varied(&self) -> Option<&'static Described> {
        self.of.rows.get(self.vary?)
    }

    /// The places of the rows that can be varied now.
    fn numbers(&self, there: &[bool]) -> Vec<usize> {
        let rows = self.of.rows.iter().zip(there).enumerate();
        rows.filter(|(_, (d, there))| **there && d.is_number())
            .map(|(i, _)| i)
            .collect()
    }

    /// Row `at` is varied from now on, round the value it has.
    fn start_sweep(&mut self, at: Option<usize>, held: &[Held]) {
        self.vary = at;
        let Some((d, Held::Number(now))) = self.varied().zip(at.and_then(|i| held.get(i))) else {
            self.vary = None;
            return;
        };
        let beside = match d.quantity {
            Some(Quantity::Temperature) => WARMER,
            _ if *now == 0.0 => 1.0,
            // Less would be the same whole number again.
            _ if d.row.kind == RowKind::Whole => (BESIDE * now.abs()).ceil(),
            _ => BESIDE * now.abs(),
        };
        let inside = |v: f64| {
            let v = d.row.least.map_or(v, |l| v.max(l));
            d.row.most.map_or(v, |m| v.min(m))
        };
        (self.from, self.to) = (inside(now - beside), inside(now + beside));
    }

    /// The values of it, those the row takes.
    fn values(&self, d: &Described) -> Vec<f64> {
        let steps = (self.count - 1).max(1) as f64;
        let value = |i: i64| {
            let v = self.from + (self.to - self.from) * i as f64 / steps;
            match d.row.kind {
                RowKind::Whole => v.round(),
                _ => v,
            }
        };
        let mut out: Vec<f64> = (0..self.count).map(value).collect();
        out.retain(|v| Held::Number(*v).is_good(d));
        out.dedup();
        out
    }

    /// What is varied in the preview; `there`: the rows that are there.
    pub fn sweep(&self, there: impl Fn(usize) -> bool) -> Option<Sweep> {
        let at = self.vary.filter(|&i| there(i))?;
        let d = self.of.rows.get(at)?;
        Some(Sweep {
            row: d.name.clone(),
            values: self.values(d),
        })
    }

    /// The varied values as the numbers of an axis.
    fn along(&self, d: &Described) -> (Quantity, Vec<f64>) {
        let values = self.values(d);
        match d.row.kind {
            RowKind::Angle => {
                let turned = values.iter().map(|v| v.to_radians());
                (Quantity::Angle, turned.collect())
            }
            RowKind::Length => (Quantity::Length, values),
            _ => (d.quantity.unwrap_or(Quantity::Real), values),
        }
    }

    fn along_head(&self, d: &Described, q: Quantity) -> String {
        let head = kangal_core::computation::Head {
            name: d.row.label.clone(),
            quantity: q.key().to_owned(),
        };
        head_text(&head, &self.format)
    }

    /// The table of the sweep.
    fn swept(&self, t: &Trial) -> Read {
        let Some(d) = self.varied() else {
            return Read::default();
        };
        let (q, along) = self.along(d);
        let results = &t.shown.results;
        let mut heads = vec![self.along_head(d, q)];
        heads.extend(results.iter().map(|r| head_text(&r.head, &self.format)));
        let row = |(at, values): (&f64, &Vec<f64>)| {
            let mut out = vec![self.format.result_number(q, *at)];
            out.extend(results.iter().enumerate().map(|(i, r)| {
                let own = values.get(i).filter(|v| v.is_finite());
                own.map_or_else(
                    || "-".to_owned(),
                    |v| self.format.result_number(r.head.quantity(), *v),
                )
            }));
            out
        };
        Read {
            heads,
            rows: along.iter().zip(&t.swept).map(row).collect(),
        }
    }

    fn swept_chart(&self, t: &Trial) -> Chart {
        let own = self.varied().zip(t.shown.results.get(self.charted));
        let Some((d, r)) = own else {
            return Chart::default();
        };
        let (q, along) = self.along(d);
        let to = r.head.quantity();
        let point = |(at, values): (&f64, &Vec<f64>)| {
            let v = values.get(self.charted).copied().unwrap_or(f64::NAN);
            [
                self.format.to_display(q, *at),
                self.format.to_display(to, v),
            ]
        };
        let axis = |title| Axis {
            title,
            logarithmic: false,
        };
        Chart {
            x: axis(self.along_head(d, q)),
            y: axis(head_text(&r.head, &self.format)),
            series: vec![Series {
                name: r.head.name.clone(),
                points: along.iter().zip(&t.swept).map(point).collect(),
            }],
        }
    }

    // ---- the rows -------------------------------------------------------------

    /// The rows above those of the plugin.
    pub fn push_first(&self, out: &mut Vec<Field>) {
        if self.kept.is_empty() || !self.in_part {
            return;
        }
        let at = self.kept.iter().position(|k| k.0 == self.id);
        out.push(row(
            KEPT,
            FieldValue::List {
                rows: self.kept.len() + 1,
                selected: Some(at.map_or(0, |i| i + 1)),
            },
        ));
        if self.id != 0 {
            out.push(row(FORGET, FieldValue::Button { enabled: true }));
        }
    }

    /// The rows below them; `t`: the outcome of the script with the values of
    /// now, when it got to its end.
    pub fn push_last(&self, there: &[bool], t: Option<&Trial>, out: &mut Vec<Field>) {
        // One that is hidden by a choice waits until it is there again.
        let vary = self.vary.filter(|&i| there[i]);
        if let Some(t) = t {
            self.push_shown(t, vary.is_some(), out);
        }
        if !self.of.what.computes {
            return;
        }
        self.push_sweep(there, vary, t, out);
        if self.in_part {
            out.push(row(KEEP, FieldValue::Bool(self.keep)));
            if self.keep {
                out.push(row(NAME, FieldValue::Edit));
                out.push(row(AS_PARAMETERS, FieldValue::Bool(self.as_parameters)));
            }
        }
    }

    fn push_shown(&self, t: &Trial, varies: bool, out: &mut Vec<Field>) {
        if t.is_cut && self.of.what.computes {
            out.push(row(CUT, FieldValue::Info("plugin_cut")));
        }
        let list = |rows: usize, selected| FieldValue::List { rows, selected };
        let s = &t.shown;
        if !s.results.is_empty() {
            let chosen = varies.then_some(self.charted);
            out.push(row(RESULTS, list(s.results.len(), chosen)));
        }
        for (own, [name, key]) in s.tables.iter().zip(TABLES) {
            out.push(row(name, FieldValue::Text));
            out.push(row(key, list(own.rows.len(), None)));
        }
        for (_, [name, key]) in s.charts.iter().zip(CHARTS) {
            out.push(row(name, FieldValue::Text));
            out.push(row(key, FieldValue::Chart));
        }
        if !s.is_empty() {
            out.push(row(SAVE, FieldValue::Button { enabled: true }));
        }
    }

    fn push_sweep(
        &self,
        there: &[bool],
        vary: Option<usize>,
        t: Option<&Trial>,
        out: &mut Vec<Field>,
    ) {
        let gives = t.is_some_and(|t| !t.shown.results.is_empty());
        let numbers = self.numbers(there);
        if numbers.is_empty() || !gives && vary.is_none() {
            return;
        }
        let own = vary.and_then(|v| numbers.iter().position(|i| *i == v));
        let keys = numbers.iter().map(|&i| self.of.rows[i].key);
        out.push(row(
            VARY,
            FieldValue::Choice {
                options: options(std::iter::once(NOTHING).chain(keys).collect()),
                selected: own.map_or(0, |i| i + 1),
            },
        ));
        let Some(d) = vary.map(|i| &self.of.rows[i]) else {
            return;
        };
        out.push(row(FROM, d.number_field(self.from)));
        out.push(row(TO, d.number_field(self.to)));
        let (min, max) = (2, MOST);
        let value = self.count;
        out.push(row(COUNT, FieldValue::Integer { value, min, max }));
        let swept = t.map_or(0, |t| t.swept.len());
        if swept > 0 {
            let selected = None;
            out.push(row(
                SWEPT,
                FieldValue::List {
                    rows: swept,
                    selected,
                },
            ));
            out.push(row(SWEPT_CHART, FieldValue::Chart));
        }
    }

    /// Takes the value of one of these rows; false: it is none of them.
    pub fn set(&mut self, key: &str, value: &FieldValue, held: &[Held]) -> bool {
        match (key, value) {
            (KEEP, FieldValue::Bool(on)) => self.keep = *on,
            (AS_PARAMETERS, FieldValue::Bool(on)) => self.as_parameters = *on,
            (VARY, FieldValue::Choice { options, selected }) => {
                // By its key: the options follow the other rows.
                let key = options.get(*selected);
                let at = self.of.rows.iter().position(|d| Some(&d.key) == key);
                self.start_sweep(at, held);
            }
            (FROM, value) => self.from = number_of(value).unwrap_or(self.from),
            (TO, value) => self.to = number_of(value).unwrap_or(self.to),
            (COUNT, FieldValue::Integer { value, .. }) => self.count = (*value).clamp(2, MOST),
            _ => return false,
        }
        true
    }

    /// Takes the name; false: `key` is another row.
    pub fn set_text(&mut self, key: &str, text: &str) -> bool {
        if key == NAME {
            text.trim().clone_into(&mut self.name);
        }
        key == NAME
    }

    pub fn quantity(&self, key: &str) -> Option<Quantity> {
        match key {
            FROM | TO => self.varied()?.quantity,
            _ => None,
        }
    }

    pub fn list(&self, key: &str, lang: Lang, t: Option<&Trial>) -> Vec<ListRow> {
        let rows: Vec<Vec<String>> = match (key, t) {
            (KEPT, _) => {
                let new = tr(lang, "plugin_kept_new").to_owned();
                let names = self.kept.iter().map(|k| k.1.clone());
                std::iter::once(new).chain(names).map(|n| vec![n]).collect()
            }
            (RESULTS, Some(t)) => {
                let all = t.shown.results.iter();
                all.map(|r| vec![r.head.name.clone(), value_text(r, &self.format)])
                    .collect()
            }
            (SWEPT, Some(t)) => self.swept(t).rows,
            (key, Some(t)) => self.table(key, &t.shown).rows,
            _ => Vec::new(),
        };
        let text = |cells: Vec<String>| ListRow::plain(cells.join("\t"));
        rows.into_iter().map(text).collect()
    }

    pub fn columns(&self, key: &str, lang: Lang, t: Option<&Trial>) -> Vec<String> {
        match (key, t) {
            (RESULTS, Some(_)) => ["plugin_col_result", "plugin_col_value"]
                .map(|k| tr(lang, k).to_owned())
                .to_vec(),
            (SWEPT, Some(t)) => self.swept(t).heads,
            (KEPT, _) | (_, None) => Vec::new(),
            (key, Some(t)) => self.table(key, &t.shown).heads,
        }
    }

    fn table(&self, key: &str, s: &Shown) -> Read {
        let at = TABLES.iter().position(|k| k[1] == key);
        let own = at.and_then(|i| s.tables.get(i));
        own.map_or_else(Read::default, |t| table(t, &self.format))
    }

    pub fn chart(&self, key: &str, t: Option<&Trial>) -> Chart {
        let Some(t) = t else {
            return Chart::default();
        };
        if key == SWEPT_CHART {
            return self.swept_chart(t);
        }
        let at = CHARTS.iter().position(|k| k[1] == key);
        let own = at.and_then(|i| t.shown.charts.get(i));
        own.map_or_else(Chart::default, |c| chart(c, &self.format))
    }

    /// The text of one of these rows.
    pub fn text(&self, key: &str, t: Option<&Trial>) -> Option<String> {
        if key == NAME {
            return Some(self.name.clone());
        }
        let shown = &t?.shown;
        let at = |all: &[[&str; 2]]| all.iter().position(|k| k[0] == key);
        if let Some(own) = at(&TABLES).and_then(|i| shown.tables.get(i)) {
            return Some(own.name.clone());
        }
        let own = at(&CHARTS).and_then(|i| shown.charts.get(i));
        own.map(|c| c.name.clone())
    }

    /// All that is shown as a file for a spreadsheet.
    pub fn save(&self, t: &Trial) -> FileRequest {
        let mut text = csv(&t.shown, &self.format);
        if self.vary.is_some() && !t.swept.is_empty() {
            let c = self.swept_as_shown(t);
            text += "\r\n";
            text += &csv(&c, &self.format);
        }
        let name = match self.name.as_str() {
            "" => &self.of.what.id,
            name => name,
        };
        FileRequest::Export {
            name: name.replace(['/', '\\', ':'], "_"),
            extension: "csv",
            bytes: text.into_bytes(),
        }
    }

    /// The sweep as a table of numbers.
    fn swept_as_shown(&self, t: &Trial) -> Shown {
        use kangal_core::computation::{Head, ShownCell, ShownTable};
        let Some(d) = self.varied() else {
            return Shown::default();
        };
        let (q, along) = self.along(d);
        let mut heads = vec![Head {
            name: d.row.label.clone(),
            quantity: q.key().to_owned(),
        }];
        heads.extend(t.shown.results.iter().map(|r| r.head.clone()));
        let columns = heads.len() - 1;
        let row = |(at, values): (&f64, &Vec<f64>)| {
            let cell = |i: usize| match values.get(i).filter(|v| v.is_finite()) {
                Some(v) => ShownCell::Number(*v),
                None => ShownCell::Text(String::new()),
            };
            let mut out = vec![ShownCell::Number(*at)];
            out.extend((0..columns).map(cell));
            out
        };
        Shown {
            tables: vec![ShownTable {
                name: d.row.label.clone(),
                rows: along.iter().zip(&t.swept).map(row).collect(),
                heads,
            }],
            ..Shown::default()
        }
    }

    // ---- keeping --------------------------------------------------------------

    /// What becomes of the computation after OK.
    pub fn keeps(&self) -> Option<Keeps> {
        let wanted = self.of.what.computes && self.in_part && self.keep;
        wanted.then(|| Keeps::Put {
            id: self.id,
            name: self.name.clone(),
            as_parameters: self.as_parameters,
        })
    }

    pub fn forgets(&self) -> Option<Keeps> {
        (self.id != 0).then_some(Keeps::Forget(self.id))
    }

    /// Why OK cannot keep it.
    pub fn refusal(&self) -> Option<&'static str> {
        let no_name = self.keeps().is_some() && self.name.is_empty();
        no_name.then_some("err_plugin_name")
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}
