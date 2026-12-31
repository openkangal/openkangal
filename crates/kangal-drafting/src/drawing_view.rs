// SPDX-License-Identifier: AGPL-3.0-or-later
//! The geometry of drawing views (docs/design/drafting.md, "Views"): the
//! frame each kind of view looks from, where a new view goes beside its
//! parent, and the projection of a view through `kangal_kernel::hlr` into its
//! cache.
//!
//! Frames follow one rule: a view's eye looks along `-(x × y)`. A
//! projection view turns its parent's frame a quarter turn about one of its
//! axes; with ISO's first-angle projection it is drawn on the side its eye
//! looks towards (the view from the left goes on the right). Views made
//! from a parent share its origin, so lining their positions up on the
//! sheet lines up what they show.

use crate::drawing::{
    BendNote, CachedEdge, CachedMark, CachedMarkKind, CachedPrim, Direction, DrawingSheet,
    Projection, View, ViewCache, ViewKind,
};
use crate::drawing_cut::{left_whole, opened_options, openings, panes, section_options};
use crate::drawing_dim_box::prims_box;
use crate::drawing_source::{FlatSource, Resolved};
use crate::drawing_view_look::Parts;
use crate::view_cast::{second_place, Cast};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::draw2d::{prim_points, ClipRegion, Prim};
use kangal_kernel::geom::Plane;
use kangal_kernel::hlr::{self, HlrError, HlrOptions, ThreadCylinder, ViewFrame};

/// The space left between a view and the one made beside it, paper mm.
pub const GAP: f64 = 20.0;
/// More space below a view, for its label.
pub const LABEL_SPACE: f64 = 12.0;

/// The model's front: the ZX plane looked at from -Y (X to
/// the right, Z up).
pub fn model_front(origin: DVec3) -> ViewFrame {
    ViewFrame {
        origin,
        x: DVec3::X,
        y: DVec3::Z,
    }
}

/// The frame of a Front View on `plane` (an origin plane or a planar face,
/// its normal towards the eye), through `origin`.
pub fn front_frame(plane: &Plane, origin: DVec3) -> Option<ViewFrame> {
    let x = plane.x.try_normalize()?;
    let n = plane.x.cross(plane.y).try_normalize()?;
    let y = n.cross(x).normalize();
    Some(ViewFrame { origin, x, y })
}

/// The eye side of a frame (towards the viewer).
fn eye(f: &ViewFrame) -> DVec3 {
    f.x.cross(f.y)
}

/// The frame of the projection view of `parent` seen from `dir`.
pub fn projection_frame(parent: &ViewFrame, dir: Direction) -> ViewFrame {
    let (px, py, pn) = (parent.x, parent.y, eye(parent));
    let (x, y) = match dir {
        Direction::Left => (pn, py),
        Direction::Right => (-pn, py),
        Direction::Top => (px, -pn),
        Direction::Bottom => (px, pn),
        Direction::Rear => (-px, py),
    };
    ViewFrame {
        origin: parent.origin,
        x,
        y,
    }
}

/// An isometric frame: from the front, right and top of `front`.
pub fn isometric_frame(front: &ViewFrame) -> ViewFrame {
    let (px, py, pn) = (front.x, front.y, eye(front));
    let e = (pn + px + py).normalize();
    let x = py.cross(e).normalize();
    let y = e.cross(x);
    ViewFrame {
        origin: front.origin,
        x,
        y,
    }
}

/// The frame that looks at `parent` across the line through `at` with
/// direction `dir2` (in the parent's view plane), from its left side
/// (`flip`: its right side); the origin is the parent's point `at` in
/// space. The view is folded out of the parent about the line: the line
/// keeps its direction on paper, so the view lines up with it.
fn across(parent: &ViewFrame, at: DVec2, dir2: DVec2, flip: bool) -> Option<ViewFrame> {
    let d = dir2.try_normalize()?;
    let n2 = DVec2::new(-d.y, d.x) * if flip { -1.0 } else { 1.0 };
    // Along the line, the eye, and the depth of the parent.
    let l = (parent.x * d.x + parent.y * d.y).normalize();
    let e = (parent.x * n2.x + parent.y * n2.y).normalize();
    let m = e.cross(l);
    Some(ViewFrame {
        origin: parent.origin + parent.x * at.x + parent.y * at.y,
        x: l * d.x - m * d.y,
        y: l * d.y + m * d.x,
    })
}

