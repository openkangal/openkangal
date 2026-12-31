// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bend Table: the bends of a sheet metal body in the order they are made,
//! with all the press needs for each, and a picture of every step
//! (docs/design/sheet-order.md). The order is kept with the part.

use super::{kept_bends, kept_rows, subject, words};
use crate::build::Shape;
use crate::command::{
    more_heading, Axis, Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request,
    SelFilter, SelItem, Series,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::settings;
use crate::sheet_metal::{body_sheet, sheet_bodies};
use crate::shop_notes::{BendOrder, BendStep, Kept};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_make::sheet::bend_rows::{Row, Strokes};
use kangal_make::sheet::press::{Hit, Tool};
use kangal_make::sheet::search::MOST;
use kangal_make::sheet::springback::Spring;
use kangal_make::sheet::Metal;
use kangal_make::Shop;
use std::f64::consts::PI;

const BODY: &str = "f_bent_body";
const ROWS: &str = "f_bent_rows";
const EARLIER: &str = "f_bent_earlier";
const LATER: &str = "f_bent_later";
const PROPOSE: &str = "f_bent_propose";
const SAID: &str = "f_bent_said";
const STEP: &str = "f_bent_step";
const PICTURE: &str = "f_bent_picture";
const SAVE: &str = "f_bent_save";
const TOLD: &str = "f_bent_told";
const TELLING: &[&str] = &["bent_turn", "bent_inside"];
const SPRING: &str = "f_bent_spring";
const SPRINGING: &[&str] = &["bent_by_metal", "bent_by_shop", "bent_not"];
const PERCENT: &str = "f_bent_percent";
const WIDE: &str = "f_bent_wide";
/// Kept for the next part.
const KEPT: &[&str] = &[TOLD, SPRING, PERCENT, WIDE];

pub struct BendTable {
    body: Option<FeatureId>,
    name: String,
    /// What the strokes were made from.
    seen: Option<Shape>,
    strokes: Option<Strokes>,
    /// Why there are none.
    refused: Option<&'static str>,
    /// The strokes in the order they are made.
    order: Vec<usize>,
    /// The one kept with the part, or as drawn; empty: to be confirmed.
    kept: Vec<usize>,
    /// Every bend as it is.
    now: Vec<BendStep>,
    /// The places shown for them.
    rows: Vec<Row>,
    selected: Option<usize>,
    /// The picture shows the part after this many, the last one opened by
    /// what is behind the point.
    step: f64,
    said: String,
    inside: bool,
    spring: usize,
    percent: f64,
    wide: bool,
    /// Punches, beam and dies, as the sheet metal check has them.
    shop: Shop,
    bent: Metal,
    metal: Option<Spring>,
    poisson: f64,
    thickness: f64,
    lang: Lang,
    reading: NumberFormat,
}

impl Default for BendTable {
    fn default() -> Self {
        BendTable {
            body: None,
            name: String::new(),
            seen: None,
            strokes: None,
            refused: None,
            order: Vec::new(),
            kept: Vec::new(),
            now: Vec::new(),
            rows: Vec::new(),
            selected: None,
            step: 0.0,
            said: String::new(),
            inside: false,
            spring: 0,
            percent: 0.0,
            wide: true,
            shop: Shop::default(),
            bent: Metal::default(),
            metal: None,
            poisson: 0.0,
            thickness: 0.0,
            lang: Lang::default(),
            reading: NumberFormat::default(),
        }
    }
}

impl BendTable {
    /// Keeps the order with the part when it is another than the one kept.
    fn keep(&mut self, cx: &mut Cx) {
        let Some(body) = self.body.filter(|_| self.strokes.is_some()) else {
            return;
        };
        if self.order == self.kept {
            return;
        }
        cx.doc.checkpoint();
        cx.doc.state.shop.put_bends(BendOrder {
            body,
            steps: self.order.iter().map(|i| self.now[*i]).collect(),
        });
        self.kept.clone_from(&self.order);
    }

    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn take(&mut self, cx: &Cx, body: Option<FeatureId>) {
        self.body = body;
        self.strokes = None;
        self.refused = None;
        self.seen = body.and_then(|b| cx.build.shape(b).cloned());
        self.order.clear();
        self.rows.clear();
        self.selected = None;
        self.said.clear();
        let Some(body) = body else { return };
        let material = cx.doc.state.materials.of_body(body);
        self.metal = material.and_then(|m| Spring::new(m.yield_strength, m.young_modulus));
        self.poisson = material.map_or(0.0, |m| m.poisson_ratio);
        self.shop = settings::shop(cx);
        self.bent = subject::metal(cx, body);
        let several = sheet_bodies(&cx.doc, &cx.build).len() > 1;
        let own = cx.doc.feature(body).filter(|_| several);
        self.name = match own {
            Some(f) => format!("{} {}", cx.doc.state.name, f.name),
            None => cx.doc.state.name.clone(),
        };
        let Some(sheet) = body_sheet(&cx.doc, &cx.build, body) else {
            self.refused = Some("err_sm_dxf_no_sheet");
            return;
        };
        self.thickness = sheet.part.params.thickness;
        let Ok(flat) = sheet.part.flat_pattern() else {
            self.refused = Some("err_sm_dxf_no_pattern");
            return;
        };
        let strokes = Strokes::of(&flat);
        if strokes.all.is_empty() {
            self.refused = Some("err_bent_none");
            return;
        }
        self.order = (0..strokes.all.len()).collect();
        self.now = kept_bends::now(&strokes);
        self.kept.clone_from(&self.order);
        match cx
            .doc
            .state
            .shop
            .bends_of(body)
            .map(|b| b.against(&self.now))
        {
            Some(Kept::Same(order)) => {
                self.order = order;
                self.kept.clone_from(&self.order);
                self.said = self.word("bent_kept");
            }
            Some(Kept::Changed(order, bends)) => {
                self.order = order;
                // To be confirmed: OK keeps it for the bends of now.
                self.kept.clear();
                let all: Vec<String> = bends.iter().map(|b| (b + 1).to_string()).collect();
                self.said = words::filled(&self.word("bent_changed"), &[all.join(", ")]);
            }
            Some(Kept::Other) => {
                self.kept.clear();
                self.said = self.word("bent_other");
            }
            None => {}
        }
        if !strokes.stepwise() {
            let kept = std::mem::take(&mut self.said);
            let said = [kept, self.word("bent_folds")];
            let said: Vec<String> = said.into_iter().filter(|s| !s.is_empty()).collect();
            self.said = said.join(". ");
        }
        self.step = self.order.len() as f64;
        self.strokes = Some(strokes);
        if !self.said.is_empty() {
            if let Some(hit) = self.in_the_way() {
                self.said = format!("{}\n{hit}", self.said);
            }
        }
        self.renew();
    }

    /// The rows go by the order.
    fn renew(&mut self) {
        let strokes = self.strokes.as_ref();
        self.rows = strokes.map_or_else(Vec::new, |s| s.rows(&self.order));
        self.step = self.step.min(self.order.len() as f64);
    }

    fn follow(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.reading = cx.options.reading_format();
        let now = self.body.and_then(|b| cx.build.shape(b));
        let same = match (now, &self.seen) {
            (Some(a), Some(b)) => Shape::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.take(cx, self.body.filter(|_| now.is_some()));
        }
    }

    /// The turn (radians) to bend to; `None`: not known.
    fn bend_to(&self, row: &Row) -> Option<f64> {
        match self.spring {
            0 => {
                let metal = self.metal?;
                let metal = match self.wide {
                    true => metal.wide(self.poisson),
                    false => metal,
                };
                metal.turn_to(row.turn, row.radius, self.thickness)
            }
            1 => Some(row.turn * (1.0 + self.percent / 100.0)),
            _ => None,
        }
    }

    fn table(&self) -> Table {
        let f = &self.reading;
        let told = |turn: f64| if self.inside { PI - turn } else { turn };
        let none = || Cell::text("-");
        let springs = self.spring < 2;
        let row = |(n, r): (usize, &Row)| {
            let mut out = vec![
                Cell::text((n + 1).to_string()),
                Cell::text((r.stroke + 1).to_string()),
                Cell::text(self.word(if r.up { "bent_up" } else { "bent_down" })),
                Cell::of(f, Q::Angle, told(r.turn)),
            ];
            if springs {
                let to = self.bend_to(r);
                out.push(to.map_or_else(none, |t| Cell::of(f, Q::Angle, told(t))));
            }
            out.push(Cell::of(f, Q::Length, r.radius));
            out.push(Cell::of(f, Q::Length, r.length));
            let deduction = r.deduction.map(|d| Cell::of(f, Q::Length, d));
            out.push(deduction.unwrap_or_else(none));
            out.extend(r.reach.map(|d| Cell::of(f, Q::Length, d)));
            // It is turned over before a stroke the other way.
            let before = n.checked_sub(1).and_then(|k| self.rows.get(k));
            let over = before.is_some_and(|b| b.up != r.up);
            out.push(Cell::text(match over {
                true => self.word("bent_over"),
                false => String::new(),
            }));
            out
        };
        let of = |key: &str, q| head(&self.word(key), f, q);
        let mut heads = vec![
            self.word("bent_col_step"),
            self.word("bent_col_bend"),
            self.word("bent_col_way"),
            of(TELLING[usize::from(self.inside)], Q::Angle),
        ];
        if springs {
            heads.push(of("bent_col_to", Q::Angle));
        }
        heads.extend([
            of("bent_col_radius", Q::Length),
            of("bent_col_length", Q::Length),
            of("bent_col_deduction", Q::Length),
            of("bent_col_before", Q::Length),
            of("bent_col_behind", Q::Length),
            self.word("bent_col_note"),
        ]);
        Table {
            heads,
            rows: self.rows.iter().enumerate().map(row).collect(),
        }
    }

    /// The walls after the step chosen, seen from a corner.
    fn picture(&self) -> Chart {
        let axis = || Axis {
            title: String::new(),
            logarithmic: false,
        };
        let mut lines = Vec::new();
        if let Some(strokes) = &self.strokes {
            let whole = self.step.floor() as usize;
            let mut shares = strokes.after(&self.order, whole);
            if let Some(i) = self.order.get(whole) {
                shares[*i] = self.step.fract();
            }
            for wall in strokes.outlines(&shares) {
                for p in wall.iter().chain(wall.first()) {
                    // Three axes alike, up is up.
                    let along = (p.x - p.y) * 0.75f64.sqrt();
                    lines.push([along, p.z - 0.5 * (p.x + p.y)]);
                }
                lines.push([f64::NAN; 2]);
            }
        }
        Chart {
            x: axis(),
            y: axis(),
            series: vec![Series {
                name: self.word("bent_walls"),
                points: lines,
            }],
        }
    }

    /// What bend is in the way of what, in words.
    fn meets(&self, made: usize, (bend, hit): &(usize, Hit)) -> String {
        let stroke = self.strokes.as_ref().and_then(|s| s.stroke_of(*bend));
        let what = match hit.tool {
            Tool::Punch => "bent_punch",
            Tool::Beam => "bent_beam",
            Tool::Die => "bent_die",
            Tool::Wall => "bent_wall",
        };
        let values = [
            made.to_string(),
            (stroke.unwrap_or(*bend) + 1).to_string(),
            self.reading.result(Q::Angle, hit.angle),
            self.word(what),
        ];
        words::filled(&self.word("bent_meets"), &values)
    }

    /// What the order shown runs into; `None`: it can be made.
    fn in_the_way(&self) -> Option<String> {
        let strokes = self.strokes.as_ref().filter(|s| s.stepwise())?;
        let course = strokes.course(&self.shop, &self.bent, Some(&self.order));
        match course.hits.first() {
            Some(hit) => Some(self.meets(course.made, hit)),
            None if course.order.is_empty() => Some(self.word("bent_not_looked")),
            None => None,
        }
    }

    fn propose(&mut self) -> Result<(), &'static str> {
        let strokes = self.strokes.as_ref().ok_or("err_bent_none")?;
        if !strokes.stepwise() {
            self.said = self.word("bent_folds");
            return Ok(());
        }
        if strokes.all.len() > MOST {
            self.said = words::filled(&self.word("bent_many"), &[MOST.to_string()]);
            return Ok(());
        }
        let course = strokes.course(&self.shop, &self.bent, None);
        if course.is_stopped {
            return Err("err_bent_stopped");
        }
        if !course.order.is_empty() {
            self.order = course.order.iter().map(|o| o.0).collect();
            self.said = self.word(match course.is_least {
                true => "bent_found",
                false => "bent_found_some",
            });
            self.selected = None;
            self.renew();
            return Ok(());
        }
        let none = self.word(match course.looked {
            true => "bent_stuck",
            false => "bent_stuck_some",
        });
        self.said = match course.hits.first() {
            Some(hit) => format!("{none}\n{}", self.meets(course.made, hit)),
            None => none,
        };
        Ok(())
    }

    /// Moves the row chosen by one place.
    fn shift(&mut self, later: bool) {
        let Some(k) = self.selected else { return };
        let to = match later {
            true => k + 1,
            false => k.wrapping_sub(1),
        };
        if to < self.order.len() {
            self.order.swap(k, to);
            self.selected = Some(to);
            let folds = self.strokes.as_ref().is_some_and(|s| !s.stepwise());
            self.said = match self.in_the_way() {
                _ if folds => self.word("bent_folds"),
                Some(hit) => format!("{}\n{hit}", self.word("bent_by_hand")),
                None => self.word("bent_by_hand_good"),
            };
            self.renew();
        }
    }
}

