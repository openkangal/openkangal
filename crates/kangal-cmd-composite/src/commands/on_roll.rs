// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies on the Roll: the flat patterns of a layup laid on their rolls, one
//! layout for each material; how much cloth that takes, what it costs, and the
//! kit list in the order of laying.

use super::{chosen, feature, patterns};
use crate::body::Failure;
use crate::command::{
    Axis, Chart, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Pick, Request,
    SelFilter, SelItem, Series,
};
use crate::doc::{FeatureId, Reference};
use crate::i18n::{tr, Lang};
use crate::layup::{book, BookRow, Laid, Layup};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::{DVec2, DVec3};
use kangal_kernel::draw2d::{LineType, Pen, Prim, Sheet, Stroke};
use kangal_layup::flat::Pattern;
use kangal_make::nest::{nest, Ask, Nest, Shape, Turns};

const LAYUP: &str = "f_cmp_layup";
const START: &str = "f_cmp_start";
const WIDTH: &str = "f_cmp_roll_width";
const GAP: &str = "f_cmp_roll_gap";
const HALF: &str = "f_cmp_roll_half_turn";
const ROLLS: &str = "f_cmp_rolls";
const PICTURE: &str = "f_cmp_roll_picture";
const KIT: &str = "f_cmp_kit";
const NOTE: &str = "f_cmp_note";
const SAVE_KIT: &str = "f_cmp_kit_save";
const SAVE_ROLL: &str = "f_cmp_roll_save";

/// Other orders of the patterns that are tried.
const TRIES: usize = 20;
/// Of a pattern beside itself on the roll, mm.
const ROOM: f64 = 1.0;
/// A pattern this much wider than its roll fits, mm.
const CLOSE: f64 = 0.01;

/// What is cut from one roll.
struct Roll {
    material: String,
    width: f64,
    /// Money per mm².
    cost: Option<f64>,
    /// Their numbers in the ply book.
    rows: Vec<usize>,
    made: Nest,
    /// Of the roll that is used, mm.
    length: f64,
    /// Of all patterns, mm².
    area: f64,
}

impl Roll {
    fn waste(&self) -> f64 {
        1.0 - self.area / (self.width * self.length)
    }

    fn price(&self) -> Option<f64> {
        Some(self.cost? * self.width * self.length)
    }
}

#[derive(Clone, PartialEq)]
struct Asked {
    data: Layup,
    plies: Vec<kangal_layup::zones::LaidPly>,
    start: DVec3,
    width: f64,
    gap: f64,
    half: bool,
}

pub struct OnRoll {
    layup: Option<FeatureId>,
    start: Option<Reference>,
    start_pick: Option<Pick>,
    picks_start: bool,
    /// Of a roll whose material does not say its width.
    width: f64,
    asks_width: bool,
    gap: f64,
    half: bool,
    asked: Option<Asked>,
    rows: Vec<BookRow>,
    rolls: Vec<Roll>,
    chosen: usize,
    failed: Option<Failure>,
    name: String,
    lang: Lang,
    format: NumberFormat,
}

impl Default for OnRoll {
    fn default() -> Self {
        OnRoll {
            layup: None,
            start: None,
            start_pick: None,
            picks_start: false,
            width: 1000.0,
            asks_width: false,
            gap: 5.0,
            half: true,
            asked: None,
            rows: Vec::new(),
            rolls: Vec::new(),
            chosen: 0,
            failed: None,
            name: String::new(),
            lang: Lang::default(),
            format: NumberFormat::default(),
        }
    }
}

fn shape(pattern: &Pattern) -> Shape {
    let mut rings = pattern.loops.iter().map(|l| Pattern::around(l));
    Shape {
        outer: rings.next().unwrap_or_default(),
        holes: rings.collect(),
        sag: 0.0,
        hole_sag: 0.0,
        area: pattern.area(),
    }
}

