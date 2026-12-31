// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ply Book: every ply of a layup laid as a cloth: how far it shears, how
//! much of it is needed, its flat pattern. The table is saved for a
//! spreadsheet, the patterns for the cutter, all of it as sheets to print.

use super::{book_sheets, chosen, contours, feature, patterns};
use crate::body::{Body, Failure};
use crate::command::{
    Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Overlay, Pick, Request, RowSign,
    SelFilter, SelItem,
};
use crate::doc::{FeatureId, Reference};
use crate::i18n::{tr, Lang};
use crate::layup::{after, book_after, After, BookRow, Cut, Laid, Layup};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_layup::Cloth;
use std::sync::Arc;

const LAYUP: &str = "f_cmp_layup";
const START: &str = "f_cmp_start";
const MESH: &str = "f_cmp_mesh";
const TABLE: &str = "f_cmp_book";
const CLOTHS: &str = "f_cmp_cloths";
const HEAPS: &str = "f_cmp_heaps";
const BEYOND: &str = "f_cmp_beyond";
const SAID: &str = "f_cmp_book_said";
const NOTE: &str = "f_cmp_note";
const SAVE: &str = "f_cmp_save";
const PATTERNS: &str = "f_cmp_patterns";
const SHEETS: &str = "f_cmp_sheets";
const CONTOURS: &str = "f_cmp_contours";
const LATER: &str = "f_cmp_later";

/// What the rows were computed from.
struct Asked {
    data: Layup,
    plies: Vec<kangal_layup::zones::LaidPly>,
    start: DVec3,
    mesh: f64,
    /// The part as later features leave it.
    finished: Option<Arc<Body>>,
}

impl Asked {
    fn is_same(&self, other: &Asked) -> bool {
        let body = match (&self.finished, &other.finished) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let own = (&self.data, &self.plies, self.start, self.mesh);
        body && own == (&other.data, &other.plies, other.start, other.mesh)
    }
}

#[derive(Default)]
pub struct PlyBook {
    layup: Option<FeatureId>,
    start: Option<Reference>,
    start_pick: Option<Pick>,
    /// 0 until a layup is there.
    mesh: f64,
    picks_start: bool,
    row: Option<usize>,
    asked: Option<Asked>,
    rows: Vec<BookRow>,
    /// What the plies are cut from, when that is more than one roll, and the
    /// one that is saved: none is all of them.
    cloths: Vec<String>,
    cloth: Option<usize>,
    /// Places where three overlaps or more lie on each other.
    heaps: Vec<DVec3>,
    /// What cut the plies after they were laid.
    after: Option<After>,
    /// The patterns are larger than the plies.
    beyond: bool,
    table: Table,
    /// Cloth and mass of all plies together.
    said: String,
    /// The cloth of the ply of the chosen row.
    drawn: Overlay,
    failed: Option<Failure>,
    /// Why the last button saved nothing, shown until the plies change.
    held: Option<Failure>,
    name: String,
    lang: Lang,
}

/// The threads of a ply coloured by their shear: even, marked, too far.
fn threads(cloth: &Cloth, [marked, most]: [f64; 2]) -> Overlay {
    let colour = |shear: f64| match shear.abs() {
        s if s > most => [214, 39, 40],
        s if s > marked => [230, 159, 0],
        _ => [0, 130, 90],
    };
    let cells: Vec<_> = cloth.pieces.iter().flat_map(|p| p.net.cells()).collect();
    let sides = cells.iter().flat_map(|c| {
        let [a, b, _, d] = c.corners.map(|s| s.point);
        [([a, b], colour(c.shear)), ([a, d], colour(c.shear))]
    });
    Overlay {
        coloured: sides.collect(),
        points: cloth.pieces.iter().map(|p| p.net.seed()).collect(),
        ..Overlay::default()
    }
}

/// A sum in the money the prices are typed in.
fn money(v: f64) -> String {
    format!("{v:.2}")
}

