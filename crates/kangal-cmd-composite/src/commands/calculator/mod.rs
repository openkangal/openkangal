// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laminate Calculator: a laminate as it is written, under forces, moments and
//! a change of temperature. It needs no part.

mod results;

use super::core_sample::moduli;
use super::layup::materials;
use super::words;
use crate::command::{
    more_heading, Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Request, RowSign, Sheet,
};
use crate::i18n::{tr, Lang};
use crate::table::{text_row, Cell, Table};
use crate::units::NumberFormat;
use kangal_composite::failure::{Criterion, Verdict};
use kangal_composite::typical::typical;
use kangal_composite::{
    CompositeError, Laminate, Loads, NamedStack, PlyMaterial, Stack, Surroundings,
};

const LAMINATE: &str = "f_layup_laminate";
const SIZE: &str = "f_layup_size";
const MODULI: &str = "f_cmp_moduli";
const BENDING: &str = "f_cmp_bending";
const RULES: &str = "f_layup_rules";
/// Forces x y xy, moments x y xy.
const LOADS: [&str; 6] = [
    "f_cmp_nx",
    "f_cmp_ny",
    "f_cmp_nxy",
    "f_cmp_mx",
    "f_cmp_my",
    "f_cmp_mxy",
];
const WARMER: &str = "f_cmp_warmer";
const CRITERION: &str = "f_cmp_criterion";
const TABLE: &str = "f_cmp_reserves";
const NOTE: &str = "f_cmp_note";
const COURSE: &str = "f_cmp_course";
const WARP: &str = "f_cmp_warp";
const MODULI_AROUND: &str = "f_cmp_moduli_around";
const SHRUNK: &str = "f_cmp_shrunk";
const NOT_JUDGED: &str = "f_cmp_not_judged";
const EVERY: &str = "f_cmp_every";
const WIDE: &str = "f_cmp_box_wide";
const HIGH: &str = "f_cmp_box_high";
const BOX: &str = "f_cmp_box";
const LIBRARY: &str = "f_layup_library";
const TAKE: &str = "f_layup_take_library";
const VALUES: &str = "f_layup_values";
const SAVE: &str = "f_cmp_save";

const CRITERIA: &[&str] = &[
    "cmp_puck",
    "cmp_hashin",
    "cmp_tsai_wu",
    "cmp_tsai_hill",
    "cmp_largest_stress",
    "cmp_largest_strain",
    "cmp_larc03",
    "cmp_larc03_held",
];

fn criterion(n: usize) -> Criterion {
    match n {
        1 => Criterion::Hashin,
        2 => Criterion::TSAI_WU,
        3 => Criterion::TsaiHill,
        4 => Criterion::LargestStress,
        5 => Criterion::LargestStrain,
        6 => Criterion::Larc03 { held: false },
        7 => Criterion::Larc03 { held: true },
        _ => Criterion::Puck,
    }
}

pub struct Calculator {
    stack: Stack,
    materials: Vec<PlyMaterial>,
    loads: [f64; 6],
    warmer: f64,
    /// The resin has shrunk as it hardened.
    shrunk: bool,
    /// Stacks with names, of the layup the laminate comes from.
    named: Vec<NamedStack>,
    /// The sides of a box of the laminate, mm; 0: none is asked for.
    sides: [f64; 2],
    beam: String,
    /// What every criterion says.
    every: Table,
    criterion: usize,
    table: Table,
    reserves: Vec<f64>,
    /// Size, rules, moduli, moduli in bending.
    said: [String; 4],
    /// Of the loads to the end, and of the warp.
    ends: [String; 2],
    around: Chart,
    library: Vec<String>,
    /// The chosen row of the library.
    from: usize,
    failed: String,
    lang: Lang,
    format: NumberFormat,
}

