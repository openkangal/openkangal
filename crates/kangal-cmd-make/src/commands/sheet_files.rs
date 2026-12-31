// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files for the Cutter: every sheet metal piece of the product or part in
//! front as a file, with how many of it, and a list (docs/design/
//! sheet-order.md). How they looked is kept, to tell what changed since.

use super::{kept_rows, words};
use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::export::dxf::cut::{is_name, Class};
use crate::i18n::{tr, Lang};
use crate::sheet_metal::{FoldLines, Lay};
use crate::sheet_order::{beside, Order, Outcome, Piece, Since, COMMANDS};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use std::collections::BTreeSet;

const PIECES: &str = "f_sho_pieces";
const CHANGED: &str = "f_sho_changed";
const ONLY: &str = "f_sho_only";
const LEFT: &str = "f_sho_left";
const BESIDE: &str = "f_sho_beside";
const PRODUCTS: &str = "f_sho_products";
const LAY: &str = "f_sho_lay";
const LAYS: &[&str] = &["sho_as_drawn", "sho_long_side", "sho_least_box"];
const FOLDS: &str = "f_sho_folds";
const FOLDED: &[&str] = &["sho_whole", "sho_ends", "sho_none"];
const END: &str = "f_sho_end";
const NOTES: &str = "f_sho_notes";
const TEXT: &str = "f_sho_text";
const HEIGHT: &str = "f_sho_height";
const NAME: &str = "f_sho_name";
const PACKED: &str = "f_sho_packed";
const TURNED: &str = "f_sho_turned";
const INCHES: &str = "f_sho_inches";
/// As [`Class::ALL`].
const LAYERS: [&str; 7] = [
    "f_sho_layer_outer",
    "f_sho_layer_inner",
    "f_sho_layer_up",
    "f_sho_layer_down",
    "f_sho_layer_text",
    "f_sho_layer_mark",
    "f_sho_layer_stamp",
];
const SAID: &str = "f_sho_said";
const WRITE: &str = "f_sho_write";
const RESULT: &str = "f_sho_result";
/// Kept for the next order.
const KEPT: &[&str] = &[
    LAY, FOLDS, END, NOTES, TEXT, HEIGHT, NAME, PACKED, INCHES, LAYERS[0], LAYERS[1], LAYERS[2],
    LAYERS[3], LAYERS[4], LAYERS[5], LAYERS[6],
];
const MOST: i64 = 100_000;

pub struct SheetFiles {
    /// Of a product, or of a part?
    product: bool,
    pieces: Vec<Piece>,
    left_out: Vec<(String, &'static str)>,
    /// Places in `pieces` that are not to be written.
    without: BTreeSet<usize>,
    /// The thicknesses and materials there are; the one chosen, 0: all.
    kinds: Vec<(f64, String)>,
    only: usize,
    order: Order,
    result: Option<Vec<Outcome>>,
    reading: NumberFormat,
    lang: Lang,
}

impl SheetFiles {
    pub fn new(product: bool) -> SheetFiles {
        SheetFiles {
            product,
            pieces: Vec::new(),
            left_out: Vec::new(),
            without: BTreeSet::new(),
            kinds: Vec::new(),
            only: 0,
            order: Order::default(),
            result: None,
            reading: NumberFormat::default(),
            lang: Lang::default(),
        }
    }

    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn of_kind(&self, p: &Piece) -> bool {
        let kind = self.only.checked_sub(1).and_then(|k| self.kinds.get(k));
        kind.is_none_or(|(t, m)| (p.thickness - t).abs() < 1e-6 && p.material == *m)
    }

    fn chosen(&self) -> Vec<usize> {
        let all = self.pieces.iter().enumerate();
        all.filter(|(i, p)| !self.without.contains(i) && self.of_kind(p))
            .map(|(i, _)| i)
            .collect()
    }

    /// The pieces the cutter does not finish or must not only cut, and why.
    fn beside(&self) -> Vec<String> {
        let of = |p: &Piece| {
            let what = beside(&p.forms, self.order.cut.turned, self.lang);
            (!what.is_empty()).then(|| format!("{}: {}", p.name, what.join("; ")))
        };
        self.pieces.iter().filter_map(of).collect()
    }

