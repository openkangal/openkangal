// SPDX-License-Identifier: AGPL-3.0-or-later
//! The origin of the part in the 3D view (Tools > Options > Origin display).
//!
//! By default an axis system: three arrows X, Y, Z with heads and letters, in
//! the colours of the compass, and the three reference planes as small corner
//! patches between the arrows. Planes shows the squares of old; Both shows
//! arrows and squares. Everything here is **screen sized**: a length in points
//! divided by the zoom scale, as the plane squares always were, so the origin
//! stays readable at any zoom and never grows with the model.
//!
//! The planes stay pickable (a patch or a square: same result as picking the
//! plane). The arrows are pickable as the part origin's X, Y and Z axes
//! (`FrameRef` without a system, features.md §18), like the axes of an axis
//! system, which are drawn the same way, smaller (`SYSTEM_ARROW`), with
//! their planes as corner patches.
//!
//! What is shown comes from `Session::visible` (`origin_axes`, `plane_squares`,
//! the planes). Everything is depth-tested against the solids like any other
//! wireframe: the part origin's lines through the GPU depth test (or cut into
//! visible pieces by the painter fallback), an axis system's lines cut into
//! visible pieces; a patch's faint fill and a letter are drawn by the egui
//! painter over the scene and left out as soon as a part of them is behind a
//! face. What is selected or pre-highlighted stays visible through solids.

use super::{
    dist_to_segment, palette, pick_radius, plane_slack, preselected_ink, selected_ink,
    vertex_radius, Pick, Viewport, PLANE_SIZE,
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke};
use glam::{DVec2, DVec3};
use kangal_core::command::SelItem;
use kangal_core::kernel::geom::Plane;
use kangal_core::reference::{FramePart, FrameRef, Resolved};
use kangal_core::session::{Session, Visible};

/// The colours of X, Y and Z, here and in the compass.
pub(super) const AXIS_COLORS: [Color32; 3] = [
    Color32::from_rgb(235, 90, 78),
    Color32::from_rgb(98, 205, 96),
    Color32::from_rgb(92, 150, 245),
];
pub(super) const AXIS_NAMES: [&str; 3] = ["X", "Y", "Z"];
const AXES: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

/// Length of an arrow on screen, in points.
pub(super) const ARROW: f64 = 90.0;
/// Length and half width of an arrow head, in points.
const HEAD: f64 = 13.0;
const HEAD_HALF_WIDTH: f64 = 4.5;
/// Where a plane's symbol begins beside its two axes, in points.
///
/// Decided: the three planes stand apart, each with all four edges. When they
/// met at the origin they looked like one box to somebody who sees the
/// program for the first time. The gap is measured on the screen, so it stays
/// at every zoom, and a click in it picks no plane.
const GAP: f64 = ARROW / 10.0;
/// Where a plane's corner patch ends, in points along its axes.
const PATCH: f64 = ARROW * 0.45;
/// Length of an axis system's arrows on screen, in points: smaller than the
/// part origin's.
pub(super) const SYSTEM_ARROW: f64 = ARROW * 0.6;

/// The frames drawn with arrows: the part origin (when its arrows are
/// shown) and every shown axis system, with their arrow length in points.
pub(super) fn frames(
    shown: &Visible,
) -> Vec<(Option<kangal_core::doc::FeatureId>, DVec3, [DVec3; 3], f64)> {
    let mut out = Vec::new();
    if shown.origin_axes {
        out.push((None, DVec3::ZERO, AXES, ARROW));
    }
    for e in &shown.elements {
        if let Resolved::Frame { origin, x, y, z } = e.geometry {
            out.push((Some(e.id), origin, [x, y, z], SYSTEM_ARROW));
        }
    }
    out
}

const AXIS_PARTS: [FramePart; 3] = [FramePart::X, FramePart::Y, FramePart::Z];
const PLANE_PARTS: [FramePart; 3] = [FramePart::Xy, FramePart::Yz, FramePart::Zx];

/// The screen box of an axis letter drawn at `at` with `size` points.
fn letter_box(at: Pos2, size: f32) -> Rect {
    Rect::from_center_size(at, egui::vec2(size * 0.75, size * 1.05))
}

