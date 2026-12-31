// SPDX-License-Identifier: AGPL-3.0-or-later
//! Limit View (`drw_limit_view`) and Broken-out Section
//! (`drw_breakout_view`), docs/design/drawing-views.md: a view is shown by
//! half, inside a circle or a drawn outline only; or inside such a region
//! the material in front is cut away. Both take the region from the same
//! rows (`region_rows.rs`).

use super::click_refusal::after_click;
use super::dim_rows::{choice, flag};
use super::region_rows::{RegionKind, RegionRows};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::drawing::{self, ItemId, View};
use crate::drawing_cut::region_meets;
use crate::drawing_session::try_reproject;
use crate::drawing_shape::{BreakLine, Limit, Opening, Region};
use crate::drawing_view as dv;
use glam::DVec2;
use kangal_kernel::draw2d::Stroke;
use kangal_kernel::hlr::HlrError;

const LIMITS: &[&str] = &[
    "drw_limit_none",
    "drw_limit_half",
    "drw_limit_circle",
    "drw_limit_outline",
];
const AREAS: &[&str] = &["drw_limit_outline", "drw_limit_circle", "drw_limit_half"];
const CUT_AT: &[&str] = &["drw_cut_axis", "drw_cut_depth"];
const OPENINGS: &str = "f_drw_openings";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    Limit,
    Open,
}

pub struct RegionCommand {
    does: Does,
    view: Option<ItemId>,
    region: RegionRows,
    hover: Option<DVec2>,
    /// Limit: the whole view is shown again.
    whole: bool,
    edge: bool,
    line: usize,
    /// Broken out: a depth from the front in place of the axis found.
    by_depth: bool,
    depth: f64,
    openings: Vec<Opening>,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl RegionCommand {
    pub fn limit() -> Self {
        Self::with(Does::Limit, RegionRows::new(RegionKind::Half, false))
    }

    pub fn breakout() -> Self {
        Self::with(Does::Open, RegionRows::new(RegionKind::Outline, true))
    }

    fn with(does: Does, region: RegionRows) -> Self {
        RegionCommand {
            does,
            view: None,
            region,
            hover: None,
            whole: false,
            edge: true,
            line: 0,
            by_depth: false,
            depth: 10.0,
            openings: Vec::new(),
            refused: None,
        }
    }

    fn take(&mut self, v: &View) {
        self.view = Some(v.id);
        self.openings = v.shape.openings.clone();
        self.region.clear();
        if self.does == Does::Limit {
            let line = BreakLine::ALL.iter().position(|l| *l == v.shape.line);
            self.line = line.unwrap_or(0);
            if let Some(l) = &v.shape.limit {
                self.region.show(&l.region);
                self.edge = !l.no_edge;
            }
        }
    }

    fn view_in<'a>(&self, cx: &'a Cx) -> Option<&'a View> {
        cx.doc.drawing()?.view(self.view?).map(|(_, v)| v)
    }

    /// The region given, when some of `v` is in it.
    fn region_of(&self, v: &View) -> Result<Region, &'static str> {
        let region = self.region.region()?;
        match dv::projected_box(v) {
            Some((lo, hi)) if !region_meets(&region, lo, hi) => Err("err_drw_region_beside"),
            _ => Ok(region),
        }
    }

    /// `v` as the dialog asks for it.
    fn changed(&self, v: &View) -> Result<View, &'static str> {
        let mut out = v.clone();
        if self.does == Does::Limit {
            out.shape.line = BreakLine::ALL[self.line];
            out.shape.limit = if self.whole {
                None
            } else {
                Some(Limit {
                    region: self.region_of(v)?,
                    no_edge: !self.edge,
                })
            };
            return Ok(out);
        }
        out.shape.openings = self.openings.clone();
        // OK without an outline only takes openings away.
        let removed = self.openings.len() < v.shape.openings.len();
        if !(removed && self.region.region().is_err()) {
            out.shape.openings.push(Opening {
                region: self.region_of(v)?,
                depth: self.by_depth.then_some(self.depth),
            });
        }
        Ok(out)
    }
}

/// What the user is told when a cut cannot be made.
pub(super) fn cut_error(e: &HlrError) -> &'static str {
    match e {
        HlrError::NoAxis(_) => "err_drw_no_axis",
        HlrError::Cut(_) => "err_drw_cut",
        HlrError::BadFrame | HlrError::Face(..) => "err_drw_not_projected",
    }
}