    fn table(&self) -> Table {
        let f = &self.reading;
        let chosen = self.chosen();
        let row = |(i, p): (usize, &Piece)| {
            let sign = match chosen.contains(&i) {
                true => "sho_in",
                false => "sho_out",
            };
            vec![
                Cell::text(self.word(sign)),
                Cell::text(p.name.clone()),
                Cell::text((p.count * self.order.products).to_string()),
                Cell::of(f, Q::Length, p.thickness),
                Cell::text(p.material.clone()),
                Cell::of(f, Q::Length, p.size[0]),
                Cell::of(f, Q::Length, p.size[1]),
                Cell::text(self.word(match p.since {
                    Since::New => "sho_new",
                    Since::Changed => "sho_changed",
                    Since::Same => "sho_same",
                })),
            ]
        };
        Table {
            heads: vec![
                String::new(),
                self.word("nest_col_body"),
                self.word("nest_col_count"),
                head(&self.word("nest_col_thickness"), f, Q::Length),
                self.word("nest_col_material"),
                head(&self.word("sho_col_length"), f, Q::Length),
                head(&self.word("sho_col_width"), f, Q::Length),
                self.word("sho_col_since"),
            ],
            rows: self.pieces.iter().enumerate().map(row).collect(),
        }
    }

    fn said(&self) -> String {
        let chosen = self.chosen();
        let of = |i: &usize| {
            (
                &self.pieces[*i],
                self.pieces[*i].count * self.order.products,
            )
        };
        let count: usize = chosen.iter().map(|i| of(i).1).sum();
        let area: f64 = chosen.iter().map(|i| of(i).0.area * of(i).1 as f64).sum();
        words::filled(
            &self.word("sho_said"),
            &[
                chosen.len().to_string(),
                count.to_string(),
                self.reading.result(Q::Area, area),
            ],
        )
    }
}

impl Command for SheetFiles {
    fn id(&self) -> &'static str {
        COMMANDS[usize::from(!self.product)]
    }

    fn prompt(&self) -> &'static str {
        "prompt_sheet_files"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::recall(cx, self, KEPT);
        self.sync(cx);
        self.result = None;
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.reading = cx.options.reading_format();
        let out = &mut cx.sheet_order;
        self.pieces.clone_from(&out.pieces);
        self.left_out.clone_from(&out.left_out);
        self.kinds.clear();
        for p in &self.pieces {
            let same = |k: &(f64, String)| (k.0 - p.thickness).abs() < 1e-6 && k.1 == p.material;
            if !self.kinds.iter().any(same) {
                self.kinds.push((p.thickness, p.material.clone()));
            }
        }
        self.kinds
            .sort_by(|a, b| a.1.cmp(&b.1).then(a.0.total_cmp(&b.0)));
        if let Some(result) = out.result.take() {
            self.result = Some(result);
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let list = |rows, selected| FieldValue::List { rows, selected };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let cut = &self.order.cut;
        let place = |found: Option<usize>| found.unwrap_or(0);
        let mut out = vec![row(PIECES, list(self.pieces.len(), None))];
        if self.pieces.iter().any(|p| p.since == Since::Same) {
            out.push(row(CHANGED, FieldValue::Button { enabled: true }));
        }
        if self.kinds.len() > 1 {
            out.push(row(ONLY, list(self.kinds.len() + 1, Some(self.only))));
        }
        if !self.left_out.is_empty() {
            out.push(row(LEFT, list(self.left_out.len(), None)));
        }
        let beside = self.beside().len();
        if beside > 0 {
            out.push(row(BESIDE, list(beside, None)));
        }
        if self.product {
            let value = self.order.products as i64;
            let (min, max) = (1, MOST);
            out.push(row(PRODUCTS, FieldValue::Integer { value, min, max }));
        }
        let folds = place(FoldLines::ALL.iter().position(|f| *f == cut.folds));
        out.push(row(FOLDS, choice(FOLDED, folds)));
        if cut.folds == FoldLines::Ends {
            out.push(row(END, FieldValue::Length(cut.end)));
        }
        out.push(row(TEXT, FieldValue::Edit));
        if !cut.text.is_empty() {
            out.push(row(HEIGHT, FieldValue::Length(cut.height)));
        }
        out.push(row(NAME, FieldValue::Edit));
        out.push(row(PACKED, FieldValue::Bool(self.order.packed)));
        out.push(row(SAID, FieldValue::Text));
        let enabled = !self.chosen().is_empty();
        out.push(row(WRITE, FieldValue::Button { enabled }));
        if let Some(rows) = &self.result {
            out.push(row(RESULT, list(rows.len(), None)));
        }
        out.push(more_heading());
        let lay = place(Lay::ALL.iter().position(|l| *l == cut.lay));
        out.push(row(LAY, choice(LAYS, lay)));
        out.push(row(NOTES, FieldValue::Bool(cut.notes)));
        out.push(row(TURNED, FieldValue::Bool(cut.turned)));
        out.push(row(INCHES, FieldValue::Bool(self.order.inches)));
        out.extend(LAYERS.map(|key| row(key, FieldValue::Edit)));
        out
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let row = |text: String| ListRow {
            key: "",
            items: Vec::new(),
            text: Some(text),
        };
        match key {
            PIECES => self.table().list(),
            ONLY => {
                let kind = |(t, m): &(f64, String)| {
                    let thick = self.reading.result(Q::Length, *t);
                    row(format!("{thick} {m}").trim_end().to_owned())
                };
                let all = std::iter::once(row(self.word("sho_all")));
                all.chain(self.kinds.iter().map(kind)).collect()
            }
            LEFT => {
                let one = |(name, why): &(String, &'static str)| {
                    row(format!("{name}: {}", self.word(why)))
                };
                self.left_out.iter().map(one).collect()
            }
            BESIDE => self.beside().into_iter().map(row).collect(),
            RESULT => {
                let one = |r: &Outcome| {
                    let name = r.piece.and_then(|i| self.pieces.get(i));
                    let name = name.map_or("", |p| p.name.as_str());
                    row([name, &r.file, &r.note].join("\t"))
                };
                self.result.iter().flatten().map(one).collect()
            }
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            PIECES => self.table().heads,
            RESULT => ["nest_col_body", "sho_col_file", "sho_col_note"]
                .map(|k| self.word(k))
                .to_vec(),
            _ => Vec::new(),
        }
    }

