// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cable Bundle (docs/design/cable-bundles.md): points, runs and wires in
//! three tables, points picked in the view, and what comes of them.

pub(super) mod tables;

use super::feature::{self, Outcome};
use crate::body::Body;
use crate::cable_bundle::{
    flat, lengths, made, worked, BundleTape, CableBundle, Down, Finding, Worked,
};
use crate::command::{
    more_heading, number_text, Command, Cx, Field, FieldValue, FileRequest, Flow, Overlay, Pick,
    Request, SelFilter, SelItem, Sheet,
};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::transformation::{item_of, pick_of, reference_of};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

/// The name of the feature in the tree.
const BASE: &str = "Cable Bundle";

const PLACE: &str = "f_cable_place";
const DIRECTION: &str = "f_cable_direction";
const REVERSED: &str = "f_cable_reversed";
const DOWN: &str = "f_cable_down";
const TAPE: &str = "f_cable_tape";
const TAPE_THICK: &str = "f_cable_tape_thickness";
const TAPE_OVER: &str = "f_cable_tape_overlap";
const SUM: &str = "f_cable_sum";
const CHECKS: &str = "f_cable_checks";
const NOTE: &str = "f_cable_state";
const LENGTHS: &str = "f_cable_lengths";
const FLAT: &str = "f_cable_flat";
const FLAT_RADIUS: &str = "f_cable_flat_radius";

/// The tables and the button that takes the chosen row out of each.
const TABLES: [(&str, &str); 3] = [
    ("f_cable_points", "f_cable_remove_point"),
    ("f_cable_runs", "f_cable_remove_run"),
    ("f_cable_wires", "f_cable_remove_wire"),
];

/// In the order of [`Down::ALL`].
pub(super) const DOWNS: &[&str] = &[
    "cable_down_mz",
    "cable_down_z",
    "cable_down_my",
    "cable_down_y",
    "cable_down_mx",
    "cable_down_x",
    "cable_down_none",
];

/// A place that is bent too much.
const RED: [u8; 3] = [220, 40, 30];

struct Computed {
    data: CableBundle,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<Solid>,
    worked: Option<Worked>,
}

/// The Cable Bundle dialog; also used to redefine one.
#[derive(Default)]
pub struct CableBundleCommand {
    editing: Option<FeatureId>,
    data: CableBundle,
    /// The chosen row of each table.
    chosen: [Option<usize>; 3],
    /// The next pick gives a direction, not a place.
    directs: bool,
    filled: [Option<Pick>; 2],
    /// The feature's name in the files it saves.
    name: String,
    computed: Option<Computed>,
}

impl CableBundleCommand {
    pub fn new() -> Self {
        CableBundleCommand {
            name: BASE.to_owned(),
            ..CableBundleCommand::default()
        }
    }

    pub fn edit(cx: &Cx, id: FeatureId, data: &CableBundle) -> Self {
        let name = cx.doc.feature(id).map(|f| f.name.clone());
        CableBundleCommand {
            editing: Some(id),
            data: data.clone(),
            name: name.unwrap_or_default(),
            ..CableBundleCommand::default()
        }
    }

