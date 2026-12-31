// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nest on Sheets: the flat patterns of the part's sheet metal bodies laid
//! on stock sheets, as many of each as asked, with a cut file for each sheet
//! (docs/design/nesting.md).

use super::{kept_rows, subject, words};
use crate::build::Shape;
use crate::command::{
    more_heading, Axis, Cell as Typed, Chart, Command, Cx, Field, FieldValue, FileRequest, Flow,
    ListRow, Request, Series, Sheet, SheetRow,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::settings;
use crate::sheet_metal::{body_sheet, flat_drawing, sheet_bodies, FlatDrawing};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec2;
use kangal_kernel::draw2d;
use kangal_make::nest::{least, nest, Ask, Nest, Shape as Flat, Turns};
use kangal_make::Limit;

const PARTS: &str = "f_nest_parts";
const LENGTH: &str = "f_nest_length";
const WIDTH: &str = "f_nest_width";
const GAP: &str = "f_nest_gap";
const BORDER: &str = "f_nest_border";
const TURNS: &str = "f_nest_turns";
const OPENINGS: &str = "f_nest_openings";
const TRIES: &str = "f_nest_tries";
const SAID: &str = "f_nest_said";
const SHEETS: &str = "f_nest_sheets";
const PICTURE: &str = "f_nest_picture";
const BENDS: &str = "f_nest_bends";
const SAVE: &str = "f_nest_save";
const SHARE: &str = "f_nest_share";
/// Kept for the next part.
const KEPT: &[&str] = &[LENGTH, WIDTH, GAP, BORDER, TURNS, OPENINGS, TRIES, BENDS];

const TURNED: &[&str] = &["nest_as_drawn", "nest_half", "nest_quarter", "nest_eighth"];
/// The column of the count, and the most pieces and tries.
const COUNT: usize = 1;
const MOST: usize = 2000;
const TRIED: i64 = 500;

/// A sheet metal body laid flat.
struct Piece {
    body: FeatureId,
    name: String,
    material: String,
    thickness: f64,
    count: usize,
    flat: Flat,
    /// Its lower left corner in the coordinates of `flat`.
    corner: DVec2,
    /// With and without the bend lines, from that corner.
    drawn: [draw2d::Sheet; 2],
}

/// Pieces of one thickness and material share their sheets.
struct Job {
    /// The numbers of its pieces.
    pieces: Vec<usize>,
    made: Nest,
    /// The least distance of two parts, and of a part from the edge.
    least: [Option<f64>; 2],
}

pub struct Nesting {
    pieces: Vec<Piece>,
    /// Bodies that cannot be laid flat, by name.
    folded: Vec<String>,
    ask: Ask,
    turns: usize,
    bends: bool,
    jobs: Vec<Job>,
    chosen: usize,
    /// What the pieces and the jobs were made from.
    shapes: Vec<Shape>,
    seen: Option<(Ask, Vec<usize>)>,
    share_kept: bool,
    name: String,
    lang: Lang,
    reading: NumberFormat,
}

impl Default for Nesting {
    fn default() -> Self {
        Nesting {
            pieces: Vec::new(),
            folded: Vec::new(),
            ask: Ask {
                sheet: DVec2::new(2000.0, 1000.0),
                gap: 5.0,
                border: 10.0,
                turns: Turns::Quarter,
                openings: false,
                tries: 20,
            },
            turns: 2,
            bends: true,
            jobs: Vec::new(),
            chosen: 0,
            shapes: Vec::new(),
            seen: None,
            share_kept: false,
            name: String::new(),
            lang: Lang::default(),
            reading: NumberFormat::default(),
        }
    }
}

impl Nesting {
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.reading = cx.options.reading_format();
        self.name.clone_from(&cx.doc.state.name);
        let bodies = sheet_bodies(&cx.doc, &cx.build);
        let shapes: Vec<Shape> = (bodies.iter())
            .filter_map(|b| cx.build.shape(*b).cloned())
            .collect();
        let same = shapes.len() == self.shapes.len()
            && shapes
                .iter()
                .zip(&self.shapes)
                .all(|(a, b)| Shape::ptr_eq(a, b));
        if !same || self.pieces.len() + self.folded.len() != bodies.len() {
            self.take(cx, &bodies);
            self.shapes = shapes;
            self.seen = None;
        }
        self.lay();
    }

    /// Lays the bodies flat; what was asked of each stays.
    fn take(&mut self, cx: &Cx, bodies: &[FeatureId]) {
        let before: Vec<(FeatureId, usize)> =
            self.pieces.iter().map(|p| (p.body, p.count)).collect();
        self.pieces.clear();
        self.folded.clear();
        for &body in bodies {
            let feature = cx.doc.feature(body);
            let name = feature.map_or_else(String::new, |f| f.name.clone());
            let sheet = body_sheet(&cx.doc, &cx.build, body);
            let Some(flat) = sheet.and_then(|s| s.part.flat_pattern().ok()) else {
                self.folded.push(name);
                continue;
            };
            let outline = flat.region.outer.outline();
            let show = |bends| FlatDrawing {
                bends,
                notes: false,
                stamps: bends,
                marks: bends,
                turned: false,
            };
            self.pieces.push(Piece {
                body,
                name,
                material: subject::material(cx, body),
                thickness: flat.part.params.thickness,
                count: before.iter().find(|b| b.0 == body).map_or(1, |b| b.1),
                corner: outline.iter().fold(DVec2::INFINITY, |a, p| a.min(*p)),
                drawn: [false, true].map(|b| flat_drawing(&flat, show(b))),
                flat: Flat::of(&flat.region),
            });
        }
    }

    fn lay(&mut self) {
        self.ask.turns = Turns::ALL[self.turns];
        let now = (
            self.ask.clone(),
            self.pieces.iter().map(|p| p.count).collect::<Vec<_>>(),
        );
        if self.seen.as_ref() == Some(&now) {
            return;
        }
        let mut kinds: Vec<Vec<usize>> = Vec::new();
        for (i, p) in self.pieces.iter().enumerate().filter(|p| p.1.count > 0) {
            let same = |k: &&mut Vec<usize>| {
                let q = &self.pieces[k[0]];
                (q.thickness - p.thickness).abs() < 1e-6 && q.material == p.material
            };
            match kinds.iter_mut().find(same) {
                Some(k) => k.push(i),
                None => kinds.push(vec![i]),
            }
        }
        self.jobs = (kinds.into_iter())
            .map(|pieces| {
                let flats: Vec<Flat> = pieces
                    .iter()
                    .map(|i| self.pieces[*i].flat.clone())
                    .collect();
                let counts: Vec<usize> = pieces.iter().map(|i| self.pieces[*i].count).collect();
                let made = nest(&self.ask, &flats, &counts);
                let least = least(&self.ask, &flats, &made.laid);
                Job {
                    pieces,
                    made,
                    least,
                }
            })
            .collect();
        self.share_kept = false;
        self.chosen = self.chosen.min(self.places().len().saturating_sub(1));
        // What Cancel cut short is made again next time.
        self.seen = (!kangal_kernel::interrupt::stopped()).then_some(now);
    }

    /// Every sheet: the number of its job and its own in it.
    fn places(&self) -> Vec<(usize, usize)> {
        let jobs = self.jobs.iter().enumerate();
        jobs.flat_map(|(j, job)| (0..job.made.sheets).map(move |s| (j, s)))
            .collect()
    }

    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    /// The sheets as they are listed.
    fn table(&self) -> Table {
        let f = &self.reading;
        let whole = self.ask.sheet.element_product();
        let row = |(n, (j, s)): (usize, &(usize, usize))| {
            let job = &self.jobs[*j];
            let first = &self.pieces[job.pieces[0]];
            let own = job.made.laid.iter().filter(|l| l.sheet == *s);
            let area: f64 = own
                .clone()
                .map(|l| self.pieces[job.pieces[l.part]].flat.area)
                .sum();
            vec![
                Cell::text((n + 1).to_string()),
                Cell::of(f, Q::Length, first.thickness),
                Cell::text(first.material.clone()),
                Cell::text(own.count().to_string()),
                Cell::percent(area / whole),
            ]
        };
        Table {
            heads: vec![
                self.word("nest_col_sheet"),
                head(&self.word("nest_col_thickness"), f, Q::Length),
                self.word("nest_col_material"),
                self.word("nest_col_pieces"),
                self.word("nest_col_used"),
            ],
            rows: self.places().iter().enumerate().map(row).collect(),
        }
    }

    fn said(&self) -> String {
        let length = |v: f64| self.reading.result(Q::Length, v);
        let mut out = Vec::new();
        for job in &self.jobs {
            let first = &self.pieces[job.pieces[0]];
            let made = &job.made;
            let percent = |v: f64| format!("{:.1} %", 100.0 * v);
            let values = [
                length(first.thickness),
                made.sheets.to_string(),
                percent(made.share),
                percent(made.share_cut),
            ];
            out.push(words::filled(&self.word("nest_result"), &values));
            if let [gap, Some(border)] = job.least {
                let gap = gap.map_or_else(|| "-".to_owned(), length);
                out.push(words::filled(
                    &self.word("nest_least"),
                    &[gap, length(border)],
                ));
            }
            let mut left: Vec<&str> = (made.left.iter())
                .map(|l| self.pieces[job.pieces[*l]].name.as_str())
                .collect();
            left.dedup();
            if !left.is_empty() {
                out.push(words::filled(&self.word("nest_left"), &[left.join(", ")]));
            }
        }
        if self.pieces.is_empty() {
            out.push(self.word("nest_none"));
        }
        if !self.folded.is_empty() {
            out.push(words::filled(
                &self.word("nest_folded"),
                &[self.folded.join(", ")],
            ));
        }
        if self.share_kept {
            out.push(self.word("nest_share_kept"));
        }
        out.join("\n")
    }

    /// The chosen sheet and the parts on it, as lines.
    fn picture(&self) -> Chart {
        let mut parts: Vec<[f64; 2]> = Vec::new();
        if let Some((j, s)) = self.places().get(self.chosen) {
            let job = &self.jobs[*j];
            for l in job.made.laid.iter().filter(|l| l.sheet == *s) {
                let there = self.pieces[job.pieces[l.part]].flat.turned(l.turn);
                for ring in std::iter::once(&there.outer).chain(&there.holes) {
                    let round = ring.iter().chain(ring.first());
                    parts.extend(round.map(|p| (*p + l.at).to_array()));
                    parts.push([f64::NAN; 2]);
                }
            }
        }
        let [a, b] = self.ask.sheet.to_array();
        let axis = |title: String| Axis {
            title,
            logarithmic: false,
        };
        Chart {
            x: axis(head(&self.word(LENGTH), &self.reading, Q::Length)),
            y: axis(head(&self.word(WIDTH), &self.reading, Q::Length)),
            series: vec![
                Series {
                    name: self.word("nest_col_sheet"),
                    points: vec![[0.0, 0.0], [a, 0.0], [a, b], [0.0, b], [0.0, 0.0]],
                },
                Series {
                    name: self.word("nest_col_pieces"),
                    points: parts,
                },
            ],
        }
    }

    /// The chosen sheet for the cutter. The edge of the stock is a phantom
    /// line, so nothing but the parts lies on the layer that is cut.
    fn drawing(&self) -> Option<draw2d::Sheet> {
        let (j, s) = *self.places().get(self.chosen)?;
        let job = &self.jobs[j];
        let [a, b] = self.ask.sheet.to_array();
        let edge = [[0.0, 0.0], [a, 0.0], [a, b], [0.0, b]].map(DVec2::from);
        let mut strokes = vec![draw2d::Stroke {
            prim: draw2d::Prim::Polyline {
                points: edge.to_vec(),
                closed: true,
            },
            pen: draw2d::Pen {
                line: draw2d::LineType::Phantom,
                width: 0.18,
                ..draw2d::Pen::default()
            },
        }];
        for l in job.made.laid.iter().filter(|l| l.sheet == s) {
            let piece = &self.pieces[job.pieces[l.part]];
            let move_by = turned(piece.corner, l.turn) + l.at;
            for stroke in &piece.drawn[usize::from(self.bends)].strokes {
                strokes.push(draw2d::Stroke {
                    prim: stroke.prim.turned(l.turn).placed(1.0, move_by),
                    pen: stroke.pen,
                });
            }
        }
        Some(draw2d::Sheet {
            size: self.ask.sheet,
            strokes,
        })
    }

    /// The share of the sheets the boxes of all parts take, as the price of a
    /// sheet metal part asks for it, percent.
    fn boxes(&self) -> Option<f64> {
        let whole = |job: &Job| {
            // Each job by the sheets it uses up.
            let cut =
                job.made.share.max(f64::MIN_POSITIVE) / job.made.share_cut.max(f64::MIN_POSITIVE);
            job.made.sheets as f64 * cut
        };
        let used: f64 = self.jobs.iter().map(whole).sum();
        let boxes = |job: &Job| job.made.share_boxes * whole(job);
        let share = self.jobs.iter().map(boxes).sum::<f64>() / used;
        let [lo, hi] = Limit::SheetNest.about().range;
        (used > 0.0).then_some((100.0 * share).clamp(lo, hi))
    }
}