impl PlyBook {
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.name.clone_from(&cx.doc.state.name);
        let pick = |r| crate::transformation::pick_of(cx, r);
        self.start_pick = self.start.as_ref().map(pick);
        self.failed = None;
        if let Err(e) = self.compute(cx) {
            (self.asked, self.failed) = (None, Some(e));
            self.held = None;
            self.rows.clear();
            self.drawn = Overlay::default();
        }
        if self.failed.is_none() {
            self.failed.clone_from(&self.held);
        }
        self.row = self.row.filter(|r| *r < self.rows.len());
        let f = cx.options.reading_format();
        self.table = self.tabled(&f);
        self.said = self.sum(&f);
    }

    fn compute(&mut self, cx: &Cx) -> Result<(), Failure> {
        let Some((id, def)) = self.layup.and_then(|id| Some((id, chosen::layup(cx, id)?))) else {
            (self.asked, self.held) = (None, None);
            self.rows.clear();
            self.drawn = Overlay::default();
            return Ok(());
        };
        let laid = chosen::laid(cx, id)?;
        let start = chosen::point(cx, &laid, self.start.as_ref())?;
        if self.mesh == 0.0 {
            self.mesh = laid.mesh();
        }
        self.after = after(&cx.doc, &cx.build, id, def.makes_plies());
        let asked = Asked {
            finished: self.after.as_ref().map(|a| a.body.clone()),
            data: def.clone(),
            plies: laid.plies.clone(),
            start,
            mesh: self.mesh,
        };
        if !self.asked.as_ref().is_some_and(|a| a.is_same(&asked)) {
            self.held = None;
            self.rows = book_after(&laid, start, self.mesh, self.after.as_ref());
            self.heaps = laid.heaps();
            let more = laid.allowance;
            self.beyond = more.border > 0.0 || more.joint > 0.0;
            self.rolls();
            self.asked = Some(asked);
        }
        self.drawn = self.cloth(&laid, start);
        self.drawn.points.extend(&self.heaps);
        for at in &self.heaps {
            let word = tr(self.lang, "cmp_heap").to_owned();
            self.drawn.labels.push((*at, word));
        }
        Ok(())
    }

    /// The materials of the plies, each once, in the order they are laid.
    fn rolls(&mut self) {
        let chosen = self.cloth.and_then(|c| self.cloths.get(c).cloned());
        self.cloths.clear();
        for r in &self.rows {
            if !self.cloths.contains(&r.material) {
                self.cloths.push(r.material.clone());
            }
        }
        if self.cloths.len() < 2 {
            self.cloths.clear();
        }
        self.cloth = chosen.and_then(|m| self.cloths.iter().position(|c| *c == m));
    }

    /// What is laid from each roll.
    fn cloth_table(&self) -> Table {
        let word = |key| tr(self.lang, key).to_owned();
        let row = |m: &String| {
            let count = self.rows.iter().filter(|r| r.material == *m).count();
            vec![Cell::text(m), Cell::text(count.to_string())]
        };
        Table {
            heads: ["cmp_col_material", "cmp_col_patterns"].map(word).to_vec(),
            rows: self.cloths.iter().map(row).collect(),
        }
    }

    fn cloth(&self, laid: &Laid, start: DVec3) -> Overlay {
        let chosen = self.row.and_then(|r| Some(self.rows.get(r)?.ply));
        let cloth = chosen.and_then(|n| Some((n, laid.drape(n, start, self.mesh).ok()?)));
        cloth.map_or_else(Overlay::default, |(n, cloth)| {
            let material = laid.plies[n].layer.material;
            let mut out = threads(&cloth, laid.materials[material].shear_limits);
            let places = cloth.places().unwrap_or_default();
            if let Some(first) = places.first() {
                let word = tr(self.lang, "cmp_not_to_cut").to_owned();
                out.labels.push((*first, word));
            }
            out.points.extend(places);
            out
        })
    }

    fn tabled(&self, f: &NumberFormat) -> Table {
        let word = |key| tr(self.lang, key);
        let mut heads = vec![
            word("cmp_col_ply").to_owned(),
            word("cmp_col_material").to_owned(),
            word("cmp_col_angle").to_owned(),
            head(word("cmp_col_cloth"), f, Q::Area),
            head(word("cmp_col_mass"), f, Q::Mass),
            head(word("cmp_col_size"), f, Q::Length),
            word("cmp_col_shear").to_owned(),
        ];
        let priced = self.is_priced();
        if priced {
            heads.push(word("cmp_col_cost").to_owned());
        }
        heads.push(word("cmp_col_remark").to_owned());
        // What is left of each at the end, once something was cut.
        if self.after.is_some() {
            heads.push(head(word("cmp_col_cloth_left"), f, Q::Area));
            heads.push(head(word("cmp_col_mass_left"), f, Q::Mass));
        }
        let row = |r: &BookRow| {
            let mut out = vec![
                Cell::text(&r.name),
                Cell::text(&r.material),
                Cell::text(r.angle.to_string()),
            ];
            match &r.laid {
                Ok(cut) => {
                    let [low, high] = cut.pattern.bounds();
                    let size = high - low;
                    let size = [size.x, size.y].map(|v| f.result_number(Q::Length, v));
                    out.extend([
                        Cell::of(f, Q::Area, cut.area),
                        Cell::of(f, Q::Mass, cut.mass),
                        Cell::text(size.join(" x ")),
                        Cell::text(format!("{:.1}", cut.shear)),
                    ]);
                    if priced {
                        out.push(Cell::text(cut.cost.map_or_else(|| "-".to_owned(), money)));
                    }
                    out.push(Cell::text(self.remark(cut)));
                    if let Some(left) = &cut.left {
                        out.push(Cell::of(f, Q::Area, left.area));
                        out.push(Cell::of(f, Q::Mass, left.mass));
                    }
                }
                Err(e) => {
                    out.extend(std::iter::repeat_n(
                        Cell::text("-"),
                        4 + usize::from(priced),
                    ));
                    out.push(Cell::text(e.to_string()));
                }
            }
            out
        };
        Table {
            heads,
            rows: self.rows.iter().map(row).collect(),
        }
    }

    /// Nothing goes to the shop while a ply cannot be laid: which ones, why
    /// and what helps. The first of them is shown.
    fn release(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let why = |r: &BookRow| Some(format!("{}: {}", r.name, r.laid.as_ref().err()?));
        let words: Vec<String> = self.rows.iter().filter_map(why).collect();
        if words.is_empty() {
            return Ok(());
        }
        self.row = self.rows.iter().position(|r| r.laid.is_err());
        let key = "err_cmp_not_to_cut";
        self.held = Some(Failure {
            key,
            detail: Some(crate::body::Detail::raw(words.join("; "))),
        });
        self.read(cx);
        Err(key)
    }

    fn remark(&self, cut: &Cut) -> String {
        let shear = match (cut.over, cut.warned) {
            (true, _) => Some("cmp_sheared_too_far"),
            (_, true) => Some("cmp_sheared_far"),
            _ => None,
        };
        let wide = (cut.fits == Some(false)).then_some("cmp_too_wide");
        let words = shear.into_iter().chain(wide);
        let words: Vec<&str> = words.map(|k| tr(self.lang, k)).collect();
        words.join("; ")
    }

    /// All plies together.
    fn sum(&self, f: &NumberFormat) -> String {
        let cuts: Vec<&Cut> = (self.rows.iter())
            .filter_map(|r| r.laid.as_ref().ok())
            .collect();
        let area = cuts.iter().map(|c| c.area).sum();
        let mass: f64 = cuts.iter().map(|c| c.mass).sum();
        let mut out = vec![f.result(Q::Area, area), f.result(Q::Mass, mass)];
        if mass > 0.0 {
            let centre = cuts.iter().map(|c| c.centre * c.mass).sum::<DVec3>() / mass;
            let at = f.result_list(Q::Length, &centre.to_array());
            out.push(tr(self.lang, "cmp_centre").replacen("{}", &at, 1));
        }
        if self.is_priced() {
            let cost = money(cuts.iter().filter_map(|c| c.cost).sum());
            let some = cuts.iter().any(|c| c.cost.is_none());
            let key = match some {
                true => "cmp_cost_in_part",
                false => "cmp_cost",
            };
            out.push(tr(self.lang, key).replacen("{}", &cost, 1));
        }
        if self.after.is_some() {
            let left: Vec<_> = cuts.iter().filter_map(|c| c.left.as_ref()).collect();
            let area = left.iter().map(|l| l.area).sum();
            let mass = left.iter().map(|l| l.mass).sum();
            let words = [f.result(Q::Area, area), f.result(Q::Mass, mass)].join(", ");
            out.push(tr(self.lang, "cmp_left").replacen("{}", &words, 1));
        }
        out.join(", ")
    }

    /// Does any material have a price?
    fn is_priced(&self) -> bool {
        let priced = |r: &BookRow| r.laid.as_ref().is_ok_and(|c| c.cost.is_some());
        self.rows.iter().any(priced)
    }
}