impl Command for RegionCommand {
    fn id(&self) -> &'static str {
        match self.does {
            Does::Limit => "drw_limit_view",
            Does::Open => "drw_breakout_view",
        }
    }

    fn prompt(&self) -> &'static str {
        match self.view {
            None => "prompt_drw_pick_view",
            Some(_) if self.whole => "prompt_drw_limit_none",
            Some(_) => self.region.prompt(),
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingView),
            point: self.view.is_some() && !self.whole,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        let item = |id| SelItem::Feature(drawing::item(id));
        self.view.map(item).into_iter().collect()
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_drw_view",
            value: FieldValue::Slot {
                filled: self.view.map(|id| Pick::Feature(drawing::item(id))),
                active: true,
            },
        }];
        if self.view.is_none() {
            return out;
        }
        if self.does == Does::Limit {
            let shown = match self.region.kind {
                _ if self.whole => 0,
                RegionKind::Half => 1,
                RegionKind::Circle => 2,
                RegionKind::Outline => 3,
            };
            out.push(choice("f_drw_limit", LIMITS, shown));
            if self.whole {
                return out;
            }
            self.region.fields(&mut out);
            out.push(more_heading());
            out.push(flag("f_drw_limit_edge", self.edge));
            out.push(choice("f_drw_break_line", BreakLine::KEYS, self.line));
            return out;
        }
        let area = match self.region.kind {
            RegionKind::Outline => 0,
            RegionKind::Circle => 1,
            RegionKind::Half => 2,
        };
        out.push(choice("f_drw_open_area", AREAS, area));
        self.region.fields(&mut out);
        out.push(choice("f_drw_cut_at", CUT_AT, usize::from(self.by_depth)));
        if self.by_depth {
            out.push(Field {
                key: "f_drw_open_depth",
                value: FieldValue::Length(self.depth),
            });
        }
        if !self.openings.is_empty() {
            out.push(Field {
                key: OPENINGS,
                value: FieldValue::List {
                    rows: self.openings.len(),
                    selected: None,
                },
            });
        }
        out
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_view", FieldValue::Slot { filled: None, .. }) => {
                self.view = None;
                self.region.clear();
            }
            ("f_drw_limit", FieldValue::Choice { selected, .. }) => {
                self.whole = selected == 0;
                match selected {
                    1 => self.region.take_kind(RegionKind::Half),
                    2 => self.region.take_kind(RegionKind::Circle),
                    3 => self.region.take_kind(RegionKind::Outline),
                    _ => {}
                }
            }
            ("f_drw_open_area", FieldValue::Choice { selected, .. }) => {
                let kinds = [RegionKind::Outline, RegionKind::Circle, RegionKind::Half];
                self.region.take_kind(kinds[selected.min(2)]);
            }
            ("f_drw_limit_edge", FieldValue::Bool(b)) => self.edge = b,
            ("f_drw_break_line", FieldValue::Choice { selected, .. }) => {
                self.line = selected.min(BreakLine::ALL.len() - 1)
            }
            ("f_drw_cut_at", FieldValue::Choice { selected, .. }) => self.by_depth = selected == 1,
            ("f_drw_open_depth", FieldValue::Length(v)) => self.depth = v,
            (OPENINGS, FieldValue::List { selected, .. }) => {
                self.select_row(cx, OPENINGS, selected)
            }
            (_, value) => self.region.set_field(key, value),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != OPENINGS {
            return Vec::new();
        }
        let n = |v: f64| crate::drafting_symbols::format_number(v, 0.01, '.');
        let row = |(i, o): (usize, &Opening)| {
            ListRow::plain(match o.depth {
                Some(d) => format!("{}: {} deep", i + 1, n(d)),
                None => format!("{}: through the axis", i + 1),
            })
        };
        self.openings.iter().enumerate().map(row).collect()
    }

    /// A click on an opening closes it again.
    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if let (OPENINGS, Some(i)) = (key, row.filter(|i| *i < self.openings.len())) {
            self.openings.remove(i);
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            if let Some((_, v)) = cx.doc.drawing().and_then(|d| d.view(f.0)) {
                self.take(v);
            }
        }
        Flow::Continue
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some(v) = self.view_in(cx) else {
            return Flow::Continue;
        };
        let q = v.from_sheet(p);
        if self.region.point(v, q) {
            // The click that closes the region makes it.
            let made = self.ok(cx);
            return after_click(&mut self.refused, made);
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn sheet_hover(&mut self, _cx: &Cx, p: DVec2) {
        self.hover = Some(p);
    }

    fn sheet_preview(&self, cx: &Cx) -> Vec<Stroke> {
        let v = self.view_in(cx).filter(|_| !self.whole);
        v.map_or_else(Vec::new, |v| self.region.preview(v, self.hover))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let v = self.view_in(cx).ok_or("err_drw_no_view")?;
        let mut new = self.changed(v)?;
        if new.shape == v.shape {
            return Ok(Flow::Finish);
        }
        if new.shape.openings != v.shape.openings {
            let open = v.source.as_deref().and_then(|s| cx.drawing.get(s));
            if open.is_none() {
                return Err("err_drw_source_closed");
            }
            try_reproject(&cx.drawing, &mut new).map_err(|e| cut_error(&e))?;
        }
        cx.doc.checkpoint();
        let id = new.id;
        if let Some(v) = cx.doc.drawing_mut().and_then(|d| d.view_mut(id)) {
            *v = new;
        }
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}
