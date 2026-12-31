// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pointer on a sheet (docs/design/drafting.md, "17. A drawing by its
//! things"): a click at a place, a click on a named part of a view, and the
//! drag of a view, a dimension or a note. The canvas and the agent interface
//! report the same events here, and the journal records them.

use crate::doc::FeatureId;
use crate::drawing::{self, Drawing, ItemId, View, ViewKind};
use crate::drawing_display::SheetView;
use crate::drawing_source::SheetDrag;
use crate::drawing_view;
use crate::journal::Step;
use crate::session::{Refusal, Session};
use crate::view_parts::{place_of, PartName, Place};
use glam::DVec2;

/// A move shorter than this is none, sheet mm squared.
const STILL: f64 = 1e-18;

fn refusal(key: &'static str) -> Refusal {
    Refusal { key, command: None }
}

/// The smallest of `things` whose frame holds `p`: what a click there means.
pub fn smallest_at(things: &[SheetView], p: DVec2) -> Option<usize> {
    let area = |v: &SheetView| (v.max - v.min).x * (v.max - v.min).y;
    let under =
        (things.iter().enumerate()).filter(|(_, v)| p.cmpge(v.min).all() && p.cmple(v.max).all());
    under
        .min_by(|a, b| area(a.1).total_cmp(&area(b.1)))
        .map(|(i, _)| i)
}

/// The paper direction a view made from its parent may move along (unit),
/// or `None` when it moves freely: a projection, section or auxiliary view
/// stays lined up with its parent.
fn alignment(d: &drawing::Drawing, v: &View) -> Option<DVec2> {
    if v.look.free {
        return None;
    }
    let method = d.view(v.kind.parent()?)?.0.projection;
    match &v.kind {
        ViewKind::Projection { direction, .. } => {
            Some(drawing_view::projection_side(*direction, method))
        }
        ViewKind::Section { from, to, flip, .. } => Some(drawing_view::across_look(
            DVec2::from_array(*to) - DVec2::from_array(*from),
            *flip,
        )),
        ViewKind::Auxiliary { angle, flip, .. } => Some(drawing_view::across_look(
            drawing_view::angle_dir(*angle),
            *flip,
        )),
        _ => None,
    }
}

/// The views lined up with view `id` that move with it, it excluded:
/// its projection, section and auxiliary views, and theirs.
fn followers(d: &drawing::Drawing, id: drawing::ItemId) -> Vec<drawing::ItemId> {
    let mut out = Vec::new();
    let mut todo = vec![id];
    while let Some(p) = todo.pop() {
        for v in d.views() {
            if v.kind.parent() == Some(p) && alignment(d, v).is_some() && !out.contains(&v.id) {
                out.push(v.id);
                todo.push(v.id);
            }
        }
    }
    out
}

/// How far thing `id` goes when it is pulled by `by` (sheet mm), and which
/// things go with it; `None` when it has no place of its own.
fn carried(d: &Drawing, id: ItemId, by: DVec2) -> Option<(DVec2, Vec<ItemId>)> {
    if let Some((_, v)) = d.view(id) {
        let by = alignment(d, v).map_or(by, |u| u * by.dot(u));
        let mut moving = followers(d, id);
        moving.push(id);
        return Some((by, moving));
    }
    let of_view = d.annotation_view(id).map(|v| &v.annotations);
    let of_sheet = d.sheets.iter().map(|s| &s.annotations);
    let mut notes = of_view.into_iter().chain(of_sheet).flatten();
    let fixed = notes.any(|a| a.id == id && !a.moves());
    let placed = d.annotation_view(id).is_some() || d.is_sheet_item(id) || d.block(id).is_some();
    (placed && !fixed).then(|| (by, vec![id]))
}

/// Moves thing `id` alone by `by` (sheet mm).
fn shift(d: &mut Drawing, id: ItemId, by: DVec2) {
    if let Some(v) = d.annotation_view_mut(id) {
        // Its place is in the plane of its view.
        let step = by / v.scale;
        if let Some(x) = v.dimensions.iter_mut().find(|x| x.id == id) {
            x.drag(step);
        } else if let Some(n) = v.gdt.iter_mut().find(|n| n.id == id) {
            n.at = (n.at() + step).to_array();
        } else if let Some(a) = v.annotations.iter_mut().find(|a| a.id == id) {
            a.translate(step);
        }
    } else if let Some(a) = d.sheet_annotation_mut(id) {
        a.translate(by);
    } else if let Some(t) = d.table_mut(id) {
        t.at = (t.at() + by).to_array();
    } else if let Some(v) = d.view_mut(id) {
        v.position = (v.position() + by).to_array();
    } else if let Some(b) = d.block_mut(id) {
        b.position = (b.position() + by).to_array();
    }
}