impl OnRoll {
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        self.name.clone_from(&cx.doc.state.name);
        let pick = |r| crate::transformation::pick_of(cx, r);
        self.start_pick = self.start.as_ref().map(pick);
        self.failed = self.compute(cx).err();
        if self.failed.is_some() {
            self.clear();
        }
    }

    fn clear(&mut self) {
        self.asked = None;
        self.rows.clear();
        self.rolls.clear();
    }

    fn compute(&mut self, cx: &Cx) -> Result<(), Failure> {
        let Some((id, def)) = self.layup.and_then(|id| Some((id, chosen::layup(cx, id)?))) else {
            self.clear();
            return Ok(());
        };
        let laid = chosen::laid(cx, id)?;
        let asked = Asked {
            data: def.clone(),
            plies: laid.plies.clone(),
            start: chosen::point(cx, &laid, self.start.as_ref())?,
            width: self.width,
            gap: self.gap,
            half: self.half,
        };
        if self.asked.as_ref() == Some(&asked) {
            return Ok(());
        }
        self.rows = book(&laid, asked.start, laid.mesh());
        self.lay(&laid)?;
        self.chosen = self.chosen.min(self.rolls.len().saturating_sub(1));
        // What Cancel cut short is made again next time.
        self.asked = (!kangal_kernel::interrupt::stopped()).then_some(asked);
        Ok(())
    }

    /// One layout for each material, in the order they are laid.
    fn lay(&mut self, laid: &Laid) -> Result<(), Failure> {
        let refused = |key, detail: String| Failure {
            key,
            detail: Some(crate::body::Detail::raw(detail)),
        };
        self.rolls.clear();
        let mut shapes = Vec::new();
        for r in &self.rows {
            let cut = r.laid.as_ref();
            let why = |e: &kangal_layup::LayupError| format!("{}: {e}", r.name);
            shapes.push(shape(
                &cut.map_err(|e| refused("err_cmp_not_to_cut", why(e)))?
                    .pattern,
            ));
        }
        let of = |r: &BookRow| laid.plies[r.ply].layer.material;
        let mut materials: Vec<usize> = Vec::new();
        for m in self.rows.iter().map(of) {
            if !materials.contains(&m) {
                materials.push(m);
            }
        }
        self.asks_width = (materials.iter()).any(|m| laid.materials[*m].widths().is_empty());
        // Each pattern goes on the narrowest roll it fits on.
        let mut rolls: Vec<(usize, f64)> = Vec::new();
        let roll_of: Vec<(usize, f64)> = (self.rows.iter().zip(&shapes))
            .map(|(r, s)| {
                let [low, high] = s.extent();
                let widths = laid.materials[of(r)].widths();
                let fits = widths.iter().find(|w| high.y - low.y <= **w + CLOSE);
                let own = fits.or(widths.last()).copied();
                (of(r), own.unwrap_or(self.width))
            })
            .collect();
        for m in materials {
            let own = roll_of.iter().filter(|r| r.0 == m);
            let mut widths: Vec<f64> = own.map(|r| r.1).collect();
            widths.sort_by(f64::total_cmp);
            widths.dedup();
            rolls.extend(widths.into_iter().map(|w| (m, w)));
        }
        for (m, width) in rolls {
            let material = &laid.materials[m];
            let rows: Vec<usize> = (0..self.rows.len())
                .filter(|n| roll_of[*n] == (m, width))
                .collect();
            let own: Vec<Shape> = rows.iter().map(|n| shapes[*n].clone()).collect();
            // The roll goes on as long as it is needed.
            let long = |s: &Shape| {
                let [low, high] = s.extent();
                high.x - low.x + self.gap + ROOM
            };
            let ask = Ask {
                sheet: DVec2::new(own.iter().map(long).sum::<f64>() + self.gap, width + CLOSE),
                gap: self.gap,
                border: 0.0,
                turns: if self.half { Turns::Half } else { Turns::None },
                openings: false,
                tries: TRIES,
            };
            let made = nest(&ask, &own, &vec![1; own.len()]);
            if !made.left.is_empty() {
                let each = made.left.iter().map(|k| self.rows[rows[*k]].name.as_str());
                let names: Vec<&str> = each.collect();
                return Err(refused("err_cmp_wider_than_roll", names.join(", ")));
            }
            let ends = made.laid.iter();
            let ends = ends.map(|l| own[l.part].turned(l.turn).extent()[1].x + l.at.x);
            self.rolls.push(Roll {
                material: material.name.clone(),
                width,
                cost: material.cost,
                length: ends.fold(0.0, f64::max),
                area: own.iter().map(|s| s.area).sum(),
                rows,
                made,
            });
        }
        Ok(())
    }

    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn table(&self) -> Table {
        let f = &self.format;
        let row = |r: &Roll| {
            vec![
                Cell::text(&r.material),
                Cell::text(r.rows.len().to_string()),
                Cell::of(f, Q::Length, r.width),
                Cell::of(f, Q::Length, r.length),
                Cell::percent(r.waste()),
                Cell::text(r.price().map_or("-".to_owned(), |p| format!("{p:.2}"))),
            ]
        };
        Table {
            heads: vec![
                self.word("cmp_col_material"),
                self.word("cmp_col_patterns"),
                head(&self.word("cmp_col_roll_width"), f, Q::Length),
                head(&self.word("cmp_col_roll_length"), f, Q::Length),
                self.word("cmp_col_waste"),
                self.word("cmp_col_price"),
            ],
            rows: self.rolls.iter().map(row).collect(),
        }
    }

    /// Every pattern in the order of laying, with its place on its roll.
    fn kit(&self) -> Table {
        let f = &self.format;
        let mut rows = Vec::new();
        for (n, r) in self.rows.iter().enumerate() {
            let found = self.rolls.iter().find_map(|roll| {
                let k = roll.rows.iter().position(|own| *own == n)?;
                let laid = roll.made.laid.iter().find(|l| l.part == k)?;
                Some((roll, laid))
            });
            let (Some((roll, laid)), Ok(cut)) = (found, &r.laid) else {
                continue;
            };
            let [low, _] = shape(&cut.pattern).turned(laid.turn).extent();
            let at = low + laid.at;
            rows.push(vec![
                Cell::text((n + 1).to_string()),
                Cell::text(&r.name),
                Cell::text(&roll.material),
                Cell::text(r.angle.to_string()),
                Cell::of(f, Q::Length, at.x),
                Cell::of(f, Q::Length, at.y),
                Cell::text(match laid.turn == 0.0 {
                    true => "",
                    false => tr(self.lang, "cmp_half_turn"),
                }),
            ]);
        }
        Table {
            heads: vec![
                self.word("cmp_col_number"),
                self.word("cmp_col_ply"),
                self.word("cmp_col_material"),
                self.word("cmp_col_angle"),
                head(&self.word("cmp_col_along_roll"), f, Q::Length),
                head(&self.word("cmp_col_across_roll"), f, Q::Length),
                self.word("cmp_col_roll_turned"),
            ],
            rows,
        }
    }

    fn picture(&self) -> Chart {
        let Some(roll) = self.rolls.get(self.chosen) else {
            return Chart::default();
        };
        let mut lines: Vec<[f64; 2]> = Vec::new();
        for l in &roll.made.laid {
            let Ok(cut) = &self.rows[roll.rows[l.part]].laid else {
                continue;
            };
            let there = shape(&cut.pattern).turned(l.turn);
            for ring in std::iter::once(&there.outer).chain(&there.holes) {
                let round = ring.iter().chain(ring.first());
                lines.extend(round.map(|p| (*p + l.at).to_array()));
                lines.push([f64::NAN; 2]);
            }
        }
        let (a, b) = (roll.length, roll.width);
        let axis = |key: &str| Axis {
            title: head(tr(self.lang, key), &self.format, Q::Length),
            logarithmic: false,
        };
        Chart {
            x: axis("cmp_col_along_roll"),
            y: axis("cmp_col_across_roll"),
            series: vec![
                Series {
                    name: roll.material.clone(),
                    points: vec![[0.0, 0.0], [a, 0.0], [a, b], [0.0, b], [0.0, 0.0]],
                },
                Series {
                    name: self.word("cmp_col_patterns"),
                    points: lines,
                },
            ],
        }
    }

    /// The chosen roll for the cutter. Its edges are chain lines, so only the
    /// patterns lie on the layer that is cut.
    fn drawing(&self) -> Option<Sheet> {
        let roll = self.rolls.get(self.chosen)?;
        let size = DVec2::new(roll.length, roll.width);
        let edge = [
            DVec2::ZERO,
            DVec2::new(size.x, 0.0),
            size,
            DVec2::new(0.0, size.y),
        ];
        let mut strokes = vec![Stroke {
            prim: Prim::Polyline {
                points: edge.to_vec(),
                closed: true,
            },
            pen: Pen {
                line: LineType::Phantom,
                ..Pen::default()
            },
        }];
        for l in &roll.made.laid {
            let row = &self.rows[roll.rows[l.part]];
            let mut own = Vec::new();
            patterns::pattern(
                row.laid.as_ref().ok()?,
                &row.name,
                DVec2::ZERO,
                1.0,
                &mut own,
            );
            strokes.extend(own.into_iter().map(|s| Stroke {
                prim: s.prim.turned(l.turn).placed(1.0, l.at),
                pen: s.pen,
            }));
        }
        Some(Sheet { size, strokes })
    }
}