    pub fn show_selection(&self, cx: &mut Cx) {
        let points = self.data.points.iter().enumerate();
        let shown = points.filter(|(i, _)| self.chosen[0].is_none_or(|c| c == *i));
        let held = shown.flat_map(|(_, p)| [&p.place, &p.direction]).flatten();
        cx.selection = held.filter_map(item_of).collect::<Vec<SelItem>>();
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn found(&self) -> Option<&Worked> {
        self.computed.as_ref()?.worked.as_ref()
    }

    fn sheet_of(&self, table: usize) -> Sheet {
        let found = self.found();
        match table {
            0 => tables::points(&self.data, found),
            1 => tables::runs(&self.data, found),
            _ => tables::wires(&self.data, found),
        }
    }

    /// The number of rows that hold something.
    fn count(&self, table: usize) -> usize {
        let d = &self.data;
        [d.points.len(), d.runs.len(), d.wires.len()][table]
    }

    fn remove(&mut self, table: usize) {
        let row = self.chosen[table].take();
        let Some(row) = row.filter(|r| *r < self.count(table)) else {
            return;
        };
        match table {
            0 => {
                self.data.points.remove(row);
            }
            1 => {
                self.data.runs.remove(row);
            }
            _ => {
                self.data.wires.remove(row);
            }
        }
    }

    /// Brings the result up to date when the values or the body changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            c.data == self.data
                && match (&c.input, &input) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let given = (&cx.doc, &cx.build, &self.data, self.editing);
        let (doc, build, data, editing) = given;
        let body = input.as_deref();
        let mut solid = None;
        let found = worked(doc, build, data, editing, body);
        let outcome = if data.runs.is_empty() {
            Outcome::Missing("err_cable_no_run")
        } else {
            let tool = found.as_ref().map_err(Clone::clone).and_then(|w| {
                let tool = made(doc, data, w, editing)?;
                let note = feature::body_takes(cx, editing, BASE, true, "", &tool)?;
                Ok((tool, note.or_else(|| w.warning())))
            });
            Outcome::noted(tool).map(|made| {
                let mesh = preview_mesh(&made.solid);
                solid = Some(made.solid);
                mesh
            })
        };
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome,
            solid,
            worked: found.ok(),
        });
    }

    /// Length, mass and centre in one line.
    fn sum(&self) -> String {
        let Some(w) = self.found() else {
            return String::new();
        };
        let whole: f64 = w.runs.iter().map(|r| r.length).sum();
        let mut out = format!("{} mm", number_text(whole, 1));
        if let Some(tape) = w.tape() {
            out += &format!(", {} mm of tape", number_text(tape, 0));
        }
        if let Some((mass, at)) = w.mass {
            let at = at.to_array().map(|v| number_text(v, 1)).join("; ");
            out += &format!(", {} kg, ({at}) mm", number_text(mass, 4));
        }
        out
    }
}

