// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insert DXF or SVG (docs/design/drawn-files.md): the outlines of a file as
//! elements of the sketch. The front end reads the file
//! (`FileRequest::Import`), the session hands its curves over
//! (`Cx::sketch_file`); a click puts the lower left corner somewhere, OK
//! where the dialog says.

use crate::auto_constraint;
use crate::command::{more_heading, Command, Cx, Field, FieldValue, FileRequest, Flow, Request};
use crate::i18n::Lang;
use crate::import::drawn::{self, Drawn, Joint, Line2, Unit, PIXEL};
use crate::sketch::{ConstraintKind, ElementRole, Ref, SketchEntity};
use crate::units::Quantity;
use glam::DVec2;

const FILE: &str = "f_di_file";
const UNIT: &str = "f_di_unit";
const SCALE: &str = "f_di_scale";
const SIZE: &str = "f_di_size";
const PLACE: &str = "f_di_place";
const DASHED: &str = "f_di_dashed";
const JOIN: &str = "f_di_join";
const GAP: &str = "f_di_gap";
const TIE: &str = "f_di_tie";

const STATED: [&str; 6] = [
    "di_unit_file",
    "unit_mm",
    "unit_cm",
    "unit_m",
    "unit_inch",
    "di_unit_foot",
];
const SCREEN: [&str; 6] = [
    "di_unit_screen",
    "unit_mm",
    "unit_cm",
    "unit_m",
    "unit_inch",
    "di_unit_foot",
];
const SILENT: [&str; 5] = ["unit_mm", "unit_cm", "unit_m", "unit_inch", "di_unit_foot"];
const MM: [f64; 5] = [1.0, 10.0, 1000.0, 25.4, 304.8];
const PLACES: [&str; 2] = ["di_place_corner", "di_place_file"];
const DASHES: [&str; 3] = ["di_dashed_help", "di_dashed_line", "di_dashed_out"];

/// Beyond this many corners they are joined but not tied by constraints: the
/// sketch would be slow to solve.
const MOST_TIES: usize = 500;

pub struct InsertFile {
    file: Option<(String, Drawn)>,
    unit: usize,
    scale: f64,
    place: usize,
    dashed: usize,
    join: bool,
    gap: f64,
    tie: bool,
    size: String,
    /// The curves as they would be placed, and the corners among them.
    ready: Vec<Line2>,
    joints: Vec<Joint>,
}

impl Default for InsertFile {
    fn default() -> Self {
        InsertFile {
            file: None,
            unit: 0,
            scale: 1.0,
            place: 0,
            dashed: 0,
            join: true,
            gap: 0.01,
            tie: true,
            size: String::new(),
            ready: Vec::new(),
            joints: Vec::new(),
        }
    }
}

impl InsertFile {
    fn units(&self) -> &'static [&'static str] {
        match &self.file {
            Some((_, d)) if matches!(d.unit, Unit::Stated(_)) => &STATED,
            Some((name, _)) if drawn::is_svg(name) => &SCREEN,
            _ => &SILENT,
        }
    }

    /// Millimetres of a unit of the file, by the dialog.
    fn factor(&self) -> f64 {
        let own = self.file.as_ref().map_or(PIXEL, |(_, d)| d.unit.mm());
        let list = self.units();
        // The lists differ in the first entry only: what the file says.
        let first = list.len() - MM.len();
        let mm = match self.unit.checked_sub(first) {
            Some(k) => MM[k.min(MM.len() - 1)],
            None => own,
        };
        mm * self.scale
    }

    /// Works out the curves again after the file or a row changed.
    fn prepare(&mut self, cx: &Cx) {
        self.ready.clear();
        self.joints.clear();
        self.size.clear();
        let k = self.factor();
        let Some((_, file)) = &self.file else {
            return;
        };
        let taken = file.lines.iter().filter(|l| !(l.help && self.dashed == 2));
        self.ready = taken
            .map(|l| Line2 {
                curve: drawn::scaled(&l.curve, k, DVec2::ZERO),
                help: l.help && self.dashed == 0,
            })
            .collect();
        if self.join && self.gap > 0.0 {
            self.joints = drawn::join(&mut self.ready, self.gap);
        }
        let [lo, hi] = self.corners();
        if self.place == 0 {
            self.shift(-lo);
        }
        let nf = cx.options.number_format();
        let one = |v: f64| nf.number(Quantity::Length, v);
        let (size, unit) = (hi - lo, nf.suffix(Quantity::Length));
        self.size = format!("{} x {}{unit}", one(size.x), one(size.y));
    }

    fn corners(&self) -> [DVec2; 2] {
        use crate::export::dxf::{Layer, Outline};
        let curves = self.ready.iter().map(|l| (Layer::Open, l.curve.clone()));
        Outline {
            curves: curves.collect(),
        }
        .corners()
    }

    fn shift(&mut self, by: DVec2) {
        for l in &mut self.ready {
            l.curve = drawn::scaled(&l.curve, 1.0, by);
        }
    }

    fn insert(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.file.is_none() {
            return Err("err_di_no_file");
        }
        if self.ready.is_empty() {
            return Err("err_di_nothing");
        }
        let id = cx.active_sketch.ok_or("err_di_no_sketch")?;
        cx.doc.checkpoint();
        let Some(sketch) = cx.doc.sketch_mut(id) else {
            return Err("err_di_no_sketch");
        };
        let mut ids = Vec::new();
        for l in std::mem::take(&mut self.ready) {
            let e = sketch.add(l.curve);
            if l.help {
                sketch.set_role(e, ElementRole::Construction);
            }
            ids.push(e);
        }
        if self.tie {
            for joint in &self.joints {
                let end = |(i, second): &(usize, bool)| {
                    if *second {
                        Ref::end(ids[*i])
                    } else {
                        Ref::start(ids[*i])
                    }
                };
                let first = end(&joint[0]);
                for other in &joint[1..] {
                    let tie = ConstraintKind::Coincident {
                        a: first,
                        b: end(other),
                    };
                    if let Some(kind) = auto_constraint::admit(sketch, tie) {
                        sketch.constrain(kind);
                    }
                }
            }
        }
        Ok(Flow::Finish)
    }
}