/// The way dimension `id` measures now.
fn heading(d: &Drawing, id: ItemId) -> Option<DVec2> {
    let v = d.annotation_view(id)?;
    let x = v.dimensions.iter().find(|x| x.id == id)?;
    x.linear_frame().map(|(_, _, along)| along)
}

impl Session {
    /// A click on the sheet at `p` (sheet mm): the point goes to a command
    /// that takes points there, else the click is on the smallest thing whose
    /// frame holds it, or beside everything.
    pub fn drawing_click(&mut self, p: DVec2) {
        if !self.drawing_point(p) {
            let under = smallest_at(&self.drawing_views(), p);
            self.drawing_pick(under);
        }
    }

    /// A click on the sheet at `p` (sheet mm) while a command wants points
    /// there (a section's cut line, a detail's circle). False when none
    /// does.
    pub fn drawing_point(&mut self, p: DVec2) -> bool {
        if !self.drawing_wants_point() || !p.is_finite() {
            return false;
        }
        let _rec =
            self.rec(|s| (!s.journal_quiet()).then_some(Step::SheetPoint { x: p.x, y: p.y }));
        let Some(mut cmd) = self.active.take() else {
            return false;
        };
        let flow = cmd.point(&mut self.cx, p);
        let refused = cmd.take_refusal();
        self.settle(cmd, flow);
        if refused.is_some() {
            self.error = refused;
        }
        true
    }

    /// A click on part `name` of view `view` for the running command: on the
    /// sheet, where a click picks that part. Answers where that is.
    pub fn drawing_click_part(
        &mut self,
        view: FeatureId,
        name: PartName,
    ) -> Result<Place, Refusal> {
        let d = (self.cx.doc.drawing()).ok_or(refusal("err_drw_no_drawing"))?;
        let sheet = d.active();
        let v = sheet.view(view.0).ok_or(refusal("refuse_view_not_shown"))?;
        let place = place_of(sheet, v, name).map_err(|why| refusal(why.key()))?;
        if self.drawing_point(place.at) {
            Ok(place)
        } else {
            Err(refusal("refuse_no_sheet_point"))
        }
    }

    /// A click on the sheet: on view `view` (the smallest frame under the
    /// cursor), or on no view (`None`, which clears the selection). A
    /// command waiting for a view takes it.
    pub fn drawing_pick(&mut self, view: Option<usize>) {
        if !self.cx.doc.is_drawing() {
            return;
        }
        match view.and_then(|i| self.sheet_view_id(i)) {
            Some(id) => self.click(drawing::item(id), false),
            None => self.click_empty(),
        }
    }

    /// A drag of thing `index` of [`Session::drawing_views`] by `by`
    /// millimetres, reported every frame of the drag with that frame's step;
    /// [`Session::drawing_move_end`] follows when the button is released (one
    /// undo step for the whole drag). The views lined up with a view come
    /// along; a view lined up with its parent moves only along that line.
    pub fn drawing_move_view(&mut self, index: usize, by: DVec2) {
        if let Some(id) = self.sheet_view_id(index) {
            self.move_on_sheet(id, by);
        }
    }

    /// Can `item` of the active sheet be moved by one of `legs`?
    fn can_move(&self, item: FeatureId, legs: &[DVec2]) -> Result<(), Refusal> {
        if !self.sheet_view_ids().contains(&item.0) {
            return Err(refusal("refuse_sheet_item_not_shown"));
        }
        if let Some(why) = self.cx.read_only {
            return Err(refusal(why));
        }
        let d = (self.cx.doc.drawing()).ok_or(refusal("err_drw_no_drawing"))?;
        let goes = |by: &DVec2| {
            let way = carried(d, item.0, *by).map(|(by, _)| by);
            way.is_some_and(|by| by.is_finite() && by.length_squared() >= STILL)
        };
        let lined_up = (d.view(item.0)).is_some_and(|(_, v)| alignment(d, v).is_some());
        match legs.iter().any(goes) {
            true => Ok(()),
            false if lined_up => Err(refusal("refuse_sheet_move_in_line")),
            false => Err(refusal("refuse_sheet_move")),
        }
    }

