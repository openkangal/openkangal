// SPDX-License-Identifier: AGPL-3.0-or-later
//! Line Up (`drw_line_up`) and Copy Format (`drw_copy_format`) of
//! dimensions (docs/design/product-drawing-options.md): the first one
//! clicked stays or gives its format, the others follow it. What is
//! clicked again is taken out. Line Up also puts all lengths of a view in
//! rows round it.

use super::dim_rows::{choice, flag};
use super::drawing_dims::dimension_at;
use super::{kept_rows, view_place};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::drawing::{self, ItemId};
use crate::drawing_dim::Dimension;
use crate::drawing_dim_arrange as arrange;
use crate::drawing_generate::Ground;
use glam::DVec2;

/// The dimensions clicked, all of the active sheet.
#[derive(Default)]
struct Dims(Vec<ItemId>);

fn stored(cx: &Cx, id: ItemId) -> Option<(ItemId, f64, &Dimension)> {
    let v = cx.doc.drawing()?.annotation_view(id)?;
    let x = v.dimensions.iter().find(|x| x.id == id)?;
    Some((v.id, v.scale, x))
}

impl Dims {
    /// Adds `id`, or takes it out when it is in already.
    fn toggle(&mut self, id: ItemId) {
        match self.0.iter().position(|i| *i == id) {
            Some(i) => drop(self.0.remove(i)),
            None => self.0.push(id),
        }
    }

    fn clicked(cx: &Cx, item: &SelItem) -> Option<ItemId> {
        match item {
            SelItem::Feature(f) => stored(cx, f.0).map(|_| f.0),
            _ => None,
        }
    }

    fn fields(&self, first: &'static str) -> Vec<Field> {
        let shown = self.0.first().map(|id| Pick::Feature(drawing::item(*id)));
        vec![
            Field {
                key: first,
                value: FieldValue::Slot {
                    filled: shown,
                    active: true,
                },
            },
            Field {
                key: "f_drw_dim_count",
                value: FieldValue::Count(self.0.len().saturating_sub(1)),
            },
        ]
    }

    fn held(&self) -> Vec<SelItem> {
        let item = |id: &ItemId| SelItem::Feature(drawing::item(*id));
        self.0.iter().map(item).collect()
    }

    fn write(cx: &mut Cx, changed: Vec<Dimension>) {
        if changed.is_empty() {
            return;
        }
        cx.doc.checkpoint();
        let Some(d) = cx.doc.drawing_mut() else {
            return;
        };
        for new in changed {
            let view = d.annotation_view_mut(new.id);
            let old = view.and_then(|v| v.dimensions.iter_mut().find(|x| x.id == new.id));
            if let Some(old) = old {
                *old = new;
            }
        }
    }
}

fn request() -> Request {
    Request {
        pick: Some(SelFilter::DrawingDimension),
        point: true,
        dialog: true,
    }
}

// ---- Line Up ---------------------------------------------------------------------------

/// The ways of Line Up: after the first one, or rows round the view.
const WAYS: &[&str] = &["drw_lineup_first", "drw_lineup_rows"];

#[derive(Default)]
pub struct LineUp {
    dims: Dims,
    /// All in rows round their view.
    rows: bool,
    /// The views of the sheet with lengths, and the one chosen (none: all).
    views: Vec<(ItemId, String)>,
    view: Option<usize>,
    /// Paper mm between neighbours; 0: all on the line of the first.
    step: f64,
    refused: Option<&'static str>,
}

impl LineUp {
    pub fn new() -> Self {
        Self::default()
    }

    fn take(&mut self, cx: &Cx, id: ItemId) {
        self.refused = None;
        let (Some((view, _, x)), first) = (stored(cx, id), self.dims.0.first()) else {
            return;
        };
        let fit = match first.and_then(|f| stored(cx, *f)) {
            // In rows each goes round its own view.
            _ if self.rows => arrange::fits(x, x),
            Some((v, _, _)) if v != view => Err("err_drw_lineup_direction"),
            Some((_, _, f)) => arrange::fits(f, x),
            None => arrange::fits(x, x),
        };
        match fit {
            Ok(()) => self.dims.toggle(id),
            Err(key) => self.refused = Some(key),
        }
    }
}

impl LineUp {
    /// OK for the rows: every length of the view, or only those clicked.
    fn tidy(&self, cx: &mut Cx) -> Result<(), &'static str> {
        let sheet = cx.doc.drawing().ok_or("err_drw_no_dim")?.active();
        let mut ground = Ground::on(sheet, view_place::taken(sheet, &cx.drawing, &[]));
        let spacing = crate::settings::spacing(cx);
        let only = &self.dims.0;
        let chosen = self.view.and_then(|i| self.views.get(i)).map(|v| v.0);
        let (mut changed, mut left, mut some) = (Vec::new(), 0, false);
        for v in &sheet.views {
            let concerned = match only.as_slice() {
                [] => chosen.is_none_or(|c| c == v.id),
                ids => v.dimensions.iter().any(|d| ids.contains(&d.id)),
            };
            if !concerned {
                continue;
            }
            some |= v.dimensions.iter().any(|d| d.linear_frame().is_some());
            let tidied = arrange::tidy(v, only, spacing, &mut ground);
            changed.extend(tidied.moved);
            left += tidied.left.len();
        }
        if !some {
            return Err("err_drw_lineup_none");
        }
        Dims::write(cx, changed);
        if left > 0 {
            cx.note = Some(("note_drw_lineup_left", left.to_string()));
        }
        Ok(())
    }
}