impl Command for BendTable {
    fn id(&self) -> &'static str {
        "make_bend_table"
    }

    fn prompt(&self) -> &'static str {
        "prompt_make_bend_table"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Body),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_make_part_only");
        }
        kept_rows::recall(cx, self, KEPT);
        self.follow(cx);
        if let [only] = sheet_bodies(&cx.doc, &cx.build).as_slice() {
            self.take(cx, Some(*only));
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.follow(cx);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) | SelItem::Sub { feature: id, .. } = item {
            let body = cx.build.shape(*id).map_or(*id, |s| s.feature);
            self.take(cx, Some(body));
        }
        Flow::Continue
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![row(
            BODY,
            FieldValue::Slot {
                filled: self.body.map(Pick::Feature),
                active: true,
            },
        )];
        if self.refused.is_some() {
            out.push(row(SAID, FieldValue::Text));
        }
        if let Some(strokes) = &self.strokes {
            let stepwise = strokes.stepwise();
            let n = self.order.len();
            let on = |enabled| FieldValue::Button { enabled };
            let (rows, selected) = (n, self.selected);
            out.push(row(ROWS, FieldValue::List { rows, selected }));
            out.push(row(EARLIER, on(selected.is_some_and(|k| k > 0))));
            out.push(row(LATER, on(selected.is_some_and(|k| k + 1 < n))));
            out.push(row(PROPOSE, on(stepwise && n > 1)));
            if !self.said.is_empty() {
                out.push(row(SAID, FieldValue::Text));
            }
            if stepwise {
                out.push(row(STEP, FieldValue::Number(self.step)));
                out.push(row(PICTURE, FieldValue::Chart));
            }
            out.push(row(SAVE, on(true)));
        }
        out.push(row(
            SPRING,
            FieldValue::Choice {
                options: SPRINGING,
                selected: self.spring,
            },
        ));
        if self.spring == 1 {
            out.push(row(PERCENT, FieldValue::Number(self.percent)));
        }
        out.push(more_heading());
        out.push(row(
            TOLD,
            FieldValue::Choice {
                options: TELLING,
                selected: usize::from(self.inside),
            },
        ));
        if self.spring == 0 {
            out.push(row(WIDE, FieldValue::Bool(self.wide)));
        }
        out
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.table().list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.table().heads
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == ROWS {
            self.selected = row.filter(|k| *k < self.order.len());
            if let Some(k) = self.selected {
                self.step = k as f64 + 1.0;
            }
        }
    }

    fn chart(&self, _key: &str) -> Chart {
        self.picture()
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, self.refused) {
            (SAID, Some(why)) => tr(lang, why).to_owned(),
            (SAID, None) => self.said.clone(),
            _ => String::new(),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            ROWS => "f_bent_rows_help",
            PROPOSE => "f_bent_propose_help",
            STEP => "f_bent_step_help",
            SPRING => "f_bent_spring_help",
            WIDE => "f_bent_wide_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (BODY, FieldValue::Slot { filled: None, .. }) => {
                let kept = std::mem::take(self);
                *self = BendTable {
                    inside: kept.inside,
                    spring: kept.spring,
                    percent: kept.percent,
                    wide: kept.wide,
                    lang: kept.lang,
                    reading: kept.reading,
                    ..BendTable::default()
                };
            }
            (STEP, FieldValue::Number(v)) => self.step = v.clamp(0.0, self.order.len() as f64),
            (TOLD, FieldValue::Choice { selected, .. }) => self.inside = selected == 1,
            (SPRING, FieldValue::Choice { selected, .. }) if selected < SPRINGING.len() => {
                self.spring = selected;
            }
            (PERCENT, FieldValue::Number(v)) if (0.0..=50.0).contains(&v) => self.percent = v,
            (WIDE, FieldValue::Bool(on)) => self.wide = on,
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            EARLIER => self.shift(false),
            LATER => self.shift(true),
            PROPOSE => self.propose()?,
            SAVE => {
                self.strokes.as_ref().ok_or("err_bent_none")?;
                let name = format!("{} {}", self.name, self.word("bent_file"));
                cx.file_request = Some(self.table().save(&name));
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.keep(cx);
        kept_rows::remember(cx, self, KEPT);
        Ok(Flow::Finish)
    }
}