/// Points spread over a quad (corners, edge middles, centre) to test whether
/// a part of it is behind a solid.
fn quad_samples(c: &[DVec3; 4]) -> Vec<DVec3> {
    let mut out = c.to_vec();
    out.extend((0..4).map(|i| (c[i] + c[(i + 1) % 4]) / 2.0));
    out.push((c[0] + c[2]) / 2.0);
    out
}

/// Where the plane symbols begin and end along their axes, in points: the
/// corner patch, or the square.
fn plane_span(squares: bool) -> [f64; 2] {
    [GAP, if squares { PLANE_SIZE } else { PATCH }]
}

/// The corners of a square from `span[0]` to `span[1]` along both axes.
fn square([near, far]: [f64; 2]) -> [DVec2; 4] {
    [(near, near), (far, near), (far, far), (near, far)].map(DVec2::from)
}

impl Viewport {
    /// The segments of the three arrows (shaft and head) in world space, with
    /// the axis each belongs to.
    pub(super) fn arrow_segments(&self) -> Vec<(DVec3, DVec3, usize)> {
        self.frame_arrows(DVec3::ZERO, AXES, ARROW)
    }

    /// The segments of the arrows of a frame at `origin` with `axes`,
    /// `length` points long, with the axis each belongs to.
    pub(super) fn frame_arrows(
        &self,
        origin: DVec3,
        axes: [DVec3; 3],
        length: f64,
    ) -> Vec<(DVec3, DVec3, usize)> {
        let unit = 1.0 / self.cam.scale;
        let k = length / ARROW;
        let toward_viewer = self.cam.rot.inverse() * DVec3::Z;
        let mut out = Vec::new();
        for (i, dir) in axes.into_iter().enumerate() {
            let tip = origin + dir * length * unit;
            // The head lies in the view plane: its width is across the arrow
            // as seen. An arrow pointing at the viewer gets any width.
            let mut side = dir.cross(toward_viewer);
            if side.length() < 1e-6 {
                side = dir.any_orthogonal_vector();
            }
            let side = side.normalize() * HEAD_HALF_WIDTH * k * unit;
            let base = tip - dir * HEAD * k * unit;
            out.push((origin, tip, i));
            out.push((tip, base + side, i));
            out.push((tip, base - side, i));
            out.push((base + side, base - side, i));
        }
        out
    }

    /// The corners of an origin plane's symbol.
    pub(super) fn plane_corners(&self, plane: &Plane, squares: bool) -> [DVec3; 4] {
        square(plane_span(squares)).map(|p| plane.point(p / self.cam.scale, 0.0))
    }

    /// Does an origin plane's symbol hold the point `p` of its plane?
    pub(super) fn plane_holds(&self, p: DVec2, squares: bool) -> bool {
        let [near, far] = plane_span(squares).map(|v| v / self.cam.scale);
        (near..=far).contains(&p.x) && (near..=far).contains(&p.y)
    }

    /// The corner patch of plane `part` of a frame (arrows `length` points
    /// long): the patch of the part origin, as much smaller as the arrows.
    pub(super) fn frame_patch(
        &self,
        origin: DVec3,
        axes: [DVec3; 3],
        part: FramePart,
        length: f64,
    ) -> [DVec3; 4] {
        let k = length / ARROW / self.cam.scale;
        let [x, y, z] = axes;
        let (a, b) = match part {
            FramePart::Yz => (y, z),
            FramePart::Zx => (z, x),
            _ => (x, y),
        };
        square(plane_span(false)).map(|p| origin + (a * p.x + b * p.y) * k)
    }