impl Default for Calculator {
    fn default() -> Self {
        Calculator {
            stack: Stack::read("[45/-45/0/90]s", 0).unwrap_or_default(),
            materials: typical(),
            loads: [100.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            warmer: 0.0,
            shrunk: true,
            named: Vec::new(),
            sides: [0.0; 2],
            beam: String::new(),
            every: Table::default(),
            criterion: 0,
            table: Table::default(),
            reserves: Vec::new(),
            said: Default::default(),
            ends: Default::default(),
            around: Chart::default(),
            library: Vec::new(),
            from: 0,
            failed: String::new(),
            lang: Lang::default(),
            format: NumberFormat::default(),
        }
    }
}

impl Calculator {
    fn compute(&mut self, reading: &NumberFormat) -> Result<(), CompositeError> {
        let laminate = Laminate::new(&self.stack, &self.materials)?;
        let [size, rules] = words::both(&self.stack, &self.materials, reading, self.lang);
        let f = reading;
        let bending = laminate.bending_constants()?;
        let of = |v| f.result(crate::units::Quantity::Pressure, v);
        let bending = format!("Ex {}, Ey {}", of(bending.ex), of(bending.ey));
        self.said = [size, rules, moduli(&laminate, f), bending];
        let [x, y, xy, mx, my, mxy] = self.loads;
        let loads = Loads {
            forces: [x, y, xy],
            moments: [mx, my, mxy],
        };
        let around = Surroundings {
            warmer: self.warmer,
            shrunk: self.shrunk && self.has_shrink(),
            ..Surroundings::default()
        };
        let criterion = criterion(self.criterion);
        self.around = results::moduli_around(&self.stack, &self.materials, f, self.lang);
        if self.sides.iter().all(|s| *s > 0.0) {
            self.beam = results::beam(&laminate, self.sides, self.lang);
        }
        self.ends[1] = results::warp(&laminate, &around, f, self.lang)?;
        self.every = results::every(&laminate.by_all(&loads, &around)?, self.lang);
        let verdict = laminate.reserves(&loads, &around, criterion)?;
        self.tabled(&laminate, &verdict);
        self.ends[0] = results::course(&laminate, &loads, &around, criterion, self.lang)?;
        Ok(())
    }

    /// Does a layer shrink as it hardens?
    fn has_shrink(&self) -> bool {
        let shrinks = |n: usize| {
            let own = self.materials.get(n);
            own.is_some_and(|m| m.lamina.shrink != [0.0; 2])
        };
        self.stack.layers.iter().any(|l| shrinks(l.material))
    }

    fn tabled(&mut self, laminate: &Laminate, verdict: &Verdict) {
        let heads = [
            "cmp_col_layer",
            "cmp_col_material",
            "cmp_col_angle",
            "cmp_col_reserve",
            "cmp_col_mode",
        ];
        self.table.heads = heads.map(|k| tr(self.lang, k).to_owned()).to_vec();
        // The top layer first.
        for own in verdict.layers.iter().rev() {
            let layer = &laminate.layers()[own.layer];
            let factor = own.reserve.factor;
            let (shown, mode) = match factor.is_finite() {
                true => (format!("{factor:.3}"), own.reserve.mode.to_string()),
                false => ("-".to_owned(), String::new()),
            };
            self.table.rows.push(vec![
                Cell::text((own.layer + 1).to_string()),
                Cell::text(&layer.material.name),
                Cell::text(layer.angle.to_string()),
                Cell::text(shown),
                Cell::text(mode),
            ]);
            self.reserves.push(factor);
        }
    }

    fn update(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.number_format();
        self.table = Table::default();
        self.reserves.clear();
        self.said = Default::default();
        self.ends = Default::default();
        self.beam = String::new();
        self.every = Table::default();
        self.around = Chart::default();
        self.library = materials::of_library(&cx.library);
        let failed = self.compute(&cx.options.reading_format()).err();
        self.failed = failed.map_or_else(String::new, |e| e.to_string());
    }
}

impl Command for Calculator {
    fn id(&self) -> &'static str {
        "cmp_calculator"
    }