impl Command for OnRoll {
    fn id(&self) -> &'static str {
        "cmp_roll"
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
        let mut out = vec![
            row(
                LAYUP,
                slot(self.layup.map(Pick::Feature), !self.picks_start),
            ),
            row(START, slot(self.start_pick, self.picks_start)),
        ];
        if self.asks_width {
            out.push(row(WIDTH, FieldValue::Length(self.width)));
        }
        out.push(row(GAP, FieldValue::Length(self.gap)));
        out.push(row(HALF, FieldValue::Bool(self.half)));
        let rows = self.rolls.len();
        let selected = (rows > 0).then_some(self.chosen);
        out.push(row(ROLLS, FieldValue::List { rows, selected }));
        if rows > 0 {
            out.push(row(PICTURE, FieldValue::Chart));
            let (rows, selected) = (self.rows.len(), None);
            out.push(row(KIT, FieldValue::List { rows, selected }));
        }
        out.extend(feature::note_row(NOTE, self.failed.as_ref()));
        let enabled = rows > 0;
        out.push(row(SAVE_KIT, FieldValue::Button { enabled }));
        out.push(row(SAVE_ROLL, FieldValue::Button { enabled }));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            KIT => self.kit().list(),
            _ => self.table().list(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            KIT => self.kit().heads,
            _ => self.table().heads,
        }
    }

    fn chart(&self, _key: &str) -> Chart {
        self.picture()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == ROLLS {
            self.chosen = row.filter(|r| *r < self.rolls.len()).unwrap_or(self.chosen);
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.failed.as_ref(), lang)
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
            (WIDTH, FieldValue::Length(v)) if v > 0.0 => self.width = v,
            (GAP, FieldValue::Length(v)) if v >= 0.0 => self.gap = v,
            (HALF, FieldValue::Bool(v)) => self.half = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.picks_start {
            self.start = crate::transformation::reference_of(item);
        } else if let Some(id) = chosen::picked(cx, item) {
            (self.layup, self.picks_start) = (Some(id), true);
        }
        self.read(cx);
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            SAVE_KIT => {
                let name = format!("{} kit list", self.name);
                cx.file_request = Some(self.kit().save(&name));
            }
            SAVE_ROLL => {
                let sheet = self.drawing().ok_or("err_cmp_no_pattern")?;
                let roll = &self.rolls[self.chosen];
                let of = format!("{} {}", roll.material, roll.width);
                cx.file_request = Some(FileRequest::Export {
                    name: format!("{} roll {of}", self.name),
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
