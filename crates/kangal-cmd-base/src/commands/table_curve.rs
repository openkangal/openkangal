// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve from a Table: one dialog for a part, where the curve is a feature,
//! and for a sketch, where the same feature is made and its curve follows
//! into the sketch (docs/design/table-curve.md).
//!
//! The table comes by Open File..., pasted or typed; every row below it says
//! how it is read and where the curve goes.

use super::feature::{self, Outcome};
use crate::body::Body;
use crate::command::{
    Command, Cx, Field, FieldValue, FileRequest, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::i18n::{tr, Lang};
use crate::projection::wire_elements;
use crate::reference::final_body;
use crate::sketch::{ElementRole, LinkKind, SketchEntity};
use crate::table_curve::{
    self as tc, Reading, TableCurve, TableSheet, TableUnit, TableWay, FILE_ROW,
};
use crate::units::{NumberFormat, Quantity};
use crate::wireframe as wf;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const OPEN: &str = "f_tc_open";
const TEXT: &str = "f_tc_text";
const FILE: &str = "f_tc_file";
const UNLINK: &str = "f_tc_unlink";
const COLUMNS: [&str; 3] = ["f_tc_x", "f_tc_y", "f_tc_z"];
const UNIT: &str = "f_tc_unit";
const HEADS: &str = "f_tc_heads";
const SKIP: &str = "f_tc_skip";
const WAY: &str = "f_tc_way";
const TOLERANCE: &str = "f_tc_tolerance";
const CLOSED: &str = "f_tc_closed";
const CORNERS: &str = "f_tc_corners";
const BY_ANGLE: &str = "f_tc_by_angle";
const CORNER_ANGLE: &str = "f_tc_corner_angle";
const START: &str = "f_tc_start";
const END: &str = "f_tc_end";
const PLANE: &str = "f_tc_plane";
const AT: [&str; 3] = ["f_tc_at_x", "f_tc_at_y", "f_tc_at_z"];
const SCALE: &str = "f_tc_scale";
const ANGLE: &str = "f_tc_angle";
const MIRROR: &str = "f_tc_mirror";
const SHEET: &str = "f_tc_sheet";
const PER_ROW: &str = "f_tc_per_row";
const ROUND: &str = "f_tc_sheet_closed";
const DEGREE: [&str; 2] = ["f_tc_degree_across", "f_tc_degree_along"];
const INFO: &str = "f_tc_info";
const NOTE: &str = "f_tc_note";

/// The turn (radians) corners are first looked for with.
const TURN: f64 = std::f64::consts::FRAC_PI_6;

pub struct TableCurveCommand {
    editing: Option<FeatureId>,
    /// The curve goes into the open sketch.
    in_sketch: bool,
    data: TableCurve,
    /// The box the next pick fills.
    active: &'static str,
    picks: Vec<(&'static str, Pick)>,
    refused: Option<&'static str>,
    reading: Option<Reading>,
    format: NumberFormat,
    result: Outcome<Mesh>,
    rubber: Vec<SketchEntity>,
}

impl TableCurveCommand {
    pub fn new(in_sketch: bool) -> TableCurveCommand {
        TableCurveCommand {
            editing: None,
            in_sketch,
            data: TableCurve::default(),
            active: PLANE,
            picks: Vec::new(),
            refused: None,
            reading: None,
            format: Default::default(),
            result: Outcome::Missing("err_tc_empty"),
            rubber: Vec::new(),
        }
    }

    pub fn edit(id: FeatureId, data: &TableCurve) -> TableCurveCommand {
        TableCurveCommand {
            editing: Some(id),
            data: data.clone(),
            ..TableCurveCommand::new(false)
        }
    }

    /// The boxes shown.
    fn boxes(&self) -> Vec<&'static str> {
        if self.in_sketch {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.data.has_ends() {
            out.extend([START, END]);
        }
        out.push(PLANE);
        out
    }

    fn slot(&mut self, key: &str) -> Option<&mut Option<Reference>> {
        match key {
            START => Some(&mut self.data.start),
            END => Some(&mut self.data.end),
            PLANE => Some(&mut self.data.plane),
            _ => None,
        }
    }

    fn held(&self, key: &str) -> Option<&Reference> {
        match key {
            START => self.data.start.as_ref(),
            END => self.data.end.as_ref(),
            PLANE => self.data.plane.as_ref(),
            _ => None,
        }
    }

    /// The feature the values stand for: in a sketch, placed by its axes.
    fn wanted(&self, cx: &Cx) -> Result<TableCurve, crate::body::Failure> {
        if !self.in_sketch {
            return Ok(self.data.clone());
        }
        let sketch = cx.active_sketch.ok_or("err_no_sketch")?;
        tc::on_sketch(
            &cx.doc,
            &cx.build,
            &final_body(&cx.build),
            sketch,
            &self.data,
        )
    }

    fn outcome(&self, cx: &Cx) -> Outcome<(Body, Reading)> {
        if self.data.text.trim().is_empty() {
            return Outcome::Missing("err_tc_empty");
        }
        let me = self.editing;
        let later = |f: FeatureId| me.is_some_and(|me| f == me || cx.doc.is_downstream(f, me));
        if self.data.references().any(later) {
            return Outcome::Failed("err_ref_later".into());
        }
        let feature = me.unwrap_or(FeatureId(0));
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        Outcome::of(
            self.wanted(cx)
                .and_then(|def| tc::table_curve(&cx.doc, &cx.build, &def, feature, &body)),
        )
    }

    fn info(&self, lang: Lang) -> String {
        let Some(r) = self.reading else {
            return String::new();
        };
        let say = |key: &str, arg: String| tr(lang, key).replacen("{}", &arg, 1);
        let mut out = vec![say("tc_points", r.points.to_string())];
        if r.heads > 0 {
            out.push(say("tc_heads", r.heads.to_string()));
        }
        if r.rows > 0 {
            out.push(say("tc_rows", r.rows.to_string()));
        }
        if r.edges > 1 {
            out.push(say("tc_edges", r.edges.to_string()));
        }
        if self.data.way == TableWay::Smoothed {
            let off = self.format.text(Quantity::Length, r.deviation);
            out.push(say("tc_off", off));
        }
        out.join("; ")
    }
}

/// Makes `def`, placed by the axes of the open sketch, a feature called `name`
/// and its edges elements of the sketch that follow it.
pub fn into_sketch(cx: &mut Cx, def: &TableCurve, name: &str) -> Result<(), &'static str> {
    let sketch = cx.active_sketch.ok_or("err_no_sketch")?;
    let plane = cx.sketch_plane(sketch).ok_or("err_no_sketch")?;
    let def = tc::on_sketch(&cx.doc, &cx.build, &final_body(&cx.build), sketch, def);
    let def = def.map_err(|e| e.key)?;
    let elements = |cx: &Cx, id: FeatureId| {
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let made = tc::table_curve(&cx.doc, &cx.build, &def, id, &body);
        wire_elements(&plane, &made.map_err(|e| e.key)?.0)
    };
    // What cannot be drawn in the plane is said before anything is made.
    elements(cx, FeatureId(0))?;
    cx.doc.checkpoint();
    let id = cx
        .doc
        .add(name, FeatureKind::TableCurve(Box::new(def.clone())));
    // The same curve again, with the names of the new feature.
    let elements = elements(cx, id)?;
    let role = match cx.element_mode {
        ElementRole::Axis => ElementRole::Standard,
        role => role,
    };
    if let Some(f) = cx.doc.feature_mut(id) {
        // The sketch shows it.
        f.hidden = true;
    }
    if let Some(s) = cx.doc.sketch_mut(sketch) {
        for (source, curve) in elements {
            s.add_linked(curve, role, LinkKind::Projection, source);
        }
    }
    cx.selection.clear();
    Ok(())
}

/// `3, 17 20` as the numbers of points.
fn numbers(text: &str) -> Option<Vec<usize>> {
    let parts = text.split(|c: char| c == ',' || c == ';' || c.is_whitespace());
    let mut out: Vec<usize> = parts
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().ok().filter(|n| *n > 0))
        .collect::<Option<_>>()?;
    out.sort_unstable();
    out.dedup();
    Some(out)
}

