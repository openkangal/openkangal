// SPDX-License-Identifier: AGPL-3.0-or-later
//! The places of new views on their sheet (docs/design/drawing-views.md,
//! "Where a view goes"). A view lined up with its parent slides along its
//! line and never leaves it; where the line has no room, the views it is
//! lined up with move with it. What does not go on the sheet is said, with
//! the scale and the paper at which it does.

use super::view_place::{beside_parent, in_line, Bounds};
use crate::drawing::{Direction, DrawingSheet, ItemId, Paper, View, ViewKind};
use crate::drawing_view as dv;
use crate::drawing_view_label::with_label;
use crate::drawing_view_room::{around, shifted, Rect, Room};
use glam::DVec2;

/// Boxes on the sheet, those of views with their ids.
pub(super) type Taken = [(Option<ItemId>, Rect)];

/// What came of placing views.
#[derive(Default)]
pub(super) struct Placed {
    /// All stand inside the frame, clear of everything.
    pub fits: bool,
    /// The views that were there and are to move, and how far.
    pub moved: Vec<(ItemId, DVec2)>,
}

fn find(sheet: &DrawingSheet, id: ItemId) -> Option<&View> {
    sheet.views.iter().find(|v| v.id == id)
}

/// The box of a view and its name.
fn rect_of(sheet: &DrawingSheet, id: ItemId, bounds: Bounds) -> Rect {
    find(sheet, id).map_or((DVec2::ZERO, DVec2::ZERO), |v| {
        with_label(v, dv::sheet_rect(v, dv::extent(v, bounds)))
    })
}

pub(super) fn shift(sheet: &mut DrawingSheet, id: ItemId, by: DVec2) {
    if let Some(v) = sheet.views.iter_mut().find(|v| v.id == id) {
        v.position = (v.position() + by).to_array();
    }
}

/// Puts view `id` beside its parent; its box there.
fn put_beside(sheet: &mut DrawingSheet, id: ItemId, bounds: Bounds) -> Rect {
    if let Some(at) = find(sheet, id).map(|v| beside_parent(sheet, v, bounds)) {
        if let Some(v) = sheet.views.iter_mut().find(|v| v.id == id) {
            v.position = at.to_array();
        }
    }
    rect_of(sheet, id, bounds)
}

/// The line view `id` keeps to: towards its parent's far side, when that
/// stands on the same sheet.
fn line_of(sheet: &DrawingSheet, id: ItemId) -> Option<DVec2> {
    let v = find(sheet, id)?;
    find(sheet, v.kind.parent()?)?;
    in_line(v, sheet.projection)
}

/// The views lined up with `id`, straight or through others, it excluded.
fn family(sheet: &DrawingSheet, id: ItemId) -> Vec<ItemId> {
    let mut out = vec![id];
    let mut next = 0;
    while let Some(&at) = out.get(next) {
        next += 1;
        let up = line_of(sheet, at).and_then(|_| find(sheet, at)?.kind.parent());
        let down = sheet.views.iter().filter(|v| v.kind.parent() == Some(at));
        let down = down.map(|v| v.id).filter(|v| line_of(sheet, *v).is_some());
        for k in up.into_iter().chain(down).collect::<Vec<_>>() {
            if !out.contains(&k) {
                out.push(k);
            }
        }
    }
    out.remove(0);
    out
}

/// Gives the views `made`, which are on `sheet` already, their places beside
/// the boxes `taken`: the first is the one asked for, the others came along
/// with it. `scale`: all of them at it.
pub(super) fn arrange(
    sheet: &mut DrawingSheet,
    made: &[ItemId],
    scale: Option<f64>,
    bounds: Bounds,
    taken: &Taken,
) -> Placed {
    for v in sheet.views.iter_mut().filter(|v| made.contains(&v.id)) {
        v.scale = scale.unwrap_or(v.scale);
    }
    match made {
        [] => Placed::default(),
        [one] => alone(sheet, *one, bounds, taken),
        [front, others @ ..] => together(sheet, *front, others, bounds, taken),
    }
}

/// One view: free, or along its line.
fn alone(sheet: &mut DrawingSheet, id: ItemId, bounds: Bounds, taken: &Taken) -> Placed {
    let room = Room::on(sheet, taken.iter().map(|t| t.1).collect());
    let rect = put_beside(sheet, id, bounds);
    let Some(side) = line_of(sheet, id) else {
        let free = room.nearest(&[rect]);
        shift(sheet, id, free.unwrap_or_else(|| room.forced(rect)));
        return Placed {
            fits: free.is_some(),
            moved: Vec::new(),
        };
    };
    if let Some(t) = room.along(rect, side) {
        shift(sheet, id, side * t);
        return Placed {
            fits: true,
            moved: Vec::new(),
        };
    }
    // No room in its line: the views lined up with it make some.
    let kin = family(sheet, id);
    let of_kin = |t: &(Option<ItemId>, Rect)| t.0.is_some_and(|v| kin.contains(&v));
    let (own, rest): (Vec<_>, Vec<_>) = taken.iter().copied().partition(of_kin);
    let mut rects: Vec<Rect> = own.iter().map(|t| t.1).collect();
    let t = Room::open(rects.clone()).along(rect, side).unwrap_or(0.0);
    shift(sheet, id, side * t);
    rects.push(shifted(rect, side * t));
    let room = Room::on(sheet, rest.iter().map(|t| t.1).collect());
    let Some(by) = room.nearest(&rects) else {
        return Placed::default();
    };
    shift(sheet, id, by);
    Placed {
        fits: true,
        moved: kin.into_iter().map(|k| (k, by)).collect(),
    }
}