/// The side of the parent's paper (unit) a view seen from the left of the
/// line `dir2` (`flip`: the right) looks towards.
pub fn across_look(dir2: DVec2, flip: bool) -> DVec2 {
    let d = dir2.normalize_or_zero();
    -DVec2::new(-d.y, d.x) * if flip { -1.0 } else { 1.0 }
}

/// The direction (paper of the parent) of a line at `angle` degrees.
pub fn angle_dir(angle: f64) -> DVec2 {
    let a = angle.to_radians();
    DVec2::new(a.cos(), a.sin())
}

/// The frame of an auxiliary view of `parent`, perpendicular to the line
/// at `angle` degrees.
pub fn auxiliary_frame(parent: &ViewFrame, angle: f64, flip: bool) -> Option<ViewFrame> {
    let f = across(parent, DVec2::ZERO, angle_dir(angle), flip)?;
    Some(ViewFrame {
        origin: parent.origin,
        ..f
    })
}

/// The foot of the parent's origin on the cut line `a` - `b` (view plane).
pub fn cut_foot(a: DVec2, b: DVec2) -> Option<DVec2> {
    let d = (b - a).try_normalize()?;
    Some(a + d * (-a).dot(d))
}

/// The frame of a section of `parent` along the cut line `a` - `b`: its
/// plane holds the line and the parent's line of sight.
pub fn section_frame(parent: &ViewFrame, a: DVec2, b: DVec2, flip: bool) -> Option<ViewFrame> {
    across(parent, cut_foot(a, b)?, b - a, flip)
}

/// The side of the parent's paper a projection view seen from `dir` goes
/// on, unit; `Rear` goes beyond the right (first angle).
pub fn projection_side(dir: Direction, method: Projection) -> DVec2 {
    let first = match dir {
        Direction::Left | Direction::Rear => DVec2::X,
        Direction::Right => -DVec2::X,
        Direction::Top => -DVec2::Y,
        Direction::Bottom => DVec2::Y,
    };
    match (method, dir) {
        (Projection::ThirdAngle, Direction::Rear) => first,
        (Projection::ThirdAngle, _) => -first,
        _ => first,
    }
}

/// Model bounds as the view plane of `frame` sees them.
pub fn bounds_in(frame: &ViewFrame, bounds: (DVec3, DVec3)) -> (DVec2, DVec2) {
    let (lo, hi) = bounds;
    let mut min = DVec2::splat(f64::INFINITY);
    let mut max = DVec2::splat(f64::NEG_INFINITY);
    for i in 0..8 {
        let p = DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        let q = frame.to_plane(p);
        min = min.min(q);
        max = max.max(q);
    }
    (min, max)
}

/// The width, height and depth of model bounds as `frame` sees them.
pub fn size_in(frame: &ViewFrame, bounds: (DVec3, DVec3)) -> DVec3 {
    let (lo, hi) = bounds_in(frame, bounds);
    let side = ViewFrame {
        x: frame.look(),
        ..*frame
    };
    let (near, far) = bounds_in(&side, bounds);
    (hi - lo).extend(far.x - near.x)
}

/// The room views have on `sheet`: inside its frame and above its title
/// block, less a little on each side.
pub fn free_size(sheet: &DrawingSheet) -> DVec2 {
    use crate::drawing_pens::{MARGIN, MARGIN_LEFT};
    let block = title_block_size(sheet).y;
    let edges = DVec2::new(MARGIN_LEFT + MARGIN, 2.0 * MARGIN + block);
    (sheet.size() - edges - DVec2::splat(10.0)).max(DVec2::ONE)
}