impl Command for TableCurveCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        tc::COMMANDS[usize::from(self.in_sketch)]
    }

    fn prompt(&self) -> &'static str {
        if self.data.text.trim().is_empty() {
            return "prompt_tc_table";
        }
        match self.active {
            _ if self.in_sketch => "prompt_tc_sketch",
            START => "prompt_tc_start",
            END => "prompt_tc_end",
            _ => "prompt_tc_plane",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.in_sketch && cx.active_sketch.is_none() {
            return Err("err_no_sketch");
        }
        Ok(Flow::Continue)
    }

    fn request(&self) -> Request {
        let filter = if self.active == PLANE {
            SelFilter::Plane
        } else {
            SelFilter::Direction
        };
        Request {
            pick: (!self.in_sketch).then_some(filter),
            point: false,
            dialog: true,
        }
    }

    fn multiline(&self, key: &str) -> bool {
        key == TEXT
    }

    fn fields(&self) -> Vec<Field> {
        let x = &self.data;
        let mut rows = Vec::new();
        let mut row = |key, value| rows.push(Field { key, value });
        let slot = |key: &'static str| FieldValue::Slot {
            filled: self.picks.iter().find(|p| p.0 == key).map(|p| p.1),
            active: self.active == key,
        };
        row(OPEN, FieldValue::Button { enabled: true });
        row(TEXT, FieldValue::Edit);
        if x.file.is_some() {
            row(FILE, FieldValue::Text);
            row(UNLINK, FieldValue::Button { enabled: true });
        }
        let columns = if self.in_sketch { 2 } else { 3 };
        for (key, column) in COLUMNS.into_iter().zip(x.columns).take(columns) {
            let value = FieldValue::Integer {
                value: column as i64,
                min: 0,
                max: 200,
            };
            row(key, value);
        }
        let selected = TableUnit::ALL.iter().position(|u| *u == x.unit);
        row(
            UNIT,
            FieldValue::Choice {
                options: TableUnit::OPTIONS,
                selected: selected.unwrap_or(1),
            },
        );
        row(HEADS, FieldValue::Bool(x.skip.is_none()));
        if let Some(skip) = x.skip {
            let value = FieldValue::Integer {
                value: skip as i64,
                min: 0,
                max: tc::MAX_POINTS as i64,
            };
            row(SKIP, value);
        }
        let selected = TableWay::ALL.iter().position(|w| *w == x.way);
        row(
            WAY,
            FieldValue::Choice {
                options: TableWay::OPTIONS,
                selected: selected.unwrap_or(0),
            },
        );
        if x.way == TableWay::Smoothed {
            row(TOLERANCE, FieldValue::Length(x.tolerance));
        }
        row(CLOSED, FieldValue::Bool(x.closed));
        if !self.in_sketch {
            row(SHEET, FieldValue::Bool(x.sheet.is_some()));
        }
        if let Some(sheet) = x.sheet {
            let whole = |value: u32, min, max| FieldValue::Integer {
                value: i64::from(value),
                min,
                max,
            };
            row(PER_ROW, whole(sheet.per_row, 0, tc::MAX_POINTS as i64));
            row(ROUND, FieldValue::Bool(sheet.closed));
            if x.way != TableWay::Lines {
                for (key, d) in DEGREE.into_iter().zip(sheet.degree) {
                    row(key, whole(d, 1, 9));
                }
            }
        } else if x.way != TableWay::Lines {
            row(CORNERS, FieldValue::Edit);
            row(BY_ANGLE, FieldValue::Bool(x.corner_angle.is_some()));
            if let Some(angle) = x.corner_angle {
                row(CORNER_ANGLE, FieldValue::Angle(angle));
            }
        }
        for key in self.boxes() {
            row(key, slot(key));
        }
        for (key, v) in AT.into_iter().zip(x.at).take(columns) {
            row(key, FieldValue::Length(v));
        }
        row(SCALE, FieldValue::Number(x.scale));
        row(ANGLE, FieldValue::Angle(x.angle));
        row(MIRROR, FieldValue::Bool(x.mirrored));
        if self.reading.is_some() {
            row(INFO, FieldValue::Text);
        }
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            TEXT => self.data.text.clone(),
            FILE => self.data.file.clone().unwrap_or_default(),
            CORNERS => {
                let numbers: Vec<String> = self.data.corners.iter().map(usize::to_string).collect();
                numbers.join(", ")
            }
            INFO => self.info(lang),
            _ => feature::note_text(key, NOTE, self.result.failure(), lang),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.format = cx.options.number_format();
        if !self.in_sketch && !self.boxes().contains(&self.active) {
            self.active = PLANE;
        }
        self.picks = self
            .boxes()
            .into_iter()
            .filter_map(|key| {
                let r = self.held(key)?;
                Some((key, crate::transformation::pick_of(cx, r)))
            })
            .collect();
        let made = self.outcome(cx);
        self.reading = made.made().map(|m| m.1);
        self.rubber.clear();
        let plane = cx.active_sketch.filter(|_| self.in_sketch);
        if let (Some(plane), Some((wire, _))) =
            (plane.and_then(|s| cx.sketch_plane(s)), made.made())
        {
            let elements = wire_elements(&plane, wire).unwrap_or_default();
            self.rubber = elements.into_iter().map(|e| e.1).collect();
        }
        self.result = made.map(|(b, _)| preview_mesh(&b.solid));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let x = &mut self.data;
        match (key, value) {
            (_, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    if let Some(slot) = self.slot(key) {
                        *slot = None;
                    }
                }
                if let Some(key) = self.boxes().into_iter().find(|k| *k == key && active) {
                    self.active = key;
                }
            }
            (_, FieldValue::Integer { value, .. }) => {
                let value = value.max(0) as usize;
                if let Some(k) = COLUMNS.iter().position(|c| *c == key) {
                    x.columns[k] = value;
                } else if key == SKIP {
                    x.skip = Some(value);
                } else if let Some(sheet) = &mut x.sheet {
                    let value = value.min(tc::MAX_POINTS) as u32;
                    if let Some(k) = DEGREE.iter().position(|d| *d == key) {
                        sheet.degree[k] = value.clamp(1, 9);
                    } else if key == PER_ROW {
                        sheet.per_row = value;
                    }
                }
            }
            (UNIT, FieldValue::Choice { selected, .. }) => {
                x.unit = TableUnit::ALL.get(selected).copied().unwrap_or_default();
            }
            (WAY, FieldValue::Choice { selected, .. }) => {
                x.way = TableWay::ALL.get(selected).copied().unwrap_or_default();
            }
            (HEADS, FieldValue::Bool(auto)) => {
                let heads = self.reading.map_or(0, |r| r.heads);
                x.skip = (!auto).then_some(x.skip.unwrap_or(heads));
            }
            (TOLERANCE, FieldValue::Length(v)) => x.tolerance = v,
            (CLOSED, FieldValue::Bool(b)) => x.closed = b,
            (SHEET, FieldValue::Bool(b)) => x.sheet = b.then(TableSheet::default),
            (ROUND, FieldValue::Bool(b)) => {
                if let Some(sheet) = &mut x.sheet {
                    sheet.closed = b;
                }
            }
            (BY_ANGLE, FieldValue::Bool(b)) => {
                x.corner_angle = b.then_some(x.corner_angle.unwrap_or(TURN));
            }
            (CORNER_ANGLE, FieldValue::Angle(v)) => x.corner_angle = Some(v),
            (SCALE, FieldValue::Number(v)) => x.scale = v,
            (ANGLE, FieldValue::Angle(v)) => x.angle = v,
            (MIRROR, FieldValue::Bool(b)) => x.mirrored = b,
            (_, FieldValue::Length(v)) => {
                if let Some(k) = AT.iter().position(|a| *a == key) {
                    x.at[k] = v;
                }
            }
            _ => {}
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            // Points typed over are the part's own: they follow no file.
            TEXT if text != self.data.text => self.data.take_text(text, None),
            FILE_ROW => {
                let (file, table) = text.split_once('\n').unwrap_or((text, ""));
                let file = (!file.is_empty()).then(|| file.to_owned());
                self.data.take_text(table, file);
            }
            CORNERS => self.data.corners = numbers(text).ok_or("err_tc_corner_text")?,
            _ => {}
        }
        if self.in_sketch {
            self.data.columns[2] = 0;
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            OPEN => cx.file_request = Some(FileRequest::Import),
            UNLINK => self.data.file = None,
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(r) = crate::transformation::reference_of(item) else {
            return Flow::Continue;
        };
        let body = final_body(&cx.build);
        let me = self.editing.unwrap_or(FeatureId(0));
        let fits = if self.active == PLANE {
            wf::plane(&cx.doc, &cx.build, &body, &r).map(|_| ())
        } else {
            crate::gsd_surface::direction(&cx.doc, &cx.build, &body, me, &r).map(|_| ())
        };
        if let Err(why) = fits {
            self.refused = Some(why.key);
            return Flow::Continue;
        }
        let active = self.active;
        if let Some(slot) = self.slot(active) {
            // The same element again leaves the box.
            *slot = (slot.as_ref() != Some(&r)).then_some(r);
        }
        if active == START {
            self.active = END;
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().filter(|_| !self.in_sketch).cloned()
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        self.rubber.clone()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome(cx).ready()?;
        if self.in_sketch {
            into_sketch(cx, &self.data, "Curve from Table")?;
        } else {
            let kind = FeatureKind::TableCurve(Box::new(self.data.clone()));
            feature::commit(cx, self.editing, "Curve from Table", kind);
        }
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::numbers;

    #[test]
    fn corners_are_read_as_people_write_them() {
        assert_eq!(numbers("17, 3;3  20"), Some(vec![3, 17, 20]));
        assert_eq!(numbers(""), Some(vec![]));
        assert_eq!(numbers("0"), None);
        assert_eq!(numbers("3 and 4"), None);
    }
}
