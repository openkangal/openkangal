// SPDX-License-Identifier: AGPL-3.0-or-later
//! Interrupt Extension Line (`drw_dim_interrupt`, docs/design/drafting.md,
//! "Interrupted and moved dimensions"): two clicks on an extension line take
//! the stretch between them away; a click in the list puts one back.

use super::drawing_dims::{dimension_at, previewed};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::drawing::{self, ItemId, View};
use crate::drawing_dim::{self as dd, Dimension};
use crate::drawing_dim_gaps::{line_at, DimGap};
use glam::DVec2;
use kangal_kernel::draw2d::{Prim, Stroke};

const LIST: &str = "f_drw_dim_gaps";
/// A stretch shorter than this, paper mm, is a click that did not move.
const SHORTEST: f64 = 0.2;

#[derive(Default)]
pub struct InterruptDim {
    dim: Option<ItemId>,
    /// The extension line and where on it the stretch begins.
    begun: Option<(usize, f64)>,
    hover: Option<DVec2>,
    /// The stretches of the dimension, as of the last event.
    gaps: Vec<DimGap>,
}

fn dimension(cx: &Cx, id: ItemId) -> Option<(&View, &Dimension)> {
    let v = cx.doc.drawing()?.annotation_view(id)?;
    Some((v, v.dimensions.iter().find(|d| d.id == id)?))
}

/// The dimension of the active sheet with an extension line under `p`, one
/// of `first` before any other; the line and how far along it.
fn line_under(cx: &Cx, p: DVec2, first: Option<ItemId>) -> Option<(ItemId, usize, f64)> {
    if let Some((id, (v, d))) = first.and_then(|id| Some((id, dimension(cx, id)?))) {
        if let Some((k, along, _)) = line_at(v, d, p) {
            return Some((id, k, along));
        }
    }
    let views = &cx.doc.drawing()?.active().views;
    let all = views
        .iter()
        .flat_map(|v| v.dimensions.iter().map(move |d| (v, d)));
    let near = all.filter_map(|(v, d)| line_at(v, d, p).map(|(k, s, off)| (d.id, k, s, off)));
    near.min_by(|a, b| a.3.total_cmp(&b.3))
        .map(|(id, k, s, _)| (id, k, s))
}

impl InterruptDim {
    fn take(&mut self, cx: &Cx, id: ItemId) {
        self.dim = Some(id);
        self.begun = None;
        self.sync_gaps(cx);
    }

    fn sync_gaps(&mut self, cx: &Cx) {
        let found = self.dim.and_then(|id| dimension(cx, id));
        self.gaps = found.map(|(_, d)| d.gaps.clone()).unwrap_or_default();
    }

    /// The stretch from the first click to `p`.
    fn gap_to(&self, cx: &Cx, p: DVec2) -> Option<DimGap> {
        let (line, from) = self.begun?;
        let (v, d) = dimension(cx, self.dim?)?;
        let ray = *d.extension_rays(&v.fold()).get(line)?;
        let at = (p - v.position()) / v.scale;
        let to = (at - ray.from).dot(ray.dir);
        ((to - from).abs() * v.scale >= SHORTEST).then_some(DimGap { line, from, to })
    }

    /// Changes the stretches of the dimension, one undo step.
    fn change(&mut self, cx: &mut Cx, by: impl FnOnce(&mut Vec<DimGap>)) {
        let Some(id) = self.dim.filter(|id| dimension(cx, *id).is_some()) else {
            return;
        };
        cx.doc.checkpoint();
        let view = cx.doc.drawing_mut().and_then(|d| d.annotation_view_mut(id));
        if let Some(d) = view.and_then(|v| v.dimensions.iter_mut().find(|d| d.id == id)) {
            by(&mut d.gaps);
        }
        self.sync_gaps(cx);
    }
}

impl Command for InterruptDim {
    fn id(&self) -> &'static str {
        "drw_dim_interrupt"
    }

    fn prompt(&self) -> &'static str {
        if self.begun.is_some() {
            "prompt_drw_interrupt_end"
        } else {
            "prompt_drw_interrupt"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingDimension),
            point: true,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let item = |id| SelItem::Feature(drawing::item(id));
        self.dim.map(item).into_iter().collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.sync_gaps(cx);
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_drw_interrupted",
                value: FieldValue::Slot {
                    filled: self.dim.map(|id| Pick::Feature(drawing::item(id))),
                    active: true,
                },
            },
            Field {
                key: LIST,
                value: FieldValue::List {
                    rows: self.gaps.len(),
                    selected: None,
                },
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_drw_interrupted", FieldValue::Slot { filled: None, .. }) = (key, value) {
            *self = InterruptDim::default();
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LIST {
            return Vec::new();
        }
        let n = |v: f64| crate::drafting_symbols::format_number(v, 0.01, '.');
        let text = |g: &DimGap| {
            let (from, to) = (g.from.min(g.to), g.from.max(g.to));
            format!("Line {}: {} to {}", g.line + 1, n(from), n(to))
        };
        self.gaps.iter().map(|g| ListRow::plain(text(g))).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if let (LIST, Some(i)) = (key, row.filter(|i| *i < self.gaps.len())) {
            self.change(cx, |gaps| {
                gaps.remove(i);
            });
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            if dimension(cx, f.0).is_some() {
                self.take(cx, f.0);
            }
        }
        Flow::Continue
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if self.begun.is_some() {
            if let Some(gap) = self.gap_to(cx, p) {
                self.change(cx, |gaps| gaps.push(gap));
                self.begun = None;
            }
            return Flow::Continue;
        }
        if let Some((id, line, along)) = line_under(cx, p, self.dim) {
            self.take(cx, id);
            self.begun = Some((line, along));
        } else if let Some((_, id)) = dimension_at(cx, p) {
            self.take(cx, id);
        }
        Flow::Continue
    }

    fn sheet_hover(&mut self, _cx: &Cx, p: DVec2) {
        self.hover = Some(p);
    }

    /// The stretch that goes.
    fn sheet_preview(&self, cx: &Cx) -> Vec<Stroke> {
        let made = self.hover.and_then(|p| {
            let gap = self.gap_to(cx, p)?;
            let (v, d) = dimension(cx, self.dim?)?;
            let ray = *d.extension_rays(&v.fold()).get(gap.line)?;
            let at = |s: f64| v.position() + (ray.from + ray.dir * s) * v.scale;
            let (a, b) = (at(gap.from), at(gap.to));
            let pen = dd::view_style(1.0).thin;
            let prim = Prim::Line { a, b };
            Some(previewed(vec![Stroke { prim, pen }]))
        });
        made.unwrap_or_default()
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
