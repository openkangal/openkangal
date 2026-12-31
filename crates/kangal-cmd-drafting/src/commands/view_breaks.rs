// SPDX-License-Identifier: AGPL-3.0-or-later
//! Broken View (`drw_break_view`, docs/design/drawing-views.md): stretches
//! of a long part are taken out of its view and what is left moves together.
//! Two clicks take a stretch out; more pairs take out more, and a click on a
//! row of the list puts one back. A part that lies aslant is broken along
//! itself: the direction is typed or taken from an edge. Dimensions keep the
//! true lengths.

use super::dim_rows::{choice, flag};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::drawing::{self, ItemId, View};
use crate::drawing_shape::{BreakAxis, BreakLine, ViewBreak, BREAK_GAP};
use crate::drawing_view as dv;
use glam::DVec2;
use kangal_kernel::draw2d::{Pen, Prim, Stroke};

const LIST: &str = "f_drw_breaks";
const TURN: &str = "f_drw_break_turn";
const ALONG: &str = "f_drw_break_along";

#[derive(Default)]
pub struct BreakView {
    view: Option<ItemId>,
    breaks: Vec<ViewBreak>,
    axis: BreakAxis,
    /// How far the axes are turned from the view's, degrees.
    turn: f64,
    /// The next click takes that from an edge.
    aims: bool,
    /// The stretch being given.
    from: f64,
    to: f64,
    /// Its first side was clicked.
    begun: bool,
    gap: f64,
    line: usize,
    /// The views lined up with it are broken alike.
    in_line: bool,
    hover: Option<DVec2>,
}

impl BreakView {
    pub fn new() -> Self {
        BreakView {
            gap: BREAK_GAP,
            ..Self::default()
        }
    }

    fn take(&mut self, v: &View) {
        self.view = Some(v.id);
        self.breaks = v.shape.breaks.clone();
        self.gap = v.shape.gap.unwrap_or(BREAK_GAP);
        self.line = BreakLine::ALL
            .iter()
            .position(|l| *l == v.shape.line)
            .unwrap_or(0);
        (self.turn, self.aims) = (v.shape.turn, false);
        self.begun = false;
        (self.from, self.to) = (0.0, 0.0);
        // A long part is broken across its length.
        if let Some((lo, hi)) = self.extent(v) {
            let size = hi - lo;
            self.axis = if size.y > size.x {
                BreakAxis::Y
            } else {
                BreakAxis::X
            };
        }
    }

    /// The box of `v` along the axes of the breaks.
    fn extent(&self, v: &View) -> Option<(DVec2, DVec2)> {
        dv::turned_box(v, self.turn.to_radians())
    }

    /// The direction of the edge of `v` at `p` (sheet mm) becomes that of
    /// the width.
    fn aim(&mut self, cx: &Cx, p: DVec2) {
        let edge = super::drawing_dims::edge_at(cx, p, self.view);
        let Some((a, b)) = edge.and_then(|(_, r, _)| r.line()) else {
            return;
        };
        let turn = (b - a).to_angle().to_degrees();
        // The same line read from left to right, and a clean number where
        // the edge is level or upright.
        let turn = turn - 180.0 * (turn / 180.0).round();
        self.turn = (turn * 1e6).round() / 1e6 + 0.0;
        self.axis = BreakAxis::X;
        (self.aims, self.begun) = (false, false);
    }

    fn along(&self, p: DVec2) -> f64 {
        let p = DVec2::from_angle(-self.turn.to_radians()).rotate(p);
        match self.axis {
            BreakAxis::X => p.x,
            BreakAxis::Y => p.y,
        }
    }

    /// Adds the stretch given, if one is.
    fn add(&mut self) {
        if (self.to - self.from).abs() > 1e-9 {
            self.breaks.push(ViewBreak {
                axis: self.axis,
                from: self.from.min(self.to),
                to: self.from.max(self.to),
            });
        }
        (self.from, self.to, self.begun) = (0.0, 0.0, false);
    }