    /// A click takes a piece out or in again.
    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (PIECES, Some(i)) if i < self.pieces.len() => {
                if !self.without.remove(&i) {
                    self.without.insert(i);
                }
            }
            (ONLY, Some(i)) if i <= self.kinds.len() => self.only = i,
            _ => {}
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let cut = &mut self.order.cut;
        match (key, value) {
            (PRODUCTS, FieldValue::Integer { value, .. }) => {
                self.order.products = value.clamp(1, MOST) as usize;
            }
            (LAY, FieldValue::Choice { selected, .. }) if selected < LAYS.len() => {
                cut.lay = Lay::ALL[selected];
            }
            (FOLDS, FieldValue::Choice { selected, .. }) if selected < FOLDED.len() => {
                cut.folds = FoldLines::ALL[selected];
            }
            (END, FieldValue::Length(v)) if v > 0.0 => cut.end = v,
            (HEIGHT, FieldValue::Length(v)) if v >= 2.0 => cut.height = v,
            (NOTES, FieldValue::Bool(on)) => cut.notes = on,
            (TURNED, FieldValue::Bool(on)) => cut.turned = on,
            (INCHES, FieldValue::Bool(on)) => self.order.inches = on,
            (PACKED, FieldValue::Bool(on)) => self.order.packed = on,
            _ => {}
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        if let Some(i) = LAYERS.iter().position(|k| *k == key) {
            return self.order.layers[i].clone();
        }
        match key {
            TEXT => self.order.cut.text.clone(),
            NAME => self.order.name.clone(),
            SAID => self.said(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        if let Some(i) = LAYERS.iter().position(|k| *k == key) {
            // An empty one is the usual one again.
            self.order.layers[i] = match text {
                "" => Class::ALL[i].name().to_owned(),
                text if is_name(text) => text.to_owned(),
                _ => return Err("err_sho_layer"),
            };
            return Ok(());
        }
        match key {
            TEXT => text.clone_into(&mut self.order.cut.text),
            NAME if text.is_empty() => self.order.name = Order::default().name,
            NAME => text.clone_into(&mut self.order.name),
            _ => {}
        }
        Ok(())
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            PIECES => "f_sho_pieces_help",
            BESIDE => "f_sho_beside_help",
            FOLDS => "f_sho_folds_help",
            TEXT | NAME => "f_sho_name_help",
            LAY => "f_sho_lay_help",
            k if LAYERS.contains(&k) => "f_sho_layer_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == CHANGED {
            let same = self.pieces.iter().enumerate();
            let same = same.filter(|(_, p)| p.since == Since::Same);
            self.without = same.map(|(i, _)| i).collect();
        }
        if key == WRITE {
            let pieces = self.chosen();
            if pieces.is_empty() {
                return Err("err_nest_none");
            }
            self.result = None;
            kept_rows::remember(cx, self, KEPT);
            cx.sheet_order.order = Some(Order {
                pieces,
                ..self.order.clone()
            });
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        Ok(Flow::Finish)
    }
}
