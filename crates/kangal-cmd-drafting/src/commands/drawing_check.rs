// SPDX-License-Identifier: AGPL-3.0-or-later
//! Check Dimensions (`drw_check_dimensions`, docs/design/shop-notes.md): what
//! has no size, what has two, what a typed value hides and what changed since
//! somebody last looked. A row chosen is marked on the sheet. What is ticked
//! and confirmed goes into the drawing with OK.

use super::drawing_dims::{dimension_at, previewed, PREVIEW_COLOR};
use super::drawing_edit::note_at;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelItem};
use crate::drawing::{self, Drawing, ItemId, View};
use crate::drawing_annot::{view_strokes, AnnotKind};
use crate::drawing_check::{check, Finding, Given, GivenSize};
use crate::drawing_dim as dd;
use crate::i18n::{tr, Lang};
use glam::DVec2;
use kangal_kernel::draw2d::{Pen, Prim, Stroke};

const LIST: &str = "f_drw_check_list";
const GIVEN: &str = "f_drw_check_given";
const NEXT: &str = "f_drw_check_next";
const TICK: &str = "f_drw_check_tick";
const CONFIRM: &str = "f_drw_check_confirm";
const CONFIRM_ALL: &str = "f_drw_check_confirm_all";
const BACK: &str = "f_drw_check_back";

/// The circle round a place that has no line, sheet mm.
const RING: f64 = 2.5;

#[derive(Default)]
pub struct CheckTool {
    /// The drawing with what was ticked and confirmed here.
    work: Drawing,
    found: Vec<Finding>,
    rows: Vec<String>,
    chosen: Option<usize>,
    given: Option<usize>,
}

fn said(key: &str, items: &[&str]) -> String {
    let start = tr(Lang::default(), key).to_owned();
    items.iter().fold(start, |t, s| t.replacen("{}", s, 1))
}

/// What thing `id` of the drawing is called in a row.
fn name(d: &Drawing, id: ItemId) -> String {
    if let Some(v) = d.annotation_view(id) {
        let words = v.words();
        let dim = v.dimensions.iter().find(|x| x.id == id);
        let note = v.annotations.iter().find(|a| a.id == id);
        let frame = v.gdt.iter().find(|n| n.id == id);
        return (dim.map(|x| x.label_with(words)))
            .or(note.map(|a| a.label()))
            .or(frame.map(|n| n.label()))
            .unwrap_or_default();
    }
    let tables = d.sheets.iter().flat_map(|s| &s.tables);
    let table = tables.into_iter().find(|t| t.id == id);
    table.map(|t| t.label()).unwrap_or_default()
}

fn view(d: &Drawing, id: ItemId) -> Option<&View> {
    d.view(id).map(|(_, v)| v)
}

fn row(d: &Drawing, f: &Finding) -> String {
    let mm = |id: ItemId, v: f64| view(d, id).map_or(String::new(), |w| w.words().length(v));
    let of = |id: ItemId| view(d, id).map_or(String::new(), |v| v.name.clone());
    match f {
        Finding::Lost { item } => said("drw_check_lost", &[&name(d, *item)]),
        Finding::Changed { was, now, .. } => said("drw_check_changed", &[now, was]),
        Finding::Typed {
            item,
            text,
            measured,
        } => {
            let words = d
                .annotation_view(*item)
                .map(View::words)
                .unwrap_or_default();
            let dim = d
                .annotation_view(*item)
                .and_then(|v| v.dimensions.iter().find(|x| x.id == *item));
            match (measured, dim) {
                (Some(_), Some(x)) => {
                    let mut own = x.clone();
                    own.value = None;
                    said("drw_check_typed", &[text, &own.label_with(words)])
                }
                _ => said("drw_check_typed_row", &[text]),
            }
        }
        Finding::NoPlace {
            view, mark, from, ..
        } => {
            let key = match mark[0] == mark[1] {
                true => "drw_check_no_place_point",
                false => "drw_check_no_place",
            };
            said(key, &[&of(*view), &mm(*view, *from)])
        }
        Finding::NoSize {
            view,
            radius,
            count,
            ..
        } => {
            let n = count.to_string();
            said("drw_check_no_size", &[&of(*view), &n, &mm(*view, *radius)])
        }
        Finding::Twice { items, off } => {
            let names: Vec<String> = items.iter().map(|i| name(d, *i)).collect();
            let all = names.join(", ");
            if *off > 0.0 {
                let off = crate::drafting_symbols::format_number(*off, 1e-4, '.');
                said("drw_check_off", &[&all, &off])
            } else {
                said("drw_check_twice", &[&all])
            }
        }
        Finding::Apart { item } => said("drw_check_apart", &[&name(d, *item)]),
        Finding::Unseen { item } => said("drw_check_unseen", &[&name(d, *item)]),
        Finding::Frame { item, wrong } => {
            let why = super::frame_rows::why(wrong, Lang::default()).join("; ");
            said("drw_check_frame", &[&name(d, *item), &why])
        }
    }
}