    /// Does every break take something out of `v`, and leave its ends?
    fn check(&self, v: &View) -> Result<(), &'static str> {
        let Some((lo, hi)) = self.extent(v) else {
            return Ok(());
        };
        for b in &self.breaks {
            let (lo, hi) = match b.axis {
                BreakAxis::X => (lo.x, hi.x),
                BreakAxis::Y => (lo.y, hi.y),
            };
            if b.to <= lo || b.from >= hi {
                return Err("err_drw_break_beside");
            }
            if b.from <= lo || b.to >= hi {
                return Err("err_drw_break_end");
            }
        }
        Ok(())
    }
}

/// Are `a` and `b` lined up on paper so that a break of `a` along `axis`
/// must be in `b` too: the same direction of the part, at the same place?
fn lined_up(a: &View, b: &View, axis: BreakAxis) -> bool {
    let (fa, fb) = (a.frame.view_frame(), b.frame.view_frame());
    let (ua, ub, pa, pb) = match axis {
        BreakAxis::X => (fa.x, fb.x, a.position[0], b.position[0]),
        BreakAxis::Y => (fa.y, fb.y, a.position[1], b.position[1]),
    };
    a.source == b.source
        && a.scale == b.scale
        && (ua - ub).length() < 1e-9
        && (fa.origin - fb.origin).dot(ua).abs() < 1e-6
        && (pa - pb).abs() < 1e-6
}