fn turned(p: DVec2, angle: f64) -> DVec2 {
    DVec2::from_angle(angle).rotate(p)
}

impl Command for Nesting {
    fn id(&self) -> &'static str {
        "make_nest"
    }

    fn prompt(&self) -> &'static str {
        "prompt_make_nest"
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
        kept_rows::recall(cx, self, KEPT);
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let sheets = self.places().len();
        let selected = (sheets > 0).then_some(self.chosen);
        let there = FieldValue::Button {
            enabled: sheets > 0,
        };
        let mut out = vec![
            row(
                PARTS,
                FieldValue::Table {
                    rows: self.pieces.len(),
                    selected: None,
                },
            ),
            row(LENGTH, FieldValue::Length(self.ask.sheet.x)),
            row(WIDTH, FieldValue::Length(self.ask.sheet.y)),
            row(GAP, FieldValue::Length(self.ask.gap)),
            row(BORDER, FieldValue::Length(self.ask.border)),
            row(
                TURNS,
                FieldValue::Choice {
                    options: TURNED,
                    selected: self.turns,
                },
            ),
            row(SAID, FieldValue::Text),
        ];
        if sheets > 0 {
            out.push(row(PICTURE, FieldValue::Chart));
            out.push(row(
                SHEETS,
                FieldValue::List {
                    rows: sheets,
                    selected,
                },
            ));
        }
        out.push(row(BENDS, FieldValue::Bool(self.bends)));
        out.push(row(SAVE, there));
        out.push(row(SHARE, there));
        out.push(more_heading());
        out.push(row(OPENINGS, FieldValue::Bool(self.ask.openings)));
        out.push(row(
            TRIES,
            FieldValue::Integer {
                value: self.ask.tries as i64,
                min: 0,
                max: TRIED,
            },
        ));
        out
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn sheet(&self, _key: &str) -> Sheet {
        let row = |p: &Piece| {
            SheetRow::of(vec![
                Typed::text(p.name.clone()),
                Typed::typed(p.count.to_string(), true),
                Typed::text(self.reading.result(Q::Length, p.thickness)),
                Typed::text(p.material.clone()),
            ])
        };
        Sheet {
            columns: [
                "nest_col_body",
                "nest_col_count",
                "nest_col_thickness",
                "nest_col_material",
            ]
            .map(|key| self.word(key))
            .to_vec(),
            rows: self.pieces.iter().map(row).collect(),
        }
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        _key: &str,
        (row, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        if column != COUNT {
            return Err("err_make_cell");
        }
        let count: usize = text.trim().parse().map_err(|_| "err_make_number")?;
        let others: usize = (self.pieces.iter().enumerate())
            .filter(|(i, _)| *i != row)
            .map(|(_, p)| p.count)
            .sum();
        if others + count > MOST {
            return Err("err_nest_many");
        }
        self.pieces.get_mut(row).ok_or("err_make_cell")?.count = count;
        self.read(cx);
        Ok(())
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.table().list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.table().heads
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if let (SHEETS, Some(row)) = (key, row.filter(|r| *r < self.places().len())) {
            self.chosen = row;
        }
    }

    fn chart(&self, _key: &str) -> Chart {
        self.picture()
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.said(),
            _ => String::new(),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            GAP => "f_nest_gap_help",
            TURNS => "f_nest_turns_help",
            OPENINGS => "f_nest_openings_help",
            TRIES => "f_nest_tries_help",
            SHARE => "f_nest_share_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (LENGTH, FieldValue::Length(v)) if v > 0.0 => self.ask.sheet.x = v,
            (WIDTH, FieldValue::Length(v)) if v > 0.0 => self.ask.sheet.y = v,
            (GAP, FieldValue::Length(v)) if v >= 0.0 => self.ask.gap = v,
            (BORDER, FieldValue::Length(v)) if v >= 0.0 => self.ask.border = v,
            (TURNS, FieldValue::Choice { selected, .. }) if selected < TURNED.len() => {
                self.turns = selected;
            }
            (OPENINGS, FieldValue::Bool(on)) => self.ask.openings = on,
            (BENDS, FieldValue::Bool(on)) => self.bends = on,
            (TRIES, FieldValue::Integer { value, .. }) => {
                self.ask.tries = value.clamp(0, TRIED) as usize;
            }
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            SAVE => {
                let sheet = self.drawing().ok_or("err_nest_none")?;
                let named = self.word("nest_col_sheet");
                cx.file_request = Some(FileRequest::Export {
                    name: format!("{} {} {}", self.name, named, self.chosen + 1),
                    extension: "dxf",
                    bytes: crate::export::dxf::write(&sheet).into_bytes(),
                });
            }
            SHARE => {
                let share = self.boxes().ok_or("err_nest_none")?;
                let mut shop = settings::shop(cx);
                shop.set(Limit::SheetNest, share)
                    .map_err(|_| "err_make_range")?;
                settings::keep(cx, &shop)?;
                self.share_kept = true;
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        Ok(Flow::Finish)
    }
}
