// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pipe Run (docs/design/pipes.md): corner points picked or typed, a class
//! with its sizes, what stands in the run, and the list of its parts.

mod tables;

use super::feature::{self, Outcome};
use crate::body::Body;
use crate::cable_bundle::Down;
use crate::command::{
    more_heading, number_text, Command, Cx, Field, FieldValue, FileRequest, Flow, Overlay, Pick,
    Request, SelFilter, SelItem, Sheet,
};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::pipe_run::{made, parts, worked, Finding, PipeCorners, PipePoint, PipeRun, Worked};
use crate::transformation::{item_of, pick_of, reference_of};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

/// The name of the feature in the tree.
const BASE: &str = "Pipe Run";

const POINTS: &str = "f_pipe_points";
const CLASS: &str = "f_pipe_class";
const ITEMS: &str = "f_pipe_items";
const PLACE: &str = "f_pipe_place";
const CORNERS: &str = "f_pipe_corners";
const RADIUS: &str = "f_pipe_radius";
const SUM: &str = "f_pipe_sum";
const CHECKS: &str = "f_pipe_checks";
const NOTE: &str = "f_pipe_state";
const PARTS: &str = "f_pipe_parts";
const HOLDERS: &str = "f_pipe_holders";

/// The tables and the button that takes the chosen row out of each.
const TABLES: [(&str, &str); 3] = [
    (POINTS, "f_pipe_remove_point"),
    (CLASS, "f_pipe_remove_size"),
    (ITEMS, "f_pipe_remove_item"),
];

const FLANGES: [&str; 2] = ["f_pipe_flange_first", "f_pipe_flange_last"];

const CORNER_KINDS: &[&str] = &["pipe_corner_long", "pipe_corner_short", "pipe_corner_bent"];

/// A bend begins with this many diameters.
const BEND: f64 = 3.0;

struct Computed {
    data: PipeRun,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<Solid>,
    worked: Option<Worked>,
}

/// The Pipe Run dialog; also used to redefine one.
#[derive(Default)]
pub struct PipeRunCommand {
    editing: Option<FeatureId>,
    data: PipeRun,
    /// The chosen point and the chosen item; the chosen size is that of the
    /// run.
    point: Option<usize>,
    item: Option<usize>,
    filled: Option<Pick>,
    /// The feature's name in the file it saves.
    name: String,
    computed: Option<Computed>,
}

impl PipeRunCommand {
    pub fn new() -> Self {
        PipeRunCommand {
            name: BASE.to_owned(),
            ..PipeRunCommand::default()
        }
    }

    pub fn edit(cx: &Cx, id: FeatureId, data: &PipeRun) -> Self {
        let name = cx.doc.feature(id).map(|f| f.name.clone());
        PipeRunCommand {
            editing: Some(id),
            data: data.clone(),
            name: name.unwrap_or_default(),
            ..PipeRunCommand::default()
        }
    }