fn given_row(d: &Drawing, g: &Given) -> String {
    let words = d
        .views()
        .find(|v| v.source.as_deref() == Some(g.source.as_str()));
    let words = words.map(View::words).unwrap_or_default();
    match g.what {
        GivenSize::Radius(r) => said("drw_check_given_radius", &[&words.length(r)]),
        GivenSize::Place { along, at } => {
            let along = along.map(|x| crate::drafting_symbols::format_number(x, 0.01, '.'));
            let along = along.join(", ");
            said("drw_check_given_place", &[&words.length(at), &along])
        }
    }
}

impl CheckTool {
    fn look_again(&mut self, cx: &Cx) {
        self.found = check(&self.work, &cx.drawing);
        self.rows = self.found.iter().map(|f| row(&self.work, f)).collect();
        let last = self.found.len().checked_sub(1);
        self.chosen = self.chosen.and_then(|i| last.map(|l| i.min(l)));
        let last = self.work.given.len().checked_sub(1);
        self.given = self.given.and_then(|i| last.map(|l| i.min(l)));
    }

    fn now(&self) -> Option<&Finding> {
        self.found.get(self.chosen?)
    }

    fn has_changed(&self) -> bool {
        self.found
            .iter()
            .any(|f| matches!(f, Finding::Changed { .. }))
    }

    fn confirm(&mut self, only: Option<ItemId>) {
        let is = |id: ItemId| only.is_none_or(|o| o == id);
        for v in self.work.sheets.iter_mut().flat_map(|s| s.views.iter_mut()) {
            for d in v.dimensions.iter_mut().filter(|d| is(d.id)) {
                d.was = None;
            }
            for a in v.annotations.iter_mut().filter(|a| is(a.id)) {
                if let AnnotKind::HoleNote { was, .. } = &mut a.kind {
                    *was = None;
                }
            }
        }
    }
}

/// What stands for thing `id` on the active sheet of `d`.
fn strokes_of(d: &Drawing, id: ItemId) -> Vec<Stroke> {
    let sheet = d.active();
    for v in &sheet.views {
        if let Some(x) = v.dimensions.iter().find(|x| x.id == id) {
            return dd::dimension_strokes(v, x);
        }
        if let Some(a) = v.annotations.iter().find(|a| a.id == id) {
            return view_strokes(v, a);
        }
        if let Some(n) = v.gdt.iter().find(|n| n.id == id) {
            return dd::note_strokes(v, n);
        }
    }
    Vec::new()
}

