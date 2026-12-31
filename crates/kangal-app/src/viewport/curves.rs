// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves drawn and picked as they are, not as the pieces of a mesh
//! (docs/design/view-display.md §7, "Curves"): sketch curves, the rubber
//! line, edges that are marked, cosmetic threads. They are followed anew every frame, as
//! closely as the zoom needs and only where they are in sight.

use super::*;
use kangal_core::kernel::brep::{Edge, Solid};
use kangal_core::kernel::curve::Curve;

/// How far a curve that is picked may stand off the exact one, points.
const PICKED: f64 = 0.05;
/// A curve nearer the eye than this many times the target is followed no
/// closer.
const NEAREST: f64 = 50.0;
/// The most pieces an arc is drawn with.
const ARC: f64 = 512.0;
/// The bulge of an arc over a piece of a mesh, by its length: a piece turns
/// by the 64th part of a circle at the most.
const BULGE: f64 = 0.0125;

impl Viewport {
    /// The pixels a millimetre has at the middle of the view.
    pub(crate) fn pixels_per_millimetre(&self) -> f64 {
        self.cam.scale * f64::from(self.pixels)
    }

    /// Whether what lies between `corners` can be in sight: near `about`
    /// on the screen, by `reach` points to each side.
    fn between(
        &self,
        center: Pos2,
        corners: impl Iterator<Item = DVec3>,
        about: Pos2,
        reach: egui::Vec2,
    ) -> bool {
        let area = Rect::from_center_size(about, 2.0 * reach);
        let mut on_screen = Rect::NOTHING;
        for p in corners {
            let (at, z) = self.cam.project(center, p);
            if self.cam.perspective && z > 0.9 * self.cam.eye_distance() {
                return true;
            }
            on_screen.extend_with(at);
        }
        on_screen.intersects(area)
    }

    /// Half the size of what is looked at. A view that was never drawn (a
    /// test) sees everything.
    fn half(&self) -> egui::Vec2 {
        let half = 0.5 * self.whole.size().max(self.rect.size());
        match half.x > 1.0 && half.y > 1.0 {
            true => half,
            false => egui::Vec2::splat(1e6),
        }
    }

    /// The distance (mm) the setting leaves a curve that has `points` on
    /// it.
    fn drawn_sag(&self, session: &Session, points: impl Iterator<Item = DVec3>) -> f64 {
        let near = match self.cam.perspective {
            false => 1.0,
            true => points
                .map(|p| {
                    let z = (self.cam.rot * (p - self.cam.target)).z;
                    self.cam.magnification(z)
                })
                .fold(1e-3, f64::max)
                .min(NEAREST),
        };
        let px = self.cam.scale * near * f64::from(self.pixels);
        session.cx.view.curve_sag(px)
    }

    /// The pieces to draw a curve of a sketch on `plane` with.
    pub(super) fn curve_segments(
        &self,
        session: &Session,
        center: Pos2,
        plane: &Plane,
        curve: &SketchEntity,
    ) -> Vec<[DVec2; 2]> {
        if matches!(
            curve,
            SketchEntity::Point { .. } | SketchEntity::Line { .. }
        ) {
            return entity_segments(curve);
        }
        let points: Vec<DVec3> = match self.cam.perspective {
            true => (curve.polyline().into_iter())
                .map(|p| plane.point(p, 0.0))
                .collect(),
            false => Vec::new(),
        };
        let sag = self.drawn_sag(session, points.into_iter());
        let half = self.half();
        self.pieces(center, plane, curve, sag, center, half)
    }

    /// The pieces of a curve of a sketch about the cursor at `pos`: exact
    /// within `reach` points of it.
    pub(super) fn curve_near(
        &self,
        center: Pos2,
        plane: &Plane,
        curve: &SketchEntity,
        pos: Pos2,
        reach: f32,
    ) -> Vec<[DVec2; 2]> {
        if matches!(
            curve,
            SketchEntity::Point { .. } | SketchEntity::Line { .. }
        ) {
            return entity_segments(curve);
        }
        let sag = PICKED / self.cam.scale;
        self.pieces(center, plane, curve, sag, pos, egui::Vec2::splat(reach))
    }

    fn pieces(
        &self,
        center: Pos2,
        plane: &Plane,
        curve: &SketchEntity,
        sag: f64,
        about: Pos2,
        reach: egui::Vec2,
    ) -> Vec<[DVec2; 2]> {
        let seen = |lo: DVec2, hi: DVec2| {
            let corners = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
            let corners = corners.into_iter().map(|p| plane.point(p, 0.0));
            self.between(center, corners, about, reach)
        };
        let points = curve.followed(sag, &seen);
        points.windows(2).map(|w| [w[0], w[1]]).collect()
    }

    fn along(
        &self,
        center: Pos2,
        edge: &Edge,
        sag: f64,
        about: Pos2,
        reach: egui::Vec2,
    ) -> Vec<DVec3> {
        let seen = |lo: DVec3, hi: DVec3| {
            let corners = (0..8).map(|k| {
                DVec3::new(
                    if k & 1 == 0 { lo.x } else { hi.x },
                    if k & 2 == 0 { lo.y } else { hi.y },
                    if k & 4 == 0 { lo.z } else { hi.z },
                )
            });
            self.between(center, corners, about, reach)
        };
        edge.curve.followed([edge.t0, edge.t1], sag, &seen)
    }