    pub fn show_selection(&self, cx: &mut Cx) {
        let points = self.data.points.iter().enumerate();
        let shown = points.filter(|(i, _)| self.point.is_none_or(|c| c == *i));
        let held = shown.filter_map(|(_, p)| p.place.as_ref());
        cx.selection = held.filter_map(item_of).collect::<Vec<SelItem>>();
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn found(&self) -> Option<&Worked> {
        self.computed.as_ref()?.worked.as_ref()
    }

    /// The chosen row of a table and how many hold something.
    fn table(&self, key: &str) -> (Option<usize>, usize) {
        let d = &self.data;
        match key {
            POINTS => (self.point, d.points.len()),
            CLASS => {
                let name = d.row().map(|r| &r.name);
                let row = d.class.iter().position(|s| Some(&s.name) == name);
                (row, d.class.len())
            }
            _ => (self.item, d.items.len()),
        }
    }

    fn remove(&mut self, key: &str) {
        let (Some(row), count) = self.table(key) else {
            return;
        };
        if row >= count {
            return;
        }
        match key {
            POINTS => {
                self.data.points.remove(row);
                self.point = None;
            }
            CLASS => {
                self.data.class.remove(row);
                self.data.size.clear();
            }
            _ => {
                self.data.items.remove(row);
                self.item = None;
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
        let (doc, build, data, editing) = (&cx.doc, &cx.build, &self.data, self.editing);
        let mut solid = None;
        let found = worked(doc, build, data, editing, input.as_deref());
        let outcome = if data.points.len() < 2 {
            Outcome::Missing("err_pipe_points")
        } else if data.class.is_empty() {
            Outcome::Missing("err_pipe_no_class")
        } else {
            let tool = found.as_ref().map_err(Clone::clone).and_then(|w| {
                let tool = made(doc, build, data, w, editing)?;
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

    fn sum(&self) -> String {
        let Some(w) = self.found() else {
            return String::new();
        };
        let c = &w.walked.counts;
        let pieces: usize = w.walked.pieces.iter().map(|p| p.cut.len()).sum();
        let what = w.size.word().to_lowercase();
        let joints = if w.size.is_flat() { "joints" } else { "welds" };
        let mut out = format!(
            "{} mm; {pieces} {what}s, {} elbows, {} flanges, {} {joints}",
            number_text(w.walked.middle, 1),
            c.elbows,
            c.flanges,
            c.welds
        );
        if self.data.holders > 0.0 {
            out += &format!(", {} holders", w.held.holders.len());
        }
        out
    }

    fn corner(&self) -> usize {
        match self.data.corners {
            PipeCorners::Long => 0,
            PipeCorners::Short => 1,
            PipeCorners::Bent(_) => 2,
        }
    }
}

impl Command for PipeRunCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "pipe_run"
    }

    fn prompt(&self) -> &'static str {
        "prompt_pipe_run"
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn refined(&self) -> bool {
        let usual = PipeRun::default();
        let d = &self.data;
        d.give != usual.give || d.cover != 0.0 || d.saw != usual.saw || d.down != usual.down
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::RefPoint),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = Vec::new();
        let table = |rows: &mut Vec<Field>, at: usize| {
            let (key, remove) = TABLES[at];
            let (selected, filled) = self.table(key);
            let value = FieldValue::Table {
                rows: filled + 1,
                selected,
            };
            rows.push(row(key, value));
            if selected.is_some_and(|r| r < filled) {
                rows.push(row(remove, FieldValue::Button { enabled: true }));
            }
        };
        table(&mut rows, 0);
        rows.push(row(
            PLACE,
            FieldValue::Slot {
                filled: self.filled,
                active: true,
            },
        ));
        table(&mut rows, 1);
        rows.push(row(
            CORNERS,
            FieldValue::Choice {
                options: CORNER_KINDS,
                selected: self.corner(),
            },
        ));
        if let PipeCorners::Bent(r) = self.data.corners {
            rows.push(row(RADIUS, FieldValue::Length(r)));
        }
        for (key, on) in FLANGES.into_iter().zip(self.data.flanged) {
            rows.push(row(key, FieldValue::Bool(on)));
        }
        table(&mut rows, 2);
        rows.push(row("f_pipe_fall", FieldValue::Number(self.data.fall)));
        rows.push(row(HOLDERS, FieldValue::Length(self.data.holders)));
        if let Some(found) = self.found() {
            rows.push(row(SUM, FieldValue::Text));
            if !found.findings.is_empty() {
                rows.push(row(CHECKS, FieldValue::Text));
            }
            rows.push(row(PARTS, FieldValue::Button { enabled: true }));
        }
        rows.extend(feature::note_row(NOTE, self.outcome().failure()));
        rows.push(more_heading());
        let selected = Down::ALL.iter().position(|d| *d == self.data.down);
        rows.push(row(
            "f_pipe_down",
            FieldValue::Choice {
                options: super::cable_bundle::DOWNS,
                selected: selected.unwrap_or(0),
            },
        ));
        rows.push(row("f_pipe_give", FieldValue::Angle(self.data.give)));
        rows.push(row("f_pipe_cover", FieldValue::Length(self.data.cover)));
        rows.push(row("f_pipe_saw", FieldValue::Length(self.data.saw)));
        rows
    }

    fn sheet(&self, key: &str) -> Sheet {
        match key {
            POINTS => tables::points(&self.data, self.found()),
            CLASS => tables::class(&self.data),
            ITEMS => tables::items(&self.data),
            _ => Sheet::default(),
        }
    }

    fn takes_number(&self, key: &str, cell: Option<(usize, usize)>) -> bool {
        let Some((_, column)) = cell else {
            return false;
        };
        match key {
            POINTS => true,
            CLASS => matches!(column, 1..=10 | 13 | 14),
            _ => key == ITEMS && (1..=3).contains(&column),
        }
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        match key {
            POINTS => tables::set_point(&mut self.data, cell, text),
            CLASS => tables::set_class(&mut self.data, cell, text),
            ITEMS => tables::set_item(&mut self.data, cell, text),
            _ => Ok(()),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            POINTS => {
                tables::paste_points(&mut self.data, text)?;
                self.point = None;
            }
            // The run asks the new class for the same size.
            CLASS => tables::paste_class(&mut self.data, text)?,
            ITEMS => {
                tables::paste_items(&mut self.data, text)?;
                self.item = None;
            }
            _ => {}
        }
        Ok(())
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
        // The empty last row can be chosen too.
        self.point = self.point.filter(|r| *r <= self.data.points.len());
        self.item = self.item.filter(|r| *r <= self.data.items.len());
        let point = self.point.and_then(|r| self.data.points.get(r));
        let place = point.and_then(|p| p.place.as_ref());
        self.filled = place.map(|r| pick_of(cx, r));
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (POINTS, FieldValue::Table { selected, .. }) => self.point = selected,
            (ITEMS, FieldValue::Table { selected, .. }) => self.item = selected,
            (CLASS, FieldValue::Table { selected, .. }) => {
                let size = selected.and_then(|r| self.data.class.get(r));
                if let Some(size) = size {
                    self.data.size = size.name.clone();
                }
            }
            (PLACE, FieldValue::Slot { filled: None, .. }) => {
                let place = self.filled.is_some().then_some(self.point).flatten();
                if let Some(p) = place.and_then(|r| self.data.points.get_mut(r)) {
                    p.place = None;
                }
            }
            (CORNERS, FieldValue::Choice { selected, .. }) => {
                self.data.corners = match (selected, self.data.corners) {
                    (0, _) => PipeCorners::Long,
                    (1, _) => PipeCorners::Short,
                    (_, bent @ PipeCorners::Bent(_)) => bent,
                    _ => PipeCorners::Bent(BEND * self.data.row().map_or(0.0, |r| r.outer)),
                };
            }
            (RADIUS, FieldValue::Length(v)) => self.data.corners = PipeCorners::Bent(v),
            ("f_pipe_fall", FieldValue::Number(v)) => self.data.fall = v,
            (HOLDERS, FieldValue::Length(v)) => self.data.holders = v,
            ("f_pipe_give", FieldValue::Angle(v)) => self.data.give = v,
            ("f_pipe_cover", FieldValue::Length(v)) => self.data.cover = v,
            ("f_pipe_saw", FieldValue::Length(v)) => self.data.saw = v,
            ("f_pipe_down", FieldValue::Choice { selected, .. }) => {
                self.data.down = Down::ALL.get(selected).copied().unwrap_or_default();
            }
            (key, FieldValue::Bool(v)) => {
                if let Some(k) = FLANGES.iter().position(|f| *f == key) {
                    self.data.flanged[k] = v;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(r) = reference_of(item) else {
            return Flow::Continue;
        };
        match self.point.and_then(|r| self.data.points.get_mut(r)) {
            Some(p) if p.place.as_ref() == Some(&r) => p.place = None,
            Some(p) => p.place = Some(r),
            None => {
                self.point = None;
                self.data.points.push(PipePoint {
                    place: Some(r),
                    ..PipePoint::default()
                });
            }
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if let Some((table, _)) = TABLES.iter().find(|t| t.1 == key) {
            self.remove(table);
            return Ok(Flow::Continue);
        }
        if let (PARTS, Some(found)) = (key, self.found()) {
            let bytes = parts(&self.data, found).into_bytes();
            cx.file_request = Some(FileRequest::Export {
                name: format!("{} parts", self.name),
                extension: "csv",
                bytes,
            });
        }
        Ok(Flow::Continue)
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    fn preview_solid(&self) -> Option<&Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// The numbers of the points, a mark at every holder, and an exclamation
    /// mark where something is to be looked at.
    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        let Some(w) = self.found() else {
            return out;
        };
        for (i, at) in w.points.iter().enumerate() {
            out.points.push(*at);
            out.labels.push((*at, (i + 1).to_string()));
        }
        for h in &w.held.holders {
            let at = w.at(h.spot);
            out.points.push(at);
            out.labels.push((at, "H".to_owned()));
        }
        for f in &w.findings {
            out.points.push(f.at);
            out.labels.push((f.at, "  !".to_owned()));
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
        let kind = FeatureKind::PipeRun(Box::new(self.data.clone()));
        feature::commit(cx, self.editing, BASE, kind);
        Ok(Flow::Finish)
    }
}
