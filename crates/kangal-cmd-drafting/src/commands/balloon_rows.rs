// SPDX-License-Identifier: AGPL-3.0-or-later
//! Arrange Balloons (`drw_arrange_balloons`, docs/design/drawing-sheets.md,
//! "Balloons"): the balloons of a view in even rows round it, no two leaders
//! crossing; and the further numbers a balloon has on its leader.

use super::click_refusal::after_click;
use super::drawing_annots::view_of;
use super::view_place::taken;
use crate::balloon_places::{arranged, places};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::drafting_symbols::annotation::balloon_radius;
use crate::drawing::{self, ItemId, View};
use crate::drawing_annot::{AnnotKind, BalloonPart};
use crate::drawing_dim as dd;
use crate::drawing_view as dv;
use crate::drawing_view_room::{joined, meets};
use glam::DVec2;

/// The numbers typed as `text` (`2, 3`) with the parts of the product view
/// `view` shows that have them.
pub(super) fn more_of(cx: &Cx, view: Option<ItemId>, text: &str) -> Vec<BalloonPart> {
    let source = view.and_then(|id| view_of(cx, id)?.source.as_deref());
    let bom = source.and_then(|s| cx.drawing.get(s)).map(|r| &r.bom);
    let labels = bom.map(|b| crate::drawing_bom::labels(b));
    let part = |number: &str| {
        let row = labels.as_ref()?.iter().position(|l| l == number)?;
        Some(bom?.get(row)?.key.clone())
    };
    let typed = text.split(',').map(str::trim).filter(|t| !t.is_empty());
    typed
        .map(|t| BalloonPart {
            text: t.to_owned(),
            part: part(t),
        })
        .collect()
}

/// [`more_of`]'s text.
pub(super) fn more_text(more: &[BalloonPart]) -> String {
    let all: Vec<&str> = more.iter().map(|m| m.text.as_str()).collect();
    all.join(", ")
}

/// Where the balloons of view `v` go: their ids and places on the sheet.
fn laid_out(cx: &Cx, v: &View, distance: f64) -> Result<Vec<(ItemId, DVec2)>, &'static str> {
    let style = crate::drawing_style::notes(v.drawn.as_ref());
    let mut balloons = Vec::new();
    // The largest, and how wide the widest row of them is.
    let (mut r, mut wide) = (0f64, 0f64);
    for a in &v.annotations {
        if let AnnotKind::Balloon {
            text, target, more, ..
        } = &a.kind
        {
            let own = balloon_radius(text, &style);
            let rest = more.iter().map(|m| 2.0 * balloon_radius(&m.text, &style));
            r = r.max(own);
            wide = wide.max(2.0 * own + rest.sum::<f64>());
            balloons.push((a.id, v.to_sheet(target.point())));
        }
    }
    if balloons.is_empty() {
        return Err("err_drw_balloons_none");
    }
    let sheet = cx.doc.drawing().ok_or("err_drw_no_drawing")?.active();
    let bounds = (v.source.as_deref())
        .and_then(|id| cx.drawing.get(id))
        .and_then(|r| r.shown(v.look.unfolded).bounds);
    let mut round = dv::sheet_rect(v, dv::extent(v, bounds));
    for d in &v.dimensions {
        if let Some(b) = dd::bounds(&dd::dimension_strokes(v, d)) {
            round = joined(round, b);
        }
    }
    let off = DVec2::splat(distance);
    let around = (round.0 - off, round.1 + off);
    let mut others = taken(sheet, &cx.drawing, &[v.id]);
    others.extend(v.gdt.iter().filter_map(|n| {
        let b = dd::bounds(&dd::note_strokes(v, n))?;
        Some((Some(v.id), b))
    }));
    others.extend(v.annotations.iter().filter_map(|a| {
        let balloon = matches!(a.kind, AnnotKind::Balloon { .. });
        let strokes = (!balloon).then(|| crate::drawing_annot::view_strokes(v, a))?;
        Some((Some(v.id), dd::bounds(&strokes)?))
    }));
    use crate::drawing_pens::{MARGIN, MARGIN_LEFT};
    let block = dv::title_block_size(sheet);
    let size = sheet.size();
    let (lo, hi) = (DVec2::new(MARGIN_LEFT, MARGIN), size - DVec2::splat(MARGIN));
    let foot = DVec2::new(hi.x - block.x, lo.y + block.y);
    let free = |p: DVec2| {
        let own = (p - DVec2::splat(r), p + DVec2::splat(r));
        let inside = own.0.cmpge(lo).all() && own.1.cmple(hi).all();
        let on_block = block.x > 0.0 && own.1.x > foot.x && own.0.y < foot.y;
        inside && !on_block && !others.iter().any(|(_, b)| meets(own, *b, 1.0))
    };
    let ends: Vec<DVec2> = balloons.iter().map(|b| b.1).collect();
    let spots = places(around, wide + r, ends.len(), free);
    let at = arranged(&ends, &spots).ok_or("err_drw_balloons_room")?;
    let placed = balloons.iter().zip(at).map(|(b, i)| (b.0, spots[i]));
    Ok(placed.collect())
}

pub struct ArrangeBalloons {
    /// From the view and its dimensions to the first row, mm.
    distance: f64,
    refused: Option<&'static str>,
}

impl Default for ArrangeBalloons {
    fn default() -> Self {
        ArrangeBalloons {
            distance: crate::drawing_annot::BALLOON_OFFSET,
            refused: None,
        }
    }
}

/// The views of the active sheet that have balloons.
fn with_balloons(cx: &Cx) -> Vec<ItemId> {
    let views = cx.doc.drawing().map(|d| &d.active().views);
    let has = |v: &&View| {
        let mut all = v.annotations.iter();
        all.any(|a| matches!(a.kind, AnnotKind::Balloon { .. }))
    };
    let views = views.into_iter().flatten().filter(has);
    views.map(|v| v.id).collect()
}

impl ArrangeBalloons {
    fn arrange(&self, cx: &mut Cx, view: ItemId) -> Result<Flow, &'static str> {
        let v = view_of(cx, view).ok_or("err_drw_no_view")?;
        let placed = laid_out(cx, v, self.distance)?;
        let placed: Vec<_> = (placed.into_iter())
            .map(|(id, p)| (id, v.from_sheet(p).to_array()))
            .collect();
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        let v = d.view_mut(view).ok_or("err_drw_no_view")?;
        for (id, at) in placed {
            if let Some(a) = v.annotations.iter_mut().find(|a| a.id == id) {
                a.at = at;
            }
        }
        cx.selection = vec![SelItem::Feature(drawing::item(view))];
        Ok(Flow::Finish)
    }
}

impl Command for ArrangeBalloons {
    fn id(&self) -> &'static str {
        "drw_arrange_balloons"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_arrange_balloons"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingView),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if with_balloons(cx).is_empty() {
            return Err("err_drw_balloons_none");
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_drw_view",
                value: FieldValue::Slot {
                    filled: None::<Pick>,
                    active: true,
                },
            },
            Field {
                key: "f_drw_balloon_distance",
                value: FieldValue::Length(self.distance),
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_drw_balloon_distance", FieldValue::Length(v)) = (key, value) {
            self.distance = v.clamp(0.0, 200.0);
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Feature(f) = item else {
            return Flow::Continue;
        };
        if view_of(cx, f.0).is_none() {
            return Flow::Continue;
        }
        let made = self.arrange(cx, f.0);
        after_click(&mut self.refused, made)
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        match with_balloons(cx).as_slice() {
            [one] => self.arrange(cx, *one),
            _ => Err("prompt_drw_arrange_balloons"),
        }
    }
}