/// A front view and the ones that come along: lined up with each other, all
/// of them in the middle of the free part or the nearest place that takes
/// them, then the isometric view beside them.
fn together(
    sheet: &mut DrawingSheet,
    front: ItemId,
    others: &[ItemId],
    bounds: Bounds,
    taken: &Taken,
) -> Placed {
    let standing: Vec<Rect> = taken.iter().map(|t| t.1).collect();
    let (mut lined, loose): (Vec<ItemId>, Vec<ItemId>) =
        (others.iter().copied()).partition(|id| line_of(sheet, *id).is_some());
    // The rear view stands beyond the others of its row.
    let rear = |id: &ItemId| {
        find(sheet, *id).is_some_and(|v| {
            matches!(
                v.kind,
                ViewKind::Projection {
                    direction: Direction::Rear,
                    ..
                }
            )
        })
    };
    lined.sort_by_key(rear);
    let mut rects = vec![put_beside(sheet, front, bounds)];
    for id in &lined {
        let rect = put_beside(sheet, *id, bounds);
        let side = line_of(sheet, *id).unwrap_or(DVec2::X);
        let t = Room::open(rects.clone()).along(rect, side).unwrap_or(0.0);
        shift(sheet, *id, side * t);
        rects.push(shifted(rect, side * t));
    }
    lined.insert(0, front);
    let room = Room::on(sheet, standing.clone());
    let centre = around(&rects).map_or(DVec2::ZERO, |w| (w.0 + w.1) / 2.0);
    let start = room.middle() - centre;
    let mut fits = true;
    let go = |sheet: &mut DrawingSheet, rects: &mut Vec<Rect>, by: DVec2| {
        lined.iter().for_each(|id| shift(sheet, *id, by));
        rects.iter_mut().for_each(|r| *r = shifted(*r, by));
    };
    go(sheet, &mut rects, start);
    match room.nearest(&rects) {
        Some(by) => go(sheet, &mut rects, by),
        None => fits = false,
    }
    for id in loose {
        let rect = put_beside(sheet, id, bounds);
        // Where the others leave no room for it they go to an edge.
        let place = |by: &DVec2| {
            let mut stands = standing.clone();
            stands.extend(rects.iter().map(|r| shifted(*r, *by)));
            let near = Room::on(sheet, stands).nearest(&[shifted(rect, *by)])?;
            Some((*by, *by + near))
        };
        let mut tries = vec![DVec2::ZERO];
        if fits {
            tries.extend(room.edges(&rects));
        }
        match tries.iter().find_map(place) {
            Some((by, own)) => {
                go(sheet, &mut rects, by);
                shift(sheet, id, own);
            }
            None => {
                fits = false;
                shift(sheet, id, room.forced(rect));
            }
        }
        rects.push(rect_of(sheet, id, bounds));
    }
    Placed {
        fits,
        moved: Vec::new(),
    }
}

/// What there is to say and to offer when views do not go on their sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Offer {
    /// The scale they were to have.
    pub scale: f64,
    /// The width and height they take at it, their names included.
    pub needs: DVec2,
    /// The width and height inside the frame.
    pub room: DVec2,
    /// The largest standard scale below it at which they go on the sheet.
    pub smaller: Option<f64>,
    /// The next larger format on which they go at `scale`.
    pub paper: Option<Paper>,
}

/// The standard scales below `scale`, down to a hundredth of it.
pub(super) fn below(scale: f64) -> impl Iterator<Item = f64> {
    let all = dv::standard_scales().into_iter();
    all.filter(move |s| *s < scale * (1.0 - 1e-9) && *s >= scale / 100.0)
}

/// The formats of the same series larger than the paper of `sheet`, the
/// smallest first. A frame read from a file belongs to its paper.
fn larger(sheet: &DrawingSheet) -> Vec<Paper> {
    let whole = |t: &crate::drawing_template::SheetTemplate| t.block_size().is_none();
    if sheet.template.as_ref().is_some_and(whole) {
        return Vec::new();
    }
    let iso = |p: &Paper| p.index() <= Paper::A4.index();
    let series = sheet.custom.is_some() || iso(&sheet.paper);
    let now = sheet.size();
    let now = DVec2::new(now.max_element(), now.min_element());
    let mut out: Vec<Paper> = (Paper::ALL.into_iter())
        .filter(|p| iso(p) == series && p.landscape().cmpgt(now).all())
        .collect();
    out.sort_by(|a, b| a.landscape().x.total_cmp(&b.landscape().x));
    out
}

/// What to offer for the views `made` of `sheet`, which found no place.
pub(super) fn offer(
    sheet: &DrawingSheet,
    made: &[ItemId],
    bounds: Bounds,
    taken: &Taken,
) -> Option<Offer> {
    let first = find(sheet, *made.first()?)?;
    let scale = first.scale;
    let rects: Vec<Rect> = (made.iter())
        .map(|id| rect_of(sheet, *id, bounds))
        .collect();
    let whole = around(&rects)?;
    // A projection has the scale of the view it belongs to.
    let held = matches!(
        first.kind,
        ViewKind::Projection { .. } | ViewKind::Auxiliary { .. }
    );
    let mut trial = sheet.clone();
    let fits = |sheet: &mut DrawingSheet, s: f64| {
        let placed = arrange(sheet, made, Some(s), bounds, taken);
        placed.fits
    };
    let smaller = below(scale)
        .filter(|_| !held)
        .find(|s| fits(&mut trial, *s));
    let paper = larger(sheet).into_iter().find(|p| {
        trial.paper = *p;
        trial.custom = None;
        fits(&mut trial, scale)
    });
    Some(Offer {
        scale,
        needs: whole.1 - whole.0,
        room: Room::on(sheet, Vec::new()).size(),
        smaller,
        paper,
    })
}