impl Command for CheckTool {
    fn id(&self) -> &'static str {
        "drw_check_dimensions"
    }

    fn prompt(&self) -> &'static str {
        match self.found.is_empty() {
            true => "prompt_drw_check_none",
            false => "prompt_drw_check",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: true,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.work = cx.doc.drawing().ok_or("err_drw_no_drawing")?.clone();
        self.chosen = Some(0);
        self.look_again(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let list = |key, rows, selected| Field {
            key,
            value: FieldValue::List { rows, selected },
        };
        let button = |key| Field {
            key,
            value: FieldValue::Button { enabled: true },
        };
        if self.found.is_empty() && self.work.given.is_empty() {
            return vec![Field {
                key: LIST,
                value: FieldValue::Info("info_drw_check_none"),
            }];
        }
        let mut out = vec![list(LIST, self.found.len(), self.chosen)];
        if self.found.len() > 1 {
            out.push(button(NEXT));
        }
        if self.now().is_some_and(|f| f.given().is_some()) {
            out.push(button(TICK));
        }
        if matches!(self.now(), Some(Finding::Changed { .. })) {
            out.push(button(CONFIRM));
        }
        if self.has_changed() {
            out.push(button(CONFIRM_ALL));
        }
        if !self.work.given.is_empty() {
            out.push(list(GIVEN, self.work.given.len(), self.given));
            if self.given.is_some() {
                out.push(button(BACK));
            }
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let FieldValue::List { selected, .. } = value else {
            return;
        };
        match key {
            LIST => self.chosen = selected.filter(|i| *i < self.found.len()),
            GIVEN => self.given = selected.filter(|i| *i < self.work.given.len()),
            _ => {}
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let list = FieldValue::List {
            rows: 0,
            selected: row,
        };
        self.set_field(key, list);
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            LIST => self.rows.iter().map(ListRow::plain).collect(),
            GIVEN => {
                let all = self.work.given.iter();
                all.map(|g| ListRow::plain(given_row(&self.work, g)))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            NEXT => {
                let next = self.chosen.map_or(0, |i| i + 1);
                self.chosen = Some(next % self.found.len().max(1));
                return Ok(Flow::Continue);
            }
            TICK => {
                if let Some(g) = self.now().and_then(Finding::given).cloned() {
                    self.work.given.push(g);
                }
            }
            CONFIRM => {
                if let Some(Finding::Changed { item, .. }) = self.now() {
                    let item = *item;
                    self.confirm(Some(item));
                }
            }
            CONFIRM_ALL => self.confirm(None),
            BACK => {
                if let Some(i) = self.given.filter(|i| *i < self.work.given.len()) {
                    self.work.given.remove(i);
                }
            }
            _ => return Ok(Flow::Continue),
        }
        self.look_again(cx);
        Ok(Flow::Continue)
    }

    /// A click on a dimension or a note goes to what was found of it.
    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let id = (dimension_at(cx, p).map(|(_, id)| id)).or_else(|| note_at(cx, p));
        let of = |id| self.found.iter().position(|f| f.items().contains(&id));
        if let Some(i) = id.and_then(of) {
            self.chosen = Some(i);
        }
        Flow::Continue
    }

    fn sheet_preview(&self, cx: &Cx) -> Vec<Stroke> {
        let (Some(f), Some(d)) = (self.now(), cx.doc.drawing()) else {
            return Vec::new();
        };
        let pen = Pen {
            width: 0.7,
            color: PREVIEW_COLOR,
            ..Pen::default()
        };
        let (view, mark) = match f {
            Finding::NoPlace { view, mark, .. } => (*view, *mark),
            Finding::NoSize { view, at, .. } => (*view, [*at; 2]),
            f => {
                let all = f.items().into_iter().flat_map(|id| strokes_of(d, id));
                return previewed(all.collect());
            }
        };
        let Some(v) = d.active().views.iter().find(|v| v.id == view) else {
            return Vec::new();
        };
        let [a, b] = mark.map(|p| v.to_sheet(DVec2::from_array(p)));
        let ring = Stroke {
            prim: Prim::Circle {
                center: (a + b) / 2.0,
                radius: RING,
            },
            pen,
        };
        let line = Stroke {
            prim: Prim::Line { a, b },
            pen,
        };
        if a.distance(b) > 1e-9 {
            vec![line, ring]
        } else {
            vec![ring]
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(id) = self.now().and_then(|f| f.items().first().copied()) {
            cx.selection = vec![SelItem::Feature(drawing::item(id))];
        }
        let now = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        if *now != self.work {
            cx.doc.checkpoint();
            if let Some(d) = cx.doc.drawing_mut() {
                *d = std::mem::take(&mut self.work);
            }
        }
        Ok(Flow::Finish)
    }
}
