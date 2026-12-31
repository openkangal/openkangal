// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a new view stands by its parent, and what it keeps clear of
//! (docs/design/drawing-views.md): the views with their names and
//! dimensions, the tables and the blocks that are there.
//! `view_arrange` then finds the free place.

use crate::drawing::{Direction, DrawingSheet, ItemId, Projection, View, ViewKind};
use crate::drawing_dim_box::strokes_box;
use crate::drawing_source::Sources;
use crate::drawing_view as dv;
use crate::drawing_view_label::with_label;
use crate::drawing_view_room::{joined, Rect};
use glam::{DVec2, DVec3};

/// Model bounds of what a view shows.
pub(super) type Bounds = Option<(DVec3, DVec3)>;

/// The box of view `v` with its dimensions, its notes and its name.
fn view_box(v: &View, sources: &Sources) -> Rect {
    use crate::{drawing_annot, drawing_dim, drawing_display};
    let mut strokes = Vec::new();
    for d in &v.dimensions {
        strokes.extend(drawing_dim::dimension_strokes(v, d));
    }
    for n in &v.gdt {
        strokes.extend(drawing_dim::note_strokes(v, n));
    }
    for a in &v.annotations {
        strokes.extend(drawing_annot::view_strokes(v, a));
    }
    let own = drawing_display::view_rect(v, sources);
    let named = with_label(v, own);
    strokes_box(&strokes).map_or(named, |b| joined(named, b))
}

/// The boxes on `sheet` a new view keeps clear of, those of views with
/// their ids: views with all that belongs to them, tables, blocks and
/// annotations. The views `without` are left out.
pub(super) fn taken(
    sheet: &DrawingSheet,
    sources: &Sources,
    without: &[ItemId],
) -> Vec<(Option<ItemId>, Rect)> {
    use crate::drawing_annot;
    let views = sheet.views.iter().filter(|v| !without.contains(&v.id));
    let mut out: Vec<(Option<ItemId>, Rect)> =
        views.map(|v| (Some(v.id), view_box(v, sources))).collect();
    out.extend(sheet.tables.iter().map(|t| (None, t.rect(&sheet.style()))));
    out.extend(sheet.blocks.iter().map(|b| (None, b.rect())));
    let notes = sheet.annotations.iter();
    let boxed = notes.filter_map(|a| strokes_box(&drawing_annot::sheet_strokes(sheet, a)));
    out.extend(boxed.map(|b| (None, b)));
    out
}

/// The scale the first view of `sheet` gets when none is typed: with `fit`
/// the largest standard one at which it and the views from its left and from
/// above go on the paper beside each other; else the sheet's own, or that
/// largest one when the view alone is too large for the sheet at its own.
/// `size` is the width, height and depth of the part as the view shows it.
pub(super) fn first_scale(sheet: &DrawingSheet, size: DVec3, fit: bool) -> f64 {
    let room = dv::free_size(sheet);
    let own = size.truncate() * sheet.scale;
    if !fit && own.cmple(room).all() {
        return sheet.scale;
    }
    dv::fitting_scale(size, room)
}

/// The direction (unit, away from its parent) in which `view` may slide and
/// stay lined up with it: a projection, a section or an auxiliary view that
/// was not let off it. `None`: it stands anywhere.
pub(super) fn in_line(view: &View, method: Projection) -> Option<DVec2> {
    if view.look.free {
        return None;
    }
    away(view, method)
}

/// The direction (unit) in which a view is folded out of its parent.
fn away(view: &View, method: Projection) -> Option<DVec2> {
    let flip_side = |u: DVec2| match method {
        Projection::FirstAngle => u,
        Projection::ThirdAngle => -u,
    };
    match &view.kind {
        ViewKind::Projection { direction, .. } => Some(dv::projection_side(*direction, method)),
        ViewKind::Auxiliary { angle, flip, .. } => {
            Some(flip_side(dv::across_look(dv::angle_dir(*angle), *flip)))
        }
        ViewKind::Section { from, to, flip, .. } => {
            let along = DVec2::from_array(*to) - DVec2::from_array(*from);
            Some(flip_side(dv::across_look(along, *flip)))
        }
        _ => None,
    }
}

/// `parent` and the views already projected to the side its rear view goes
/// on: that one stands beyond them, in the same row. `view` is the rear view.
fn with_row(sheet: &DrawingSheet, parent: &View, view: ItemId, bounds: Bounds, rect: Rect) -> Rect {
    let side = dv::projection_side(Direction::Rear, sheet.projection);
    let beside = sheet.views.iter().filter(|v| match &v.kind {
        ViewKind::Projection {
            parent: of,
            direction,
        } => {
            *of == parent.id
                && v.id != view
                && dv::projection_side(*direction, sheet.projection) == side
        }
        _ => false,
    });
    beside.fold(rect, |r, v| {
        joined(r, dv::sheet_rect(v, dv::extent(v, bounds)))
    })
}

/// Where `view` goes on `sheet` by its parent alone, whatever else stands
/// there and wherever the edges of the sheet are.
pub(super) fn beside_parent(sheet: &DrawingSheet, view: &View, bounds: Bounds) -> DVec2 {
    let size = sheet.size();
    let extent = dv::extent(view, bounds).unwrap_or((DVec2::ZERO, DVec2::ZERO));
    let parent = view.kind.parent();
    let parent = parent.and_then(|p| sheet.views.iter().find(|v| v.id == p));
    let Some(parent) = parent else {
        // The first view: left of the middle, above it, as is usual for
        // a front view on an empty sheet.
        let at = match view.kind {
            ViewKind::Isometric { .. } => DVec2::new(size.x * 0.72, size.y * 0.65),
            _ => DVec2::new(size.x * 0.35, size.y * 0.6),
        };
        return at - (extent.0 + extent.1) / 2.0 * view.scale;
    };
    let prect = dv::sheet_rect(parent, dv::extent(parent, bounds));
    let beside = |anchor: DVec2, side: DVec2, rect: Rect, k: DVec2| {
        dv::beside(anchor, side, rect, extent, k, view.scale)
    };
    let side = away(view, sheet.projection).unwrap_or(DVec2::X);
    match &view.kind {
        ViewKind::Projection { direction, .. } => {
            let row = match direction {
                Direction::Rear => with_row(sheet, parent, view.id, bounds, prect),
                _ => prect,
            };
            beside(parent.position(), side, row, DVec2::ZERO)
        }
        ViewKind::Isometric { .. } => beside(
            parent.position(),
            DVec2::new(1.0, 1.0).normalize(),
            prect,
            DVec2::ZERO,
        ),
        ViewKind::Auxiliary { .. } => beside(parent.position(), side, prect, DVec2::ZERO),
        ViewKind::Section { from, to, .. } => {
            let (a, b) = (DVec2::from_array(*from), DVec2::from_array(*to));
            let foot = dv::cut_foot(a, b).unwrap_or(DVec2::ZERO);
            beside(parent.to_sheet(foot), side, prect, DVec2::ZERO)
        }
        ViewKind::Detail { center, .. } => beside(
            parent.to_sheet(DVec2::from_array(*center)),
            DVec2::new(1.0, -1.0).normalize(),
            prect,
            DVec2::from_array(*center),
        ),
        ViewKind::Front => parent.position(),
    }
}