impl Command for LineUp {
    fn id(&self) -> &'static str {
        "drw_line_up"
    }

    fn prompt(&self) -> &'static str {
        if self.rows {
            "prompt_drw_lineup_rows"
        } else {
            "prompt_drw_line_up"
        }
    }

    fn request(&self) -> Request {
        request()
    }

    fn held(&self) -> Vec<SelItem> {
        self.dims.held()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // What is selected comes as picks next (`Session::run`).
        kept_rows::recall(cx, self, &["f_drw_lineup_step"]);
        if let Some(d) = cx.doc.drawing() {
            let lengths =
                |v: &&drawing::View| v.dimensions.iter().any(|d| d.linear_frame().is_some());
            let views = d.active().views.iter().filter(lengths);
            self.views = views.map(|v| (v.id, v.name.clone())).collect();
            // A view selected before is the one to put in order.
            let selected = |id: ItemId| cx.selection.contains(&SelItem::Feature(drawing::item(id)));
            self.view = self.views.iter().position(|v| selected(v.0));
            self.rows = self.view.is_some();
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![choice("f_drw_lineup_way", WAYS, usize::from(self.rows))];
        if self.rows {
            out.push(Field {
                key: "f_drw_lineup_view",
                value: FieldValue::List {
                    rows: 1 + self.views.len(),
                    selected: Some(self.view.map_or(0, |i| i + 1)),
                },
            });
            out.push(Field {
                key: "f_drw_lineup_only",
                value: FieldValue::Count(self.dims.0.len()),
            });
            return out;
        }
        out.extend(self.dims.fields("f_drw_lineup_stays"));
        out.push(Field {
            key: "f_drw_lineup_step",
            value: FieldValue::Length(self.step),
        });
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_lineup_stays", FieldValue::Slot { filled: None, .. }) => self.dims.0.clear(),
            ("f_drw_lineup_step", FieldValue::Length(v)) if v >= 0.0 => self.step = v,
            ("f_drw_lineup_way", FieldValue::Choice { selected, .. }) => {
                let rows = selected == 1;
                if rows != self.rows {
                    self.rows = rows;
                    self.dims.0.clear();
                }
            }
            _ => {}
        }
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let row = |key, text| ListRow {
            key,
            items: Vec::new(),
            text,
        };
        let views = self
            .views
            .iter()
            .map(|(_, name)| row("", Some(name.clone())));
        std::iter::once(row("drw_lineup_all", None))
            .chain(views)
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if let ("f_drw_lineup_view", Some(row)) = (key, row) {
            self.view = row.checked_sub(1).filter(|i| *i < self.views.len());
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(id) = Dims::clicked(cx, item) {
            self.take(cx, id);
        }
        Flow::Continue
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if let Some((_, id)) = dimension_at(cx, p) {
            self.take(cx, id);
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.rows {
            self.tidy(cx)?;
            return Ok(Flow::Finish);
        }
        let [first, others @ ..] = self.dims.0.as_slice() else {
            return Err("err_drw_no_dim");
        };
        if others.is_empty() {
            return Err("err_drw_lineup_few");
        }
        let (_, scale, first) = stored(cx, *first).ok_or("err_drw_no_dim")?;
        let step = self.step / scale;
        let mut changed = Vec::new();
        for (k, id) in others.iter().enumerate() {
            let (_, _, x) = stored(cx, *id).ok_or("err_drw_no_dim")?;
            let at = arrange::place(first, x, k + 1, step).ok_or("err_drw_lineup_kind")?;
            if at.distance(x.at()) > 1e-9 {
                let mut new = x.clone();
                new.at = at.to_array();
                changed.push(new);
            }
        }
        Dims::write(cx, changed);
        kept_rows::remember(cx, self, &["f_drw_lineup_step"]);
        Ok(Flow::Finish)
    }
}

// ---- Copy Format -----------------------------------------------------------------------

#[derive(Default)]
pub struct CopyFormat {
    dims: Dims,
    tolerance: bool,
}

impl CopyFormat {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Command for CopyFormat {
    fn id(&self) -> &'static str {
        "drw_copy_format"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_copy_format"
    }

    fn request(&self) -> Request {
        request()
    }

    fn held(&self) -> Vec<SelItem> {
        self.dims.held()
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = self.dims.fields("f_drw_format_from");
        out.push(flag("f_drw_format_tolerance", self.tolerance));
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_format_from", FieldValue::Slot { filled: None, .. }) => self.dims.0.clear(),
            ("f_drw_format_tolerance", FieldValue::Bool(b)) => self.tolerance = b,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(id) = Dims::clicked(cx, item) {
            self.dims.toggle(id);
        }
        Flow::Continue
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if let Some((_, id)) = dimension_at(cx, p) {
            self.dims.toggle(id);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let [first, others @ ..] = self.dims.0.as_slice() else {
            return Err("err_drw_no_dim");
        };
        if others.is_empty() {
            return Err("err_drw_lineup_few");
        }
        let (_, _, from) = stored(cx, *first).ok_or("err_drw_no_dim")?;
        let mut changed = Vec::new();
        for id in others {
            let (_, _, x) = stored(cx, *id).ok_or("err_drw_no_dim")?;
            let mut new = x.clone();
            new.look = from.look;
            new.arrow = from.arrow;
            if self.tolerance {
                new.tolerance = from.tolerance.clone();
            }
            if new != *x {
                changed.push(new);
            }
        }
        Dims::write(cx, changed);
        Ok(Flow::Finish)
    }
}