    /// The part of a frame under the cursor: an arrow's shaft or an axis
    /// system's origin point (whose point `visible` says is not hidden), or
    /// with `patches` an axis system's plane patch holding the cursor. Only
    /// what the session lets be picked.
    pub(super) fn pick_frame(
        &self,
        session: &Session,
        shown: &Visible,
        center: Pos2,
        pos: Pos2,
        patches: bool,
        visible: &dyn Fn(DVec3) -> bool,
    ) -> Option<FrameRef> {
        let screen = |p: DVec3| self.cam.project(center, p).0;
        let pickable = |f: FrameRef| session.pickable(&SelItem::Frame(f));
        let unit = 1.0 / self.cam.scale;
        let mut best: Option<(f32, FrameRef)> = None;
        for (system, origin, axes, length) in frames(shown) {
            let frame = |part| FrameRef { system, part };
            if !patches {
                if system.is_some() {
                    let d = screen(origin).distance(pos) - 1.0;
                    let f = frame(FramePart::Origin);
                    if d <= vertex_radius(session)
                        && visible(origin)
                        && best.is_none_or(|b| d < b.0)
                        && pickable(f)
                    {
                        best = Some((d, f));
                    }
                }
                for (i, dir) in axes.into_iter().enumerate() {
                    let tip = origin + dir * length * unit;
                    let (a, b) = (screen(origin), screen(tip));
                    let d = dist_to_segment(pos, a, b);
                    let ab = b - a;
                    let t = if ab.length_sq() > 0.0 {
                        ((pos - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let f = frame(AXIS_PARTS[i]);
                    if d <= pick_radius(session)
                        && visible(origin.lerp(tip, f64::from(t)))
                        && best.is_none_or(|b| d < b.0)
                        && pickable(f)
                    {
                        best = Some((d, f));
                    }
                }
                continue;
            }
            if system.is_none() {
                continue;
            }
            for part in PLANE_PARTS {
                let c = self.frame_patch(origin, axes, part, length).map(screen);
                let side = |i: usize| {
                    let (a, b) = (c[i], c[(i + 1) % 4]);
                    (b - a).x * (pos - a).y - (b - a).y * (pos - a).x
                };
                let signs: Vec<f32> = (0..4).map(side).collect();
                let inside = signs.iter().all(|s| *s >= 0.0) || signs.iter().all(|s| *s <= 0.0);
                if inside && pickable(frame(part)) {
                    return Some(frame(part));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Is the frame part `f` drawn highlighted: selected, held by the
    /// dialog's boxes, or (`whole`) its axis system selected?
    fn frame_lit(session: &Session, f: FrameRef) -> bool {
        let item = SelItem::Frame(f);
        session.cx.selection.contains(&item)
            || session.cx.held.contains(&item)
            || f.system.is_some_and(|s| session.cx.is_selected(s))
    }

    /// The axis systems (arrows, plane patches, letters) and the highlight
    /// of a hovered or selected arrow of the part origin, over the scene.
    pub(super) fn paint_frames(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
        hovered: Option<&Pick>,
        cursor: Option<Pos2>,
    ) {
        let shown = session.visible();
        let screen = |p: DVec3| self.cam.project(center, p).0;
        let hot = |f: FrameRef| hovered == Some(&Pick::Frame(f));
        for (system, origin, axes, length) in frames(&shown) {
            let frame = |part| FrameRef { system, part };
            if system.is_some() {
                // The plane patches, faint; stronger when hovered or lit.
                for part in PLANE_PARTS {
                    let f = frame(part);
                    let corners = self.frame_patch(origin, axes, part, length);
                    let lit = Self::frame_lit(session, f) || hot(f);
                    if !lit && self.any_occluded(session, center, &quad_samples(&corners)) {
                        continue;
                    }
                    let pts: Vec<Pos2> = corners.iter().map(|p| screen(*p)).collect();
                    let (color, alpha) = if Self::frame_lit(session, f) {
                        (selected_ink(session), 90)
                    } else if hot(f) {
                        (preselected_ink(session), 90)
                    } else {
                        (palette(session).plane, 40)
                    };
                    painter.add(Shape::convex_polygon(
                        pts.clone(),
                        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
                        Stroke::NONE,
                    ));
                    let edge = if hot(f) {
                        Stroke::new(1.5, preselected_ink(session))
                    } else if Self::frame_lit(session, f) {
                        Stroke::new(1.0, color)
                    } else {
                        Stroke::new(1.0, palette(session).plane_edge)
                    };
                    painter.add(Shape::closed_line(pts, edge));
                }
            }
            for (a, b, i) in self.frame_arrows(origin, axes, length) {
                let f = frame(AXIS_PARTS[i]);
                let (color, width) = if hot(f) {
                    (preselected_ink(session), 2.6)
                } else if Self::frame_lit(session, f) {
                    (selected_ink(session), 2.4)
                } else if system.is_some() {
                    // Cut where a solid hides it.
                    let stroke = Stroke::new(1.5, AXIS_COLORS[i]);
                    for [p, q] in self.visible_pieces(session, center, a, b) {
                        painter.line_segment([screen(p), screen(q)], stroke);
                    }
                    continue;
                } else {
                    // The part origin's arrows are in the scene already.
                    continue;
                };
                painter.line_segment([screen(a), screen(b)], Stroke::new(width, color));
            }
            if let Some(id) = system {
                let unit = 1.0 / self.cam.scale;
                let o = screen(origin);
                let f = frame(FramePart::Origin);
                let color = if hot(f) {
                    preselected_ink(session)
                } else if Self::frame_lit(session, f) {
                    selected_ink(session)
                } else {
                    Color32::WHITE
                };
                if color != Color32::WHITE || !self.occluded(session, center, origin) {
                    painter.circle_filled(o, if hot(f) { 3.5 } else { 2.5 }, color);
                }
                for (i, dir) in axes.into_iter().enumerate() {
                    let tip3 = origin + dir * length * unit;
                    let tip = screen(tip3);
                    let away = tip - o;
                    if away.length() < 12.0 {
                        continue;
                    }
                    let at = tip + away.normalized() * 8.0;
                    if self.rect_occluded(session, center, letter_box(at, 10.0), tip3) {
                        continue;
                    }
                    painter.text(
                        at,
                        Align2::CENTER_CENTER,
                        AXIS_NAMES[i],
                        FontId::proportional(10.0),
                        AXIS_COLORS[i],
                    );
                }
                let _ = id;
            }
        }
        // The name of a hovered part beside the cursor.
        if let (Some(Pick::Frame(f)), Some(at)) = (hovered, cursor) {
            painter.text(
                at + egui::vec2(12.0, -12.0),
                Align2::LEFT_BOTTOM,
                session.frame_name(f),
                FontId::proportional(13.0),
                preselected_ink(session),
            );
        }
    }

    /// The four edges of an origin plane's symbol.
    pub(super) fn plane_lines(&self, plane: &Plane, squares: bool) -> [[DVec3; 2]; 4] {
        let c = self.plane_corners(plane, squares);
        std::array::from_fn(|i| [c[i], c[(i + 1) % 4]])
    }

    /// The faint fill of the plane patches (selected and hovered ones
    /// stronger), the outline of a hovered plane, and the letters at the arrow
    /// tips: drawn over the scene.
    pub(super) fn paint_origin_overlay(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
        hovered: Option<&Pick>,
    ) {
        let shown = session.visible();
        let screen = |p: DVec3| self.cam.project(center, p).0;
        for (id, plane) in &shown.planes {
            let hover = matches!(hovered, Some(Pick::Feature(h)) if h == id);
            let selected = session.cx.is_selected(*id);
            let c = self.plane_corners(plane, shown.plane_squares);
            let slack = plane_slack(session, *id);
            let behind = |p: &DVec3| self.occluded_by(session, center, screen(*p), *p, slack);
            if !hover && !selected && quad_samples(&c).iter().any(behind) {
                continue;
            }
            let pts: Vec<Pos2> = c.iter().map(|p| self.cam.project(center, *p).0).collect();
            let (color, alpha) = if selected {
                (selected_ink(session), 90)
            } else if hover {
                (preselected_ink(session), 90)
            } else {
                (palette(session).plane, 40)
            };
            // A square is only an outline, as it always was; its highlight
            // is the colour of its lines and, hovered, a fill.
            if !shown.plane_squares || hover || selected {
                painter.add(Shape::convex_polygon(
                    pts.clone(),
                    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
                    Stroke::NONE,
                ));
            }
            if hover {
                painter.add(Shape::closed_line(
                    pts,
                    Stroke::new(2.0, preselected_ink(session)),
                ));
            }
        }
        if shown.origin_axes {
            let unit = 1.0 / self.cam.scale;
            let origin = self.cam.project(center, DVec3::ZERO).0;
            for (i, dir) in AXES.into_iter().enumerate() {
                let tip3 = dir * ARROW * unit;
                let tip = self.cam.project(center, tip3).0;
                let away = tip - origin;
                // An arrow seen end on has no direction to put a letter along.
                if away.length() < 12.0 {
                    continue;
                }
                // A letter is hidden as soon as a part of it is behind a face.
                let at = tip + away.normalized() * 9.0;
                if self.rect_occluded(session, center, letter_box(at, 12.0), tip3) {
                    continue;
                }
                painter.text(
                    at,
                    Align2::CENTER_CENTER,
                    AXIS_NAMES[i],
                    FontId::proportional(12.0),
                    AXIS_COLORS[i],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewport::looking;
    use eframe::egui::{epaint::ColorMode, Rect};
    use kangal_core::options::{Options, OriginDisplay};

    /// An empty part seen in the isometric view.
    fn part_and_view() -> (Session, Viewport, Pos2) {
        let s = Session::new();
        let mut vp = Viewport {
            rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 800.0)),
            ..Default::default()
        };
        vp.cam.rot = looking(DVec3::new(-1.0, 1.0, 0.0), DVec3::new(-1.0, -1.0, 2.0));
        vp.cam = vp.fit(&s, vp.rect);
        let center = vp.rect.center();
        (s, vp, center)
    }

    fn set_origin(s: &mut Session, display: OriginDisplay) {
        let mut options = Options::default();
        options.origin_display = display;
        s.set_options(options);
    }

    /// The screen position of the point `at` screen points along both axes
    /// of plane number `i`.
    fn on_plane(vp: &Viewport, s: &Session, center: Pos2, i: usize, at: f64) -> Pos2 {
        let plane = s.visible().planes[i].1;
        let mm = at / vp.cam.scale;
        vp.cam
            .project(center, plane.point(DVec2::new(mm, mm), 0.0))
            .0
    }

    #[test]
    fn a_patch_is_picked_as_its_plane_and_starts_a_sketch() {
        let (mut s, vp, center) = part_and_view();
        let xy = s.cx.doc.state.features[0].id;
        assert_eq!(s.visible().planes[0].0, xy);
        // Between the arrows, before the patch begins: no plane.
        let before = on_plane(&vp, &s, center, 0, GAP * 0.7);
        assert_ne!(vp.pick(&s, center, before), Some(Pick::Feature(xy)));
        // Inside the patch: the plane.
        let inside = on_plane(&vp, &s, center, 0, PATCH * 0.5);
        assert_eq!(vp.pick(&s, center, inside), Some(Pick::Feature(xy)));
        // Beyond the patch, where the old square lay: not this plane.
        let outside = on_plane(&vp, &s, center, 0, PLANE_SIZE * 0.7);
        assert_ne!(vp.pick(&s, center, outside), Some(Pick::Feature(xy)));
        // The same click starts a sketch on the plane, as before.
        assert!(s.run("sketch"));
        s.click(xy, false);
        assert!(s.cx.active_sketch.is_some());
    }

    #[test]
    fn the_three_planes_stand_apart() {
        let (s, vp, _) = part_and_view();
        let shown = s.visible();
        for squares in [false, true] {
            let all: Vec<_> = (shown.planes.iter())
                .map(|(_, plane)| vp.plane_corners(plane, squares))
                .collect();
            for (i, one) in all.iter().enumerate() {
                for other in &all[i + 1..] {
                    let near = (one.iter())
                        .flat_map(|p| other.iter().map(move |q| p.distance(*q)))
                        .fold(f64::INFINITY, f64::min);
                    assert!(near * vp.cam.scale > GAP, "{near}");
                }
            }
        }
    }

    #[test]
    fn the_option_switches_what_is_picked_and_drawn() {
        let (mut s, vp, center) = part_and_view();
        let xy = s.cx.doc.state.features[0].id;
        let beyond = on_plane(&vp, &s, center, 0, PLANE_SIZE * 0.7);
        for (display, arrows, picked) in [
            (OriginDisplay::Axis, 12, false),
            (OriginDisplay::Planes, 0, true),
            (OriginDisplay::Both, 12, true),
        ] {
            set_origin(&mut s, display);
            let shown = s.visible();
            let drawn = if shown.origin_axes {
                vp.arrow_segments().len()
            } else {
                0
            };
            assert_eq!(drawn, arrows, "{display:?}");
            assert_eq!(
                vp.pick(&s, center, beyond) == Some(Pick::Feature(xy)),
                picked,
                "{display:?}"
            );
        }
    }

    #[test]
    fn an_arrow_is_picked_as_the_part_origin_axis() {
        use kangal_core::reference::{FramePart, FrameRef};
        let (s, vp, center) = part_and_view();
        let o = vp.cam.project(center, DVec3::ZERO).0;
        let tip = vp.cam.project(center, DVec3::Z * (ARROW / vp.cam.scale)).0;
        let at = o + (tip - o) * (2.0 / 3.0);
        assert_eq!(
            vp.pick(&s, center, at),
            Some(Pick::Frame(FrameRef::origin(FramePart::Z)))
        );
    }

    #[test]
    fn hidden_arrows_are_not_drawn_or_picked_until_the_space_is_swapped() {
        use kangal_core::reference::{FramePart, FrameRef};
        let (mut s, vp, center) = part_and_view();
        let o = vp.cam.project(center, DVec3::ZERO).0;
        let tip = vp.cam.project(center, DVec3::Z * (ARROW / vp.cam.scale)).0;
        let at = o + (tip - o) * (2.0 / 3.0);
        let z = Some(Pick::Frame(FrameRef::origin(FramePart::Z)));
        // Hide/Show on the picked arrow hides the three.
        s.click_frame(FrameRef::origin(FramePart::Z), false);
        assert!(s.run("hide_show"));
        assert!(frames(&s.visible()).is_empty());
        assert_ne!(vp.pick(&s, center, at), z);
        assert_eq!(overlay(&vp, &s, center, None), (false, 0), "no letters");
        // The swapped space shows them: picked there and shown again.
        assert!(s.run("swap_visible_space"));
        assert_eq!(frames(&s.visible()).len(), 1);
        assert_eq!(vp.pick(&s, center, at), z);
        s.click_frame(FrameRef::origin(FramePart::Z), false);
        assert!(s.run("hide_show"));
        assert!(s.run("swap_visible_space"));
        assert_eq!(vp.pick(&s, center, at), z);
        assert_eq!(overlay(&vp, &s, center, None), (false, 3));
    }

    #[test]
    fn arrows_have_a_fixed_size_on_screen() {
        let (_, mut vp, center) = part_and_view();
        let length = |vp: &Viewport| {
            let (a, b, _) = vp.arrow_segments()[0];
            (vp.cam.project(center, b).0 - vp.cam.project(center, a).0).length()
        };
        let before = length(&vp);
        vp.cam.scale *= 7.0;
        assert!((length(&vp) - before).abs() < 1e-3, "zooming keeps it");
        assert!(before > 20.0, "readable: {before}");
    }

    /// Runs the overlay: whether a hover outline was drawn, and how many
    /// letters.
    fn overlay(vp: &Viewport, s: &Session, center: Pos2, hovered: Option<&Pick>) -> (bool, usize) {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            vp.paint_origin_overlay(ui.painter(), s, center, hovered);
        });
        output.textures_delta.clear();
        let shapes: Vec<&Shape> = output.shapes.iter().map(|c| &c.shape).collect();
        let outline = shapes.iter().any(|shape| {
            matches!(shape, Shape::Path(p) if p.stroke.color == ColorMode::Solid(super::super::PRESELECTED))
        });
        let letters = shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Text(_)))
            .count();
        (outline, letters)
    }

    #[test]
    fn a_hovered_plane_is_highlighted_and_the_letters_follow_the_option() {
        let (mut s, vp, center) = part_and_view();
        let xy = s.cx.doc.state.features[0].id;
        assert_eq!(overlay(&vp, &s, center, None), (false, 3));
        assert_eq!(
            overlay(&vp, &s, center, Some(&Pick::Feature(xy))),
            (true, 3)
        );
        set_origin(&mut s, OriginDisplay::Planes);
        assert_eq!(
            overlay(&vp, &s, center, Some(&Pick::Feature(xy))),
            (true, 0)
        );
    }

    /// A cube of 60 mm centred on the origin, seen in the isometric view
    /// fitted to it: the whole origin is inside it.
    fn cube_over_the_origin() -> (Session, Viewport, Pos2) {
        use kangal_core::command::FieldValue;
        use kangal_core::sketch::SketchEntity;
        let mut s = Session::new();
        assert!(s.run("sketch"));
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let sk = s.cx.active_sketch.unwrap();
        let p = [(-30.0, -30.0), (30.0, -30.0), (30.0, 30.0), (-30.0, 30.0)];
        let sketch = s.cx.doc.sketch_mut(sk).unwrap();
        for i in 0..4 {
            let (a, b) = (p[i], p[(i + 1) % 4]);
            sketch.add(SketchEntity::Line {
                a: DVec2::new(a.0, a.1),
                b: DVec2::new(b.0, b.1),
            });
        }
        assert!(s.run("exit_sketch"));
        assert!(s.run("pad"));
        s.set_field("f_length", FieldValue::Length(30.0));
        s.set_field("f_length2", FieldValue::Length(30.0));
        s.ok();
        assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
        s.click_empty();
        let mut vp = Viewport {
            rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 800.0)),
            ..Default::default()
        };
        vp.cam.rot = looking(DVec3::new(-1.0, 1.0, 0.0), DVec3::new(-1.0, -1.0, 2.0));
        vp.cam = vp.fit(&s, vp.rect);
        let center = vp.rect.center();
        (s, vp, center)
    }

    #[test]
    fn a_solid_over_the_origin_hides_its_arrows_letters_and_patches() {
        let (mut s, vp, center) = cube_over_the_origin();
        // The arrows are shorter than the cube's half side: all inside.
        let half = 30.0 * vp.cam.scale;
        assert!(ARROW < half, "the arrows fit in the cube: {half}");
        for (a, b, _) in vp.arrow_segments() {
            assert!(vp.visible_pieces(&s, center, a, b).is_empty());
        }
        // No letter and no patch fill over the faces.
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            vp.paint_origin_overlay(ui.painter(), &s, center, None);
        });
        output.textures_delta.clear();
        assert!(
            output.shapes.is_empty(),
            "nothing of the origin shows on the cube"
        );
        // A hovered plane stays visible through it (the highlight rule).
        let xy = s.cx.doc.state.features[0].id;
        assert_eq!(
            overlay(&vp, &s, center, Some(&Pick::Feature(xy))),
            (true, 0)
        );
        // In wireframe nothing hides it.
        s.cx.display.mode = kangal_core::command::ViewMode::Wireframe;
        assert_eq!(overlay(&vp, &s, center, None), (false, 3));
        let (a, b, _) = vp.arrow_segments()[0];
        assert_eq!(vp.visible_pieces(&s, center, a, b), vec![[a, b]]);
    }

    #[test]
    fn a_line_through_a_solid_is_cut_where_the_solid_hides_it() {
        let (s, vp, center) = cube_over_the_origin();
        // Along x through the cube and out to 100 mm on both sides: the
        // parts outside the cube are seen, the part inside is not.
        let (a, b) = (DVec3::new(-100.0, 0.0, 0.0), DVec3::new(100.0, 0.0, 0.0));
        let pieces = vp.visible_pieces(&s, center, a, b);
        assert!(!pieces.is_empty());
        for [p, q] in &pieces {
            let mid = (*p + *q) / 2.0;
            assert!(
                mid.x.abs() > 25.0,
                "a visible piece lies outside: {pieces:?}"
            );
        }
        // Kept between frames, and worked out anew when the solid is hidden.
        assert_eq!(vp.visible_pieces(&s, center, a, b), pieces);
        let mut s = s;
        let body = s.cx.build.shapes[0].feature;
        s.click(body, false);
        assert!(s.run("hide_show"));
        assert_eq!(vp.visible_pieces(&s, center, a, b), vec![[a, b]]);
        assert!(s.run("undo"));
        // A point inside is hidden; one above the cube is not.
        assert!(vp.occluded(&s, center, DVec3::ZERO));
        assert!(!vp.occluded(&s, center, DVec3::new(0.0, 0.0, 80.0)));
    }
}