    /// The points to draw an edge of a body with, over what is there.
    pub(super) fn edge_points(&self, session: &Session, center: Pos2, edge: &Edge) -> Vec<DVec3> {
        let ends = [0.0, 0.25, 0.5, 0.75, 1.0].map(|k| edge.t0 + (edge.t1 - edge.t0) * k);
        let sag = self.drawn_sag(session, ends.into_iter().map(|t| edge.eval(t)));
        let half = self.half();
        self.along(center, edge, sag, center, half)
    }

    /// The points to draw the piece from `a` to `b` of a circle or a helix
    /// about an axis (its origin and direction) with: a cosmetic thread
    /// keeps a few pieces a turn.
    pub(super) fn turn_points(
        &self,
        session: &Session,
        center: Pos2,
        axis: (DVec3, DVec3),
        [a, b]: [DVec3; 2],
    ) -> Vec<DVec3> {
        let turn = Turn::new(axis, [a, b]);
        let along = [a, turn.at(0.5), b];
        if !self.between(center, along.into_iter(), center, self.half()) {
            return vec![a, b];
        }
        let sag = self.drawn_sag(session, along.into_iter());
        let n = arc_pieces(turn.from.length(), turn.angle, sag);
        let mut points: Vec<DVec3> = (0..=n).map(|k| turn.at(k as f64 / n as f64)).collect();
        (points[0], points[n]) = (a, b);
        points
    }

    /// How far the cursor at `pos` is from an edge, points, and the place
    /// of the edge nearest it; `None` beyond `reach`.
    pub(super) fn edge_under(
        &self,
        center: Pos2,
        pos: Pos2,
        edge: &Edge,
        reach: f32,
    ) -> Option<(f32, DVec3)> {
        let sag = PICKED / self.cam.scale;
        let points = self.along(center, edge, sag, pos, egui::Vec2::splat(reach));
        points
            .windows(2)
            .map(|w| {
                let [a, b] = [w[0], w[1]].map(|p| self.cam.project(center, p).0);
                let (d, t) = segment_distance(pos, a, b);
                (d, w[0].lerp(w[1], f64::from(t)))
            })
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

/// A piece of a circle or a helix.
struct Turn {
    origin: DVec3,
    axis: DVec3,
    /// From the axis to the first end, square to it.
    from: DVec3,
    angle: f64,
    /// The heights of the ends along the axis.
    heights: [f64; 2],
}

impl Turn {
    /// The shorter way round from `a` to `b`.
    fn new((origin, axis): (DVec3, DVec3), [a, b]: [DVec3; 2]) -> Turn {
        let heights = [a, b].map(|p| (p - origin).dot(axis));
        let from = a - origin - axis * heights[0];
        let to = b - origin - axis * heights[1];
        Turn {
            origin,
            axis,
            from,
            angle: axis.dot(from.cross(to)).atan2(from.dot(to)),
            heights,
        }
    }

    fn at(&self, t: f64) -> DVec3 {
        let (s, c) = (self.angle * t).sin_cos();
        let height = self.heights[0] + (self.heights[1] - self.heights[0]) * t;
        self.origin + self.axis * height + self.from * c + self.axis.cross(self.from) * s
    }
}

/// The pieces an arc of `radius` and `angle` needs to stand no further than
/// `sag` off its chords.
pub(super) fn arc_pieces(radius: f64, angle: f64, sag: f64) -> usize {
    let step = 2.0 * (1.0 - (sag / radius.max(1e-12)).min(1.0)).acos();
    (angle.abs() / step.max(1e-9)).ceil().clamp(1.0, ARC) as usize
}

/// Whether edge `e` of `solid` is none a mesh draws exactly.
pub(super) fn bends(solid: &Solid, e: usize) -> bool {
    (solid.edges.get(e)).is_some_and(|e| !matches!(e.curve, Curve::Line(_)))
}

/// How far the pieces of the edges of a shape's mesh can stand off the
/// edges, mm.
pub(super) fn bulge(shape: &Built) -> f64 {
    (shape.mesh.each_edge())
        .filter(|(_, e)| bends(&shape.solid, *e))
        .map(|([a, b], _)| BULGE * a.distance(b))
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_of_a_helix_stays_on_it() {
        let (origin, axis) = (DVec3::new(3.0, 0.0, 1.0), DVec3::Z);
        let on = |t: f64| origin + DVec3::new(5.0 * t.cos(), 5.0 * t.sin(), 0.2 * t);
        for [t0, t1] in [[0.3, 0.6], [2.0, 1.2]] {
            let turn = Turn::new((origin, axis), [on(t0), on(t1)]);
            for k in 0..=8 {
                let t = f64::from(k) / 8.0;
                assert!(turn.at(t).distance(on(t0 + (t1 - t0) * t)) < 1e-9);
            }
        }
    }

    #[test]
    fn an_arc_has_the_pieces_it_needs() {
        let half = std::f64::consts::PI;
        for (radius, sag) in [(10.0, 0.3), (1000.0, 0.3), (1000.0, 0.03)] {
            let n = arc_pieces(radius, half, sag);
            let off = |n: usize| radius * (1.0 - (half / n as f64 / 2.0).cos());
            assert!(off(n) <= sag + 1e-9 && off(n - 1) > sag, "{radius} {n}");
        }
        assert_eq!(arc_pieces(1.0, half, 5.0), 1);
        assert_eq!(arc_pieces(1e9, half, 1e-3), ARC as usize);
    }
}