/// The size of the title block of `sheet` with the notes and changes on it;
/// zero without any.
pub fn title_block_size(sheet: &DrawingSheet) -> DVec2 {
    use crate::drawing_pens::TITLE_BLOCK;
    let block = match &sheet.template {
        _ if sheet.no_title_block => DVec2::ZERO,
        // A whole frame does not say how large its block is.
        Some(t) => t.block_size().unwrap_or(TITLE_BLOCK),
        None => TITLE_BLOCK,
    };
    match sheet.lists_height() {
        h if h > 0.0 => DVec2::new(block.x.max(TITLE_BLOCK.x), block.y + h),
        _ => block,
    }
}

/// The largest scale of ISO 5455 (1, 2 or 5 times a power of ten to one, or
/// one to that) at which a part `size` wide, high and deep in its first view
/// goes in `room` with the views from its left and from above beside it.
pub fn fitting_scale(size: DVec3, room: DVec2) -> f64 {
    let paper = 2.0 * DVec2::new(GAP, GAP + LABEL_SPACE);
    largest_scale(size.truncate() + DVec2::splat(size.z), paper, room)
}

/// The largest scale of ISO 5455 at which `size` of the model and `paper`
/// millimetres beside it go in `room`.
pub fn largest_scale(size: DVec2, paper: DVec2, room: DVec2) -> f64 {
    let fits = |s: &f64| (size * *s + paper).cmple(room).all();
    let scales = standard_scales();
    let last = scales[scales.len() - 1];
    scales.into_iter().find(fits).unwrap_or(last)
}

/// The scales of ISO 5455, from 50000:1 down to 1:100000.
pub fn standard_scales() -> Vec<f64> {
    let mut scales = Vec::new();
    for e in (0..5).rev() {
        scales.extend([5.0, 2.0, 1.0].map(|m| m * 10f64.powi(e)));
    }
    for e in 0..5 {
        scales.extend([2.0, 5.0, 10.0].map(|m| 1.0 / (m * 10f64.powi(e))));
    }
    scales
}

/// Everything `view` projected, in its view plane, before breaks and
/// limits.
fn projected(view: &View) -> Vec<Prim> {
    let hatch = view.cache.hatch.iter().map(|face| Prim::Area {
        loops: face
            .iter()
            .map(|l| l.iter().map(|p| DVec2::from_array(*p)).collect())
            .collect(),
        pattern: None,
    });
    (view.cache.edges.iter())
        .map(|e| e.prim.prim())
        .chain(hatch)
        .collect()
}

/// The box of everything `view` projected, before breaks and limits.
pub fn projected_box(view: &View) -> Option<(DVec2, DVec2)> {
    prims_box(&projected(view))
}

/// As [`projected_box`], along axes turned by `angle` (radians).
pub fn turned_box(view: &View, angle: f64) -> Option<(DVec2, DVec2)> {
    if angle == 0.0 {
        return projected_box(view);
    }
    let along = DVec2::from_angle(-angle);
    let turned: Vec<Prim> = (projected(view).into_iter())
        .map(|p| match p {
            Prim::Line { a, b } => Prim::Line {
                a: along.rotate(a),
                b: along.rotate(b),
            },
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => Prim::Arc {
                center: along.rotate(center),
                radius,
                start: start - angle,
                end: end - angle,
            },
            Prim::Circle { center, radius } => Prim::Circle {
                center: along.rotate(center),
                radius,
            },
            p => Prim::Polyline {
                points: (prim_points(&p).into_iter())
                    .map(|q| along.rotate(q))
                    .collect(),
                closed: false,
            },
        })
        .collect();
    prims_box(&turned)
}