impl Command for InsertFile {
    fn id(&self) -> &'static str {
        "sketch_insert_file"
    }

    fn prompt(&self) -> &'static str {
        match &self.file {
            None => "prompt_di_file",
            Some((_, d)) if matches!(d.unit, Unit::Guessed(_)) => "prompt_di_unit",
            Some(_) => "prompt_di_place",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: self.file.is_some(),
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.active_sketch.ok_or("err_di_no_sketch")?;
        // Started by a file that was chosen already (File > Import).
        if cx.sketch_file.is_none() {
            cx.file_request = Some(FileRequest::Import);
        }
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some(file) = cx.sketch_file.take() {
            self.file = Some(file);
            self.unit = 0;
            self.prepare(cx);
            self.tie = self.joints.len() <= MOST_TIES;
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let mut rows = vec![row(FILE, FieldValue::Text)];
        if self.file.is_some() {
            rows.push(row(SIZE, FieldValue::Text));
        }
        rows.extend([
            row(UNIT, choice(self.units(), self.unit)),
            row(SCALE, FieldValue::Number(self.scale)),
            row(PLACE, choice(&PLACES, self.place)),
        ]);
        rows.push(more_heading());
        rows.extend([
            row(DASHED, choice(&DASHES, self.dashed)),
            row(JOIN, FieldValue::Bool(self.join)),
            row(GAP, FieldValue::Length(self.gap)),
            row(TIE, FieldValue::Bool(self.tie)),
        ]);
        rows
    }

    fn field_enabled(&self, key: &str) -> bool {
        !matches!(key, GAP | TIE) || self.join
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, &self.file) {
            (FILE, None) => crate::i18n::tr(lang, "di_no_file").to_owned(),
            (FILE, Some((name, d))) => {
                let skipped: Vec<String> = (d.skipped.iter())
                    .map(|(kind, n)| format!("{n} {kind}"))
                    .collect();
                let mut text = format!("{name}: {}", self.ready.len());
                if !skipped.is_empty() {
                    let without = crate::i18n::tr(lang, "di_without");
                    text = format!("{text} ({without} {})", skipped.join(", "));
                }
                text
            }
            (SIZE, _) => self.size.clone(),
            _ => String::new(),
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (UNIT, FieldValue::Choice { selected, .. }) => {
                self.unit = selected.min(self.units().len() - 1);
            }
            (SCALE, FieldValue::Number(v)) if v.is_finite() && v > 0.0 => self.scale = v,
            (PLACE, FieldValue::Choice { selected, .. }) => self.place = selected.min(1),
            (DASHED, FieldValue::Choice { selected, .. }) => self.dashed = selected.min(2),
            (JOIN, FieldValue::Bool(on)) => self.join = on,
            (GAP, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => self.gap = v,
            (TIE, FieldValue::Bool(on)) => self.tie = on,
            _ => return,
        }
        self.prepare(cx);
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        self.ready.iter().map(|l| l.curve.clone()).collect()
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let [lo, _] = self.corners();
        self.shift(p - lo);
        self.insert(cx).unwrap_or(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.insert(cx)
    }
}