    fn prompt(&self) -> &'static str {
        "prompt_cmp_calculator"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // The laminate of a layup that is selected, or the only one.
        if let Some(l) = super::chosen::first(cx).and_then(|id| super::chosen::layup(cx, id)) {
            if !l.plies.is_empty() {
                self.stack = l.stack();
                self.materials.clone_from(&l.materials);
                self.named.clone_from(&l.stacks);
            }
        }
        self.update(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.update(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![row(LAMINATE, FieldValue::Edit)];
        if !self.said[0].is_empty() {
            out.extend([SIZE, MODULI, BENDING, RULES].map(|k| row(k, FieldValue::Text)));
        }
        let loads = LOADS.iter().zip(self.loads);
        out.extend(loads.map(|(key, v)| row(key, FieldValue::Number(v))));
        out.push(row(WARMER, FieldValue::Number(self.warmer)));
        if self.has_shrink() {
            out.push(row(SHRUNK, FieldValue::Bool(self.shrunk)));
        }
        out.push(row(
            CRITERION,
            FieldValue::Choice {
                options: CRITERIA,
                selected: self.criterion,
            },
        ));
        let rows = self.table.rows.len();
        out.push(row(
            TABLE,
            FieldValue::List {
                rows,
                selected: None,
            },
        ));
        if rows > 0 {
            out.push(row(NOT_JUDGED, FieldValue::Text));
        }
        for (key, said) in [COURSE, WARP].into_iter().zip(&self.ends) {
            if !said.is_empty() {
                out.push(row(key, FieldValue::Text));
            }
        }
        if !self.failed.is_empty() {
            out.push(row(NOTE, FieldValue::Text));
        }
        out.push(row(SAVE, FieldValue::Button { enabled: rows > 0 }));
        out.push(more_heading());
        let others = self.every.rows.len();
        if others > 0 {
            let selected = None;
            out.push(row(
                EVERY,
                FieldValue::List {
                    rows: others,
                    selected,
                },
            ));
        }
        out.push(row(WIDE, FieldValue::Length(self.sides[0])));
        out.push(row(HIGH, FieldValue::Length(self.sides[1])));
        if !self.beam.is_empty() {
            out.push(row(BOX, FieldValue::Text));
        }
        if !self.around.series.is_empty() {
            out.push(row(MODULI_AROUND, FieldValue::Chart));
        }
        if !self.library.is_empty() {
            let (rows, selected) = (self.library.len(), Some(self.from));
            out.push(row(LIBRARY, FieldValue::List { rows, selected }));
            out.push(row(TAKE, FieldValue::Button { enabled: true }));
        }
        let rows = self.sheet(VALUES).rows.len();
        let selected = None;
        out.push(row(VALUES, FieldValue::Table { rows, selected }));
        out
    }

    fn chart(&self, _key: &str) -> Chart {
        self.around.clone()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == LIBRARY {
            self.from = row.unwrap_or(self.from);
        }
    }

    fn sheet(&self, _key: &str) -> Sheet {
        materials::sheet(&self.materials, &self.format, self.lang)
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        _key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        materials::set(&mut self.materials, cell, text, &self.format, self.lang)?;
        self.update(cx);
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            LIBRARY => self.library.iter().cloned().map(text_row).collect(),
            EVERY => self.every.list(),
            _ => self.table.list(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            LIBRARY => Vec::new(),
            EVERY => self.every.heads.clone(),
            _ => self.table.heads.clone(),
        }
    }

    /// A layer that fails under these loads, and the one that is next to it.
    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        if key != TABLE {
            return None;
        }
        let own = *self.reserves.get(row)?;
        let least = self.reserves.iter().copied().fold(f64::INFINITY, f64::min);
        if own < 1.0 {
            Some(RowSign::Bad)
        } else {
            (own.is_finite() && own == least).then_some(RowSign::Warning)
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            LAMINATE => self.stack.written(0),
            SIZE => self.said[0].clone(),
            RULES => self.said[1].clone(),
            MODULI => self.said[2].clone(),
            BENDING => self.said[3].clone(),
            COURSE => self.ends[0].clone(),
            WARP => self.ends[1].clone(),
            BOX => self.beam.clone(),
            NOT_JUDGED => tr(lang, "cmp_not_judged").to_owned(),
            NOTE => self.failed.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == LAMINATE {
            self.stack = Stack::read_with(text, 0, &self.named).map_err(|_| "err_cmp_written")?;
            self.update(cx);
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (WARMER, FieldValue::Number(v)) => self.warmer = v,
            (SHRUNK, FieldValue::Bool(v)) => self.shrunk = v,
            (WIDE, FieldValue::Length(v)) => self.sides[0] = v,
            (HIGH, FieldValue::Length(v)) => self.sides[1] = v,
            (CRITERION, FieldValue::Choice { selected, .. }) => self.criterion = selected,
            (_, FieldValue::Number(v)) => {
                if let Some(n) = LOADS.iter().position(|k| *k == key) {
                    self.loads[n] = v;
                }
            }
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == SAVE {
            cx.file_request = Some(self.table.save("laminate"));
        }
        if key == TAKE {
            let name = self.library.get(self.from).ok_or("err_cmp_material")?;
            materials::take(&mut self.materials, &cx.library, name)?;
            self.update(cx);
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