/// What a view shows, in its view plane: its cache, else the source's
/// bounds seen through its frame, cut to its limit; a detail's own region.
pub fn extent(view: &View, bounds: Option<(DVec3, DVec3)>) -> Option<(DVec2, DVec2)> {
    if let Some((c, half, _)) = view.kind.detail() {
        return Some((c - half, c + half));
    }
    let whole =
        projected_box(view).or_else(|| bounds.map(|b| bounds_in(&view.frame.view_frame(), b)))?;
    let limit = view.shape.limit.as_ref().and_then(|l| {
        prims_box(std::iter::once(&match l.region.clip(1e6) {
            ClipRegion::Circle { center, radius } => Prim::Circle { center, radius },
            ClipRegion::Polygon(points) => Prim::Polyline {
                points,
                closed: true,
            },
        }))
    });
    let Some((lo, hi)) = limit else {
        return Some(whole);
    };
    let cut = (whole.0.max(lo), whole.1.min(hi));
    // A limit beside the part shows nothing: its own box is kept.
    Some(if cut.0.cmplt(cut.1).all() { cut } else { whole })
}

/// Where a view goes beside its parent: the sheet point its frame origin
/// lands on. `anchor` is the sheet point on the parent that the view's
/// view-plane point `k` lines up with, `side` the paper direction (unit) it
/// moves away in; `parent_rect` is the parent's sheet rectangle and
/// `child` the view's view-plane extent, at `scale`.
pub fn beside(
    anchor: DVec2,
    side: DVec2,
    parent_rect: (DVec2, DVec2),
    child: (DVec2, DVec2),
    k: DVec2,
    scale: f64,
) -> DVec2 {
    let corners =
        |(lo, hi): (DVec2, DVec2)| [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
    let reach = corners(parent_rect)
        .iter()
        .map(|c| (*c - anchor).dot(side))
        .fold(0.0_f64, f64::max);
    let back = corners(child)
        .iter()
        .map(|c| -((*c - k) * scale).dot(side))
        .fold(0.0_f64, f64::max);
    let gap = GAP + if side.y < -0.5 { LABEL_SPACE } else { 0.0 };
    anchor + side * (reach + gap + back) - k * scale
}

/// The sheet rectangle of a view, from its view-plane extent.
pub fn sheet_rect(view: &View, extent: Option<(DVec2, DVec2)>) -> (DVec2, DVec2) {
    let (lo, hi) = extent.unwrap_or((DVec2::ZERO, DVec2::ZERO));
    if let Some((lo, hi)) = broken_aslant(view) {
        let on = |p: DVec2| view.position() + p * view.scale;
        return (on(lo), on(hi));
    }
    (view.to_sheet(lo), view.to_sheet(hi))
}

/// The box on paper (model mm from the view's place) of a view broken along
/// a slanted direction, which moves the corners of its extent elsewhere than
/// what lies between them; `None` for every other view.
fn broken_aslant(view: &View) -> Option<(DVec2, DVec2)> {
    let fold = view.fold();
    if fold.is_flat() || view.shape.turn == 0.0 {
        return None;
    }
    let mut prims = projected(view);
    for window in view.windows() {
        prims = (prims.iter())
            .flat_map(|p| p.clipped(&window, true))
            .collect();
    }
    let pieces: Vec<Prim> = prims.iter().flat_map(|p| fold.pieces(p)).collect();
    prims_box(&pieces)
}

// ---- projecting --------------------------------------------------------------------------

/// How far axis lines and centre marks run past the outline, paper mm
/// (ISO 128-24 practice, as `drafting_symbols::Style`).
pub const MARK_OVERSHOOT: f64 = 3.0;

/// Projects `view` of `solids` (in the source's space) into a cache with
/// no fingerprint: hidden-line removal through its frame, a section's cut
/// and hatched faces, a detail clipped to its circle; the axis lines,
/// centre marks and cosmetic threads (of `threads`) its properties ask
/// for.
pub fn project(
    view: &View,
    solids: &[&Solid],
    threads: &[ThreadCylinder],
) -> Result<ViewCache, HlrError> {
    project_parts(view, solids, threads, &Parts::default())
}

/// [`project`] of an open source: its parts are known, so that a section
/// leaves whole those it is asked to and tells them apart in its hatching.
pub fn project_source(view: &View, source: &Resolved) -> Result<ViewCache, HlrError> {
    let shown = source.shown(view.look.unfolded);
    let cast = Cast::of(&shown, &view.look);
    let solids: Vec<&Solid> = cast.solids.iter().map(AsRef::as_ref).collect();
    let made = project_parts(view, &solids, &cast.threads, &cast.parts);
    let mut cache = made.map_err(|e| cast.named(e))?;
    cast.name(&mut cache, &view.look);
    cache.moved = crate::view_cast::moves(&shown, &view.look, &view.frame.view_frame());
    if view.look.second.is_some() && view.shape.openings.is_empty() && view.look.corner.is_none() {
        let frame = view.frame.view_frame();
        let more = second_place(&shown, &view.look, &view.kind, &frame, &cache.edges)?;
        cache.edges.extend(more);
    }
    crate::hatch_looks::choose(&mut cache, view.scale, &Default::default());
    if let (true, Some(flat)) = (view.look.unfolded, &source.flat) {
        cache.marks.extend(bend_marks(view, flat));
    }
    Ok(cache)
}

/// The bend lines of `flat` in a view that looks square at it: seen from
/// behind, what is bent up is bent down.
fn bend_marks(view: &View, flat: &FlatSource) -> Vec<CachedMark> {
    let frame = view.frame.view_frame();
    let towards = -frame.look().dot(flat.plane.normal());
    if towards.abs() < 1.0 - 1e-6 {
        return Vec::new();
    }
    let region = view.kind.detail().map(|(_, _, r)| r);
    let mark = |(ends, note): &([DVec3; 2], BendNote)| {
        let [a, b] = ends.map(|p| frame.to_plane(p));
        let line = Prim::Line { a, b };
        let lines = match &region {
            Some(r) => line.clipped(r, true),
            None => vec![line],
        };
        let first = lines.iter().find_map(|l| match l {
            Prim::Line { a, b } => Some((*a + *b) / 2.0),
            _ => None,
        })?;
        Some(CachedMark {
            kind: CachedMarkKind::Bend,
            lines: lines.iter().filter_map(CachedPrim::of).collect(),
            center: first.to_array(),
            radius: note.radius,
            bend: Some(BendNote {
                up: note.up == (towards > 0.0),
                ..*note
            }),
        })
    };
    flat.bends.iter().filter_map(mark).collect()
}

fn project_parts(
    view: &View,
    solids: &[&Solid],
    threads: &[ThreadCylinder],
    parts: &Parts,
) -> Result<ViewCache, HlrError> {
    let frame = view.frame.view_frame();
    // The defaults on a new view: hidden lines off, fillet boundaries
    // drawn (`View::hidden_lines` turns the first on).
    let opts = HlrOptions {
        hidden: view.hidden_lines,
        smooth: true,
    };
    let keep = |e: &&hlr::ProjectedEdge| e.visible || view.hidden_lines;
    let mut cache = ViewCache::default();
    let detail = view.kind.detail();
    match &view.kind {
        ViewKind::Section { .. } => {
            let s = hlr::section_with(solids, &frame, &opts, &section_options(view, parts))?;
            put_cut(&mut cache, &s.faces, &s.owners, parts);
            cache.edges = s
                .edges
                .iter()
                .filter(keep)
                .filter_map(CachedEdge::of)
                .collect();
        }
        ViewKind::Detail { .. } => {
            // Whole edges, those that reach into the region: a dimension of
            // one cut off by it still measures all of it.
            let region = &detail.as_ref().expect("a detail").2;
            cache.edges = hlr::project(solids, &frame, &opts)?
                .iter()
                .filter(keep)
                .filter(|e| !e.prim.clipped(region, true).is_empty())
                .filter_map(CachedEdge::of)
                .collect();
        }
        _ if !view.shape.openings.is_empty() => {
            let cut = openings(view, solids);
            let how = opened_options(view, parts);
            let v = hlr::broken_out(solids, &frame, &opts, &how, &cut)?;
            put_cut(&mut cache, &v.faces, &v.owners, parts);
            cache.edges = v
                .edges
                .iter()
                .filter(keep)
                .filter_map(CachedEdge::of)
                .collect();
            cache.borders = v
                .borders
                .iter()
                .map(|r| CachedPrim::Polyline {
                    points: r.iter().map(|p| p.to_array()).collect(),
                    closed: false,
                })
                .collect();
        }
        _ if view.look.corner.is_some() => {
            let notch = view.look.corner.as_ref().expect("a cut").notch(view);
            let whole = left_whole(view, parts);
            let v = hlr::notched(solids, &frame, &opts, &whole, &notch)?;
            put_cut(&mut cache, &v.faces, &v.owners, parts);
            cache.hatch_tilts = v.tilts.iter().map(|t| t.to_degrees()).collect();
            cache.edges = v
                .edges
                .iter()
                .filter(keep)
                .filter_map(CachedEdge::of)
                .collect();
        }
        _ => {
            let edges = hlr::project(solids, &frame, &opts)?;
            cache.edges = edges
                .iter()
                .filter(keep)
                .filter_map(CachedEdge::of)
                .collect();
        }
    }
    if view.axes || view.center_marks {
        let overshoot = MARK_OVERSHOOT / view.scale.max(1e-9);
        let mut marks = Vec::new();
        for (pane, region) in panes(view) {
            for mut m in hlr::axes(solids, &pane, overshoot)? {
                if let Some(r) = &region {
                    m.lines = m.lines.iter().flat_map(|l| l.clipped(r, true)).collect();
                }
                marks.push(m);
            }
        }
        for mut m in marks {
            let wanted = match m.kind {
                hlr::MarkKind::Axis => view.axes,
                hlr::MarkKind::Center => view.center_marks,
            };
            if !wanted {
                continue;
            }
            if let Some((_, _, region)) = &detail {
                m.lines = m
                    .lines
                    .iter()
                    .flat_map(|l| l.clipped(region, true))
                    .collect();
            }
            if !m.lines.is_empty() {
                cache.marks.push(CachedMark::of(&m));
            }
        }
    }
    if view.threads && !threads.is_empty() {
        // Each line numbered within its thread: what a thread dimension
        // refers to.
        let mut count = vec![0usize; threads.len()];
        for t in hlr::threads(solids, threads, &frame, &opts)? {
            let k = count.get(t.thread).copied().unwrap_or(0);
            if let Some(c) = count.get_mut(t.thread) {
                *c += 1;
            }
            if !(t.visible || view.hidden_lines) {
                continue;
            }
            let source = (k < crate::drawing::THREAD_LINES).then_some((
                crate::drawing::THREAD_SOURCE,
                t.thread * crate::drawing::THREAD_LINES + k,
            ));
            if let Some((_, _, region)) = &detail {
                if t.prim.clipped(region, true).is_empty() {
                    continue;
                }
            }
            cache.threads.extend(CachedEdge::of(&hlr::ProjectedEdge {
                prim: t.prim,
                visible: t.visible,
                kind: hlr::EdgeKind::Sharp,
                source,
            }));
        }
    }
    Ok(cache)
}

/// Puts the cut faces of a section or of openings into `cache`, with the
/// part each belongs to.
fn put_cut(cache: &mut ViewCache, faces: &[Vec<Vec<DVec2>>], owners: &[usize], parts: &Parts) {
    let row = |solid: &usize| parts.rows.get(*solid).copied().unwrap_or(*solid);
    cache.hatch_parts = owners.iter().map(row).collect();
    if cache.hatch_parts.iter().all(|r| *r == 0) {
        cache.hatch_parts.clear();
    }
    let array = |l: &Vec<DVec2>| l.iter().map(|p| p.to_array()).collect();
    cache.hatch = faces
        .iter()
        .map(|f| f.iter().map(array).collect())
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn front() -> ViewFrame {
        model_front(DVec3::ZERO)
    }

    #[test]
    fn projection_views_look_from_their_side() {
        let f = front();
        // The front looks along +Y (from -Y).
        assert!((f.look() - DVec3::Y).length() < 1e-12);
        let left = projection_frame(&f, Direction::Left);
        assert!((left.look() - DVec3::X).length() < 1e-12);
        let top = projection_frame(&f, Direction::Top);
        assert!((top.look() + DVec3::Z).length() < 1e-12);
        // First angle: the view from the left on the right, the top below.
        assert_eq!(
            projection_side(Direction::Left, Projection::FirstAngle),
            DVec2::X
        );
        assert_eq!(
            projection_side(Direction::Top, Projection::FirstAngle),
            -DVec2::Y
        );
        assert_eq!(
            projection_side(Direction::Top, Projection::ThirdAngle),
            DVec2::Y
        );
        let iso = isometric_frame(&f);
        assert!((iso.look() - DVec3::new(-1.0, 1.0, -1.0).normalize()).length() < 1e-12);
        assert!(iso.x.z.abs() < 1e-12, "the isometric x axis stays level");
    }

    #[test]
    fn a_section_looks_across_its_cut_line() {
        let f = front();
        let s = section_frame(&f, DVec2::new(-50.0, 10.0), DVec2::new(50.0, 10.0), false).unwrap();
        // Along the line, through it, looking down like a top view.
        assert!((s.x - DVec3::X).length() < 1e-12);
        // A vertical cut line stays vertical on paper.
        let v = section_frame(&f, DVec2::new(5.0, -50.0), DVec2::new(5.0, 50.0), false).unwrap();
        assert!((v.y - DVec3::Z).length() < 1e-12);
        assert!((v.look() - DVec3::X).length() < 1e-12);
        assert!((s.origin - DVec3::new(0.0, 0.0, 10.0)).length() < 1e-12);
        assert!((s.look() + DVec3::Z).length() < 1e-12);
        assert_eq!(across_look(DVec2::X, false), -DVec2::Y);
    }

    #[test]
    fn the_scale_leaves_room_for_three_views() {
        // A housing 400 x 300 x 200 on 545 x 540 of free paper: 1:2 takes
        // 300 + 40 by 250 + 64.
        let size = DVec3::new(400.0, 300.0, 200.0);
        assert_eq!(fitting_scale(size, DVec2::new(545.0, 540.0)), 0.5);
        // On a small sheet 1:5; a watch screw is drawn 20:1.
        assert_eq!(fitting_scale(size, DVec2::new(260.0, 200.0)), 0.2);
        let screw = DVec3::new(4.0, 2.0, 2.0);
        assert_eq!(fitting_scale(screw, DVec2::new(260.0, 200.0)), 20.0);
        let front = size_in(&front(), (DVec3::ZERO, DVec3::new(1.0, 2.0, 3.0)));
        assert_eq!(front, DVec3::new(1.0, 3.0, 2.0));
    }

    #[test]
    fn a_view_beside_its_parent_keeps_the_gap() {
        // Parent 100 wide at the origin, child 40 wide: to the right.
        let parent = (DVec2::new(-50.0, -20.0), DVec2::new(50.0, 20.0));
        let child = (DVec2::new(-20.0, -20.0), DVec2::new(20.0, 20.0));
        let p = beside(DVec2::ZERO, DVec2::X, parent, child, DVec2::ZERO, 1.0);
        assert!((p - DVec2::new(50.0 + GAP + 20.0, 0.0)).length() < 1e-9);
    }
}