impl Command for CableBundleCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "cable_bundle"
    }

    fn prompt(&self) -> &'static str {
        match self.directs {
            true => "prompt_cable_direction",
            false => "prompt_cable_bundle",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn refined(&self) -> bool {
        let usual = CableBundle::default();
        let d = &self.data;
        d.packing != usual.packing
            || d.stiffness != usual.stiffness
            || d.down != usual.down
            || d.tape.is_some()
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.directs {
                true => SelFilter::Direction,
                false => SelFilter::RefPoint,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = Vec::new();
        for (table, (key, remove)) in TABLES.into_iter().enumerate() {
            let filled = self.count(table);
            let selected = self.chosen[table];
            let value = FieldValue::Table {
                rows: filled + 1,
                selected,
            };
            rows.push(row(key, value));
            if selected.is_some_and(|r| r < filled) {
                rows.push(row(remove, FieldValue::Button { enabled: true }));
            }
            if table > 0 {
                continue;
            }
            rows.push(row(
                PLACE,
                FieldValue::Slot {
                    filled: self.filled[0],
                    active: !self.directs,
                },
            ));
            // A direction belongs to one point.
            if let Some(p) = selected.and_then(|r| self.data.points.get(r)) {
                rows.push(row(
                    DIRECTION,
                    FieldValue::Slot {
                        filled: self.filled[1],
                        active: self.directs,
                    },
                ));
                if p.direction.is_some() || p.along.is_some() {
                    rows.push(row(REVERSED, FieldValue::Bool(p.reversed)));
                }
            }
        }
        rows.push(row(
            "f_cable_bend",
            FieldValue::Number(self.data.least_bend),
        ));
        rows.push(row(
            "f_cable_allowance",
            FieldValue::Length(self.data.allowance),
        ));
        rows.push(row("f_cable_step", FieldValue::Length(self.data.step)));
        if let Some(found) = self.found() {
            rows.push(row(SUM, FieldValue::Text));
            if !found.findings.is_empty() {
                rows.push(row(CHECKS, FieldValue::Text));
            }
            rows.push(row(LENGTHS, FieldValue::Button { enabled: true }));
            rows.push(row(FLAT_RADIUS, FieldValue::Length(self.data.board_radius)));
            rows.push(row(FLAT, FieldValue::Button { enabled: true }));
        }
        rows.extend(feature::note_row(NOTE, self.outcome().failure()));
        rows.push(more_heading());
        rows.push(row(
            "f_cable_packing",
            FieldValue::Number(self.data.packing),
        ));
        let selected = Down::ALL.iter().position(|d| *d == self.data.down);
        rows.push(row(
            DOWN,
            FieldValue::Choice {
                options: DOWNS,
                selected: selected.unwrap_or(0),
            },
        ));
        rows.push(row(
            "f_cable_stiffness",
            FieldValue::Number(self.data.stiffness),
        ));
        let width = self.data.tape.map_or(0.0, |t| t.width);
        rows.push(row(TAPE, FieldValue::Length(width)));
        if let Some(t) = &self.data.tape {
            rows.push(row(TAPE_THICK, FieldValue::Length(t.thickness)));
            rows.push(row(TAPE_OVER, FieldValue::Number(t.overlap)));
        }
        rows
    }

    fn sheet(&self, key: &str) -> Sheet {
        let table = TABLES.iter().position(|t| t.0 == key);
        table.map_or_else(Sheet::default, |t| self.sheet_of(t))
    }

    fn takes_number(&self, key: &str, cell: Option<(usize, usize)>) -> bool {
        let table = TABLES.iter().position(|t| t.0 == key);
        matches!(
            (table, cell),
            (Some(0), Some((_, 1..=5))) | (Some(1), Some((_, 3..=5))) | (Some(2), Some((_, 3 | 4)))
        )
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        match TABLES.iter().position(|t| t.0 == key) {
            Some(0) => tables::set_point(&mut self.data, cell, text),
            Some(1) => tables::set_run(&mut self.data, cell, text),
            Some(_) => tables::set_wire(&mut self.data, cell, text),
            None => Ok(()),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let Some(table) = TABLES.iter().position(|t| t.0 == key) else {
            return Ok(());
        };
        self.chosen[table] = None;
        match table {
            0 => tables::paste_points(&mut self.data, text),
            1 => tables::paste_runs(&mut self.data, text),
            _ => tables::paste_wires(&mut self.data, text),
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            SUM => self.sum(),
            CHECKS => {
                let all = self.found().into_iter().flat_map(|w| &w.findings);
                let one = |f: &Finding| format!("{}: {}", tr(lang, f.key), f.what);
                all.map(one).collect::<Vec<_>>().join("\n")
            }
            _ => feature::note_text(key, NOTE, self.outcome().failure(), lang),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        for (table, chosen) in self.chosen.into_iter().enumerate() {
            // The empty last row can be chosen too.
            self.chosen[table] = chosen.filter(|r| *r <= self.count(table));
        }
        let point = self.chosen[0].and_then(|r| self.data.points.get(r));
        self.directs &= point.is_some();
        self.filled = point.map_or([None; 2], |p| {
            [&p.place, &p.direction].map(|r| r.as_ref().map(|r| pick_of(cx, r)))
        });
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let Some(table) = TABLES.iter().position(|t| t.0 == key) {
            if let FieldValue::Table { selected, .. } = value {
                self.chosen[table] = selected;
            }
            return;
        }
        let row = self.chosen[0];
        let point = row.and_then(|r| self.data.points.get_mut(r));
        match (key, value) {
            (PLACE, FieldValue::Slot { filled, active }) => {
                if let Some(p) = point.filter(|_| filled.is_none()) {
                    p.place = None;
                }
                self.directs &= !active;
            }
            (DIRECTION, FieldValue::Slot { filled, active }) => {
                if let Some(p) = point.filter(|_| filled.is_none()) {
                    p.direction = None;
                }
                self.directs = active;
            }
            (REVERSED, FieldValue::Bool(v)) => {
                if let Some(p) = point {
                    p.reversed = v;
                }
            }
            ("f_cable_bend", FieldValue::Number(v)) => self.data.least_bend = v,
            ("f_cable_allowance", FieldValue::Length(v)) => self.data.allowance = v,
            ("f_cable_step", FieldValue::Length(v)) => self.data.step = v,
            ("f_cable_packing", FieldValue::Number(v)) => self.data.packing = v,
            ("f_cable_stiffness", FieldValue::Number(v)) => self.data.stiffness = v,
            (FLAT_RADIUS, FieldValue::Length(v)) => self.data.board_radius = v,
            // A width of 0 takes the tape off.
            (TAPE, FieldValue::Length(v)) => {
                let old = self.data.tape.unwrap_or_default();
                self.data.tape = (v != 0.0).then_some(BundleTape { width: v, ..old });
            }
            (TAPE_THICK, FieldValue::Length(v)) => {
                if let Some(t) = &mut self.data.tape {
                    t.thickness = v;
                }
            }
            (TAPE_OVER, FieldValue::Number(v)) => {
                if let Some(t) = &mut self.data.tape {
                    t.overlap = v;
                }
            }
            (DOWN, FieldValue::Choice { selected, .. }) => {
                self.data.down = Down::ALL.get(selected).copied().unwrap_or_default();
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(r) = reference_of(item) else {
            return Flow::Continue;
        };
        let row = self.chosen[0].filter(|r| *r < self.data.points.len());
        if let Some(p) = row.and_then(|r| self.data.points.get_mut(r)) {
            let held = match self.directs {
                true => &mut p.direction,
                false => &mut p.place,
            };
            *held = if held.as_ref() == Some(&r) {
                None
            } else {
                Some(r)
            };
        } else {
            // Points picked one after the other make a run between each two.
            let before = self.data.points.last().map(|p| p.name.clone());
            let new = self.data.add_point();
            new.place = Some(r);
            let name = new.name.clone();
            self.chosen[0] = None;
            if let Some(before) = before {
                self.data.add_run(&before, &name);
            }
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if let Some(table) = TABLES.iter().position(|t| t.1 == key) {
            self.remove(table);
            return Ok(Flow::Continue);
        }
        let Some(found) = self.found() else {
            return Ok(Flow::Continue);
        };
        let (what, extension, text) = match key {
            LENGTHS => ("lengths", "csv", lengths(&self.data, found)),
            FLAT => {
                let root = self.chosen[0].unwrap_or(0);
                ("flat", "svg", flat(&self.data, found, root)?)
            }
            _ => return Ok(Flow::Continue),
        };
        cx.file_request = Some(FileRequest::Export {
            name: format!("{} {what}", self.name),
            extension,
            bytes: text.into_bytes(),
        });
        Ok(Flow::Continue)
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    fn preview_solid(&self) -> Option<&Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// The names of the points, and in red where a run is bent too much.
    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        let Some(w) = self.found() else {
            return out;
        };
        for (p, (at, _)) in self.data.points.iter().zip(&w.points) {
            out.points.push(*at);
            out.labels.push((*at, p.name.clone()));
        }
        for run in &w.runs {
            let least = self.data.least_bend * run.diameter;
            let radii = run.line.radii();
            for (piece, r) in run.line.points.windows(2).zip(radii.windows(2)) {
                if r[0].min(r[1]) < least {
                    out.coloured.push(([piece[0], piece[1]], RED));
                }
            }
        }
        out
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        !self.data.points.is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        let kind = FeatureKind::CableBundle(Box::new(self.data.clone()));
        feature::commit(cx, self.editing, BASE, kind);
        Ok(Flow::Finish)
    }
}