impl Command for BreakView {
    fn id(&self) -> &'static str {
        "drw_break_view"
    }

    fn prompt(&self) -> &'static str {
        match (self.view, self.begun) {
            (None, _) => "prompt_drw_pick_view",
            _ if self.aims => "prompt_drw_break_along",
            (_, false) => "prompt_drw_break_from",
            (_, true) => "prompt_drw_break_to",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingView),
            point: self.view.is_some(),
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
        let length = |key, v| Field {
            key,
            value: FieldValue::Length(v),
        };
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
        out.extend([
            choice("f_drw_break_axis", BreakAxis::KEYS, self.axis as usize),
            length("f_drw_break_from", self.from),
            length("f_drw_break_to", self.to),
            Field {
                key: LIST,
                value: FieldValue::List {
                    rows: self.breaks.len(),
                    selected: None,
                },
            },
            more_heading(),
            length("f_drw_break_gap", self.gap),
            choice("f_drw_break_line", BreakLine::KEYS, self.line),
            Field {
                key: TURN,
                value: FieldValue::Angle(self.turn),
            },
            Field {
                key: ALONG,
                value: FieldValue::Button {
                    enabled: !self.aims,
                },
            },
        ]);
        // Aslant, no other view shows the part the same way.
        if self.turn == 0.0 {
            out.push(flag("f_drw_break_in_line", self.in_line));
        }
        out
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_view", FieldValue::Slot { filled: None, .. }) => self.view = None,
            ("f_drw_break_axis", FieldValue::Choice { selected, .. }) => {
                self.axis = [BreakAxis::X, BreakAxis::Y][selected.min(1)];
                self.begun = false;
            }
            ("f_drw_break_from", FieldValue::Length(v)) => self.from = v,
            ("f_drw_break_to", FieldValue::Length(v)) => self.to = v,
            ("f_drw_break_gap", FieldValue::Length(v)) => self.gap = v.max(0.0),
            ("f_drw_break_line", FieldValue::Choice { selected, .. }) => {
                self.line = selected.min(BreakLine::ALL.len() - 1)
            }
            ("f_drw_break_in_line", FieldValue::Bool(b)) => self.in_line = b,
            (TURN, FieldValue::Angle(v)) if v.is_finite() => {
                (self.turn, self.begun) = (v, false);
            }
            (LIST, FieldValue::List { selected, .. }) => self.select_row(cx, LIST, selected),
            _ => {}
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == ALONG {
            self.aims = true;
        }
        Ok(Flow::Continue)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LIST {
            return Vec::new();
        }
        let n = |v: f64| crate::drafting_symbols::format_number(v, 0.01, '.');
        let text = |b: &ViewBreak| {
            let axis = match b.axis {
                BreakAxis::X => "X",
                BreakAxis::Y => "Y",
            };
            format!("{axis} {} to {}", n(b.from), n(b.to))
        };
        self.breaks
            .iter()
            .map(|b| ListRow::plain(text(b)))
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if let (LIST, Some(i)) = (key, row.filter(|i| *i < self.breaks.len())) {
            self.breaks.remove(i);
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
        if self.aims {
            self.aim(cx, p);
            return Flow::Continue;
        }
        let Some((_, v)) = self.view.and_then(|id| cx.doc.drawing()?.view(id)) else {
            return Flow::Continue;
        };
        let at = self.along(v.from_sheet(p));
        if self.begun {
            self.to = at;
            self.add();
        } else {
            self.from = at;
            self.to = at;
            self.begun = true;
        }
        Flow::Continue
    }

    fn sheet_hover(&mut self, _cx: &Cx, p: DVec2) {
        self.hover = Some(p);
    }

    /// The sides of the stretch being given, across the view.
    fn sheet_preview(&self, cx: &Cx) -> Vec<Stroke> {
        let Some((_, v)) = self.view.and_then(|id| cx.doc.drawing()?.view(id)) else {
            return Vec::new();
        };
        let Some((lo, hi)) = self.extent(v).filter(|_| !self.aims) else {
            return Vec::new();
        };
        let back = DVec2::from_angle(self.turn.to_radians());
        let across = |s: f64| {
            let (a, b) = match self.axis {
                BreakAxis::X => (DVec2::new(s, lo.y), DVec2::new(s, hi.y)),
                BreakAxis::Y => (DVec2::new(lo.x, s), DVec2::new(hi.x, s)),
            };
            Stroke {
                prim: Prim::Line {
                    a: v.to_sheet(back.rotate(a)),
                    b: v.to_sheet(back.rotate(b)),
                },
                pen: Pen::default(),
            }
        };
        let now = self.hover.map(|p| self.along(v.from_sheet(p)));
        let first = self.begun.then_some(self.from);
        super::drawing_dims::previewed(first.into_iter().chain(now).map(across).collect())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.view.ok_or("err_drw_no_view")?;
        self.add();
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let (_, v) = d.view(id).ok_or("err_drw_no_view")?;
        if let Err(e) = self.check(v) {
            self.breaks.pop();
            return Err(e);
        }
        let mut shape = v.shape.clone();
        shape.breaks = self.breaks.clone();
        // With no break there is nothing to be aslant.
        shape.turn = if self.breaks.is_empty() {
            0.0
        } else {
            self.turn
        };
        shape.gap = Some(self.gap).filter(|g| *g != BREAK_GAP);
        shape.line = BreakLine::ALL[self.line];
        let mut others: Vec<(ItemId, BreakAxis)> = Vec::new();
        if self.in_line && self.turn == 0.0 {
            for o in d.views().filter(|o| o.id != id) {
                for axis in [BreakAxis::X, BreakAxis::Y] {
                    if lined_up(v, o, axis) {
                        others.push((o.id, axis));
                    }
                }
            }
        }
        if shape == v.shape && others.is_empty() {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        for (o, axis) in others {
            let Some(o) = d.view_mut(o) else {
                continue;
            };
            o.shape.breaks.retain(|b| b.axis != axis);
            let of = shape.breaks.iter().filter(|b| b.axis == axis);
            o.shape.breaks.extend(of.copied());
            (o.shape.gap, o.shape.line) = (shape.gap, shape.line);
        }
        if let Some(v) = d.view_mut(id) {
            v.shape = shape;
        }
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}