    /// One step of the drag of `id`. Did it move?
    fn move_on_sheet(&mut self, id: ItemId, by: DVec2) -> bool {
        if self.refuses_edit() || !by.is_finite() {
            return false;
        }
        let Some(d) = self.cx.doc.drawing() else {
            return false;
        };
        let Some((by, moving)) = carried(d, id, by) else {
            return false;
        };
        if by.length_squared() < STILL {
            return false;
        }
        let heading = heading(d, id);
        if self.cx.drawing.drag.as_ref().is_none_or(|g| g.item != id) {
            self.drawing_move_end();
            self.cx.doc.checkpoint();
            self.cx.drawing.drag = Some(SheetDrag {
                item: id,
                legs: Vec::new(),
                heading,
            });
        }
        if let Some(drag) = &mut self.cx.drawing.drag {
            if drag.legs.is_empty() || drag.heading != heading {
                drag.legs.push(DVec2::ZERO);
                drag.heading = heading;
            }
            if let Some(leg) = drag.legs.last_mut() {
                *leg += by;
            }
        }
        if let Some(d) = self.cx.doc.drawing_mut() {
            for id in moving {
                shift(d, id, by);
            }
        }
        true
    }

    /// The end of a drag on the sheet.
    pub fn drawing_move_end(&mut self) {
        let Some(drag) = self.cx.drawing.drag.take() else {
            return;
        };
        if drag.legs.iter().all(|leg| leg.length_squared() < STILL) {
            // Pulled out and put back: nothing happened.
            self.cx.doc.drop_empty_step();
            return;
        }
        let _rec = self.rec(|_| {
            Some(Step::SheetMove {
                feature: drawing::item(drag.item),
                by: drag.legs.iter().map(|leg| leg.to_array()).collect(),
            })
        });
    }

    /// The whole drag of `item` of the active sheet, leg by leg (sheet mm).
    pub fn drawing_move(&mut self, item: FeatureId, legs: &[DVec2]) -> Result<(), Refusal> {
        self.drawing_move_end();
        self.can_move(item, legs)?;
        for by in legs {
            self.move_on_sheet(item.0, *by);
        }
        self.drawing_move_end();
        Ok(())
    }

    /// Several things of the active sheet, each dragged by its own way (sheet
    /// mm), as one undo step: all of them, or none and which one cannot. A
    /// thing in line with another of them goes with it as well.
    pub fn drawing_move_all(
        &mut self,
        moves: &[(FeatureId, DVec2)],
    ) -> Result<(), (FeatureId, Refusal)> {
        self.drawing_move_end();
        for (item, by) in moves {
            self.can_move(*item, &[*by]).map_err(|why| (*item, why))?;
        }
        // Within the group of a macro they are part of its step.
        let groups = moves.len() > 1 && !self.in_group();
        if groups {
            self.group_start();
        }
        for (item, by) in moves {
            self.move_on_sheet(item.0, *by);
            self.drawing_move_end();
        }
        if groups {
            self.group_end();
        }
        Ok(())
    }

    /// Is `item` a thing of the drawing in front?
    pub(crate) fn drawing_item_exists(&self, item: FeatureId) -> bool {
        self.cx.doc.drawing().is_some_and(|d| {
            let id = item.0;
            item == drawing::root_item()
                || d.sheet(id).is_some()
                || d.view(id).is_some()
                || d.block(id).is_some()
                || d.annotation_view(id).is_some()
                || d.is_sheet_item(id)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_means_the_smallest_frame_under_it() {
        let thing = |a: f64, b: f64| SheetView {
            name: String::new(),
            min: DVec2::splat(a),
            max: DVec2::splat(b),
            framed: true,
        };
        let things = [thing(0.0, 100.0), thing(10.0, 20.0)];
        assert_eq!(smallest_at(&things, DVec2::splat(15.0)), Some(1));
        assert_eq!(smallest_at(&things, DVec2::splat(50.0)), Some(0));
        assert_eq!(smallest_at(&things, DVec2::splat(150.0)), None);
    }
}