impl Command for PlyBook {
    fn id(&self) -> &'static str {
        "cmp_ply_book"
    }

    fn prompt(&self) -> &'static str {
        match self.picks_start {
            true => "prompt_cmp_start",
            false => "prompt_cmp_layup",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.picks_start {
                true => SelFilter::RefPoint,
                false => SelFilter::TreeNode,
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.layup = chosen::first(cx);
        self.picks_start = self.layup.is_some();
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let slot = |filled, active| FieldValue::Slot { filled, active };
        let (rows, selected) = (self.rows.len(), self.row);
        let cut = rows > 0 && self.rows.iter().all(|r| r.laid.is_ok());
        let mut out = vec![
            row(
                LAYUP,
                slot(self.layup.map(Pick::Feature), !self.picks_start),
            ),
            row(START, slot(self.start_pick, self.picks_start)),
            row(MESH, FieldValue::Length(self.mesh)),
            row(TABLE, FieldValue::List { rows, selected }),
        ];
        if cut {
            out.push(row(SAID, FieldValue::Text));
        }
        if self.beyond && rows > 0 {
            out.push(row(BEYOND, FieldValue::Text));
        }
        if !self.heaps.is_empty() && rows > 0 {
            out.push(row(HEAPS, FieldValue::Text));
        }
        if self.after.is_some() && rows > 0 {
            out.push(row(LATER, FieldValue::Text));
        }
        if !self.cloths.is_empty() && rows > 0 {
            let (rows, selected) = (self.cloths.len(), self.cloth);
            out.push(row(CLOTHS, FieldValue::List { rows, selected }));
        }
        out.extend(feature::note_row(NOTE, self.failed.as_ref()));
        out.push(row(SAVE, FieldValue::Button { enabled: rows > 0 }));
        out.push(row(PATTERNS, FieldValue::Button { enabled: rows > 0 }));
        out.push(row(SHEETS, FieldValue::Button { enabled: rows > 0 }));
        out.push(row(CONTOURS, FieldValue::Button { enabled: rows > 0 }));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            CLOTHS => self.cloth_table().list(),
            _ => self.table.list(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            CLOTHS => self.cloth_table().heads,
            _ => self.table.heads.clone(),
        }
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        if key == CLOTHS {
            return None;
        }
        match &self.rows.get(row)?.laid {
            Ok(cut) if cut.over || cut.fits == Some(false) => Some(RowSign::Bad),
            Ok(cut) if cut.warned => Some(RowSign::Warning),
            Ok(_) => Some(RowSign::Good),
            Err(_) => Some(RowSign::Bad),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            // A second click takes the choice back.
            CLOTHS => self.cloth = row.filter(|r| Some(*r) != self.cloth),
            _ => self.row = row,
        }
        self.read(cx);
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            SAID => self.said.clone(),
            BEYOND => tr(lang, "cmp_beyond").to_owned(),
            LATER => {
                let names = self.after.as_ref().map(|a| a.names.join(", "));
                tr(lang, "cmp_later").replacen("{}", &names.unwrap_or_default(), 1)
            }
            // No row, so no words: a reader over MCP asks without looking first.
            HEAPS if self.heaps.is_empty() => String::new(),
            HEAPS => tr(lang, "cmp_heaps").replacen("{}", &self.heaps.len().to_string(), 1),
            _ => feature::note_text(key, NOTE, self.failed.as_ref(), lang),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        match key {
            CLOTHS => tr(lang, "f_cmp_cloths_help").to_owned(),
            _ => String::new(),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (LAYUP, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.layup = None;
                }
                self.picks_start = !active;
            }
            (START, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.start = None;
                }
                self.picks_start = active;
            }
            (MESH, FieldValue::Length(v)) if v > 0.0 => self.mesh = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.picks_start {
            self.start = crate::transformation::reference_of(item);
        } else if let Some(id) = chosen::picked(cx, item) {
            (self.layup, self.mesh, self.picks_start) = (Some(id), 0.0, true);
        }
        self.read(cx);
        Flow::Continue
    }

    fn overlay(&self) -> Overlay {
        self.drawn.clone()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            SAVE => {
                self.release(cx)?;
                let name = format!("{} plies", self.name);
                cx.file_request = Some(self.table.save(&name));
            }
            SHEETS => {
                self.release(cx)?;
                let id = self.layup.ok_or("err_cmp_no_layup")?;
                let laid = chosen::laid(cx, id).map_err(|e| e.key)?;
                let words = book_sheets::Words {
                    part: self.name.clone(),
                    scale: tr(self.lang, "cmp_scale").to_owned(),
                    page: tr(self.lang, "cmp_page").to_owned(),
                };
                let sheets = book_sheets::sheets(&laid, &self.rows, &self.table, &words);
                let sheets = sheets.ok_or("err_cmp_no_pattern")?;
                let name = format!("{} ply book", self.name);
                cx.file_request = Some(FileRequest::Export {
                    extension: "pdf",
                    bytes: crate::export::pdf::write(&sheets, &name),
                    name,
                });
            }
            CONTOURS => {
                self.release(cx)?;
                let id = self.layup.ok_or("err_cmp_no_layup")?;
                let laid = chosen::laid(cx, id).map_err(|e| e.key)?;
                cx.file_request = Some(FileRequest::Export {
                    name: format!("{} contours", self.name),
                    extension: "csv",
                    bytes: contours::csv(&laid, &self.rows).into_bytes(),
                });
            }
            PATTERNS => {
                self.release(cx)?;
                let cloth = self.cloth.and_then(|c| self.cloths.get(c));
                let sheet = patterns::drawing(&self.rows, cloth.map(String::as_str));
                let sheet = sheet.ok_or("err_cmp_no_pattern")?;
                let of = cloth.map_or_else(String::new, |c| format!(" {c}"));
                cx.file_request = Some(FileRequest::Export {
                    name: format!("{} patterns{of}", self.name),
                    extension: "dxf",
                    bytes: crate::export::dxf::write(&sheet).into_bytes(),
                });
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
