// SPDX-License-Identifier: AGPL-3.0-or-later
//! Visibility: what the faces of the solids hide from the eye.

use super::*;
use std::collections::HashMap;

/// The model, the camera, the centre of the view, the number of the meshes
/// the bodies are drawn with (`Finers::stamp`), what is shown, and the
/// section.
type VeilKey = (
    u64,
    Camera,
    Pos2,
    u64,
    Vec<FeatureId>,
    kangal_core::view_settings::Section,
);

/// The visible pieces of the symbols, kept while the model, its meshes, what
/// is shown and the camera stay: a still view costs no rays.
#[derive(Default)]
pub(super) struct Veil {
    key: Option<VeilKey>,
    /// By the ends of a line and its slack.
    pieces: HashMap<[u64; 7], Vec<[DVec3; 2]>>,
}

impl Veil {
    fn pieces(
        &mut self,
        session: &Session,
        (cam, center, meshes): (&Camera, Pos2, u64),
        [a, b]: [DVec3; 2],
        slack: f64,
        work_out: impl FnOnce() -> Vec<[DVec3; 2]>,
    ) -> Vec<[DVec3; 2]> {
        let shown = session
            .cx
            .build
            .shapes
            .iter()
            .map(|s| s.feature)
            .filter(|&f| session.shows_solid(f))
            .collect();
        let key = Some((
            session.generation,
            *cam,
            center,
            meshes,
            shown,
            session.cx.view.section,
        ));
        if self.key != key {
            self.key = key;
            self.pieces.clear();
        }
        let ends = [a.x, a.y, a.z, b.x, b.y, b.z, slack].map(f64::to_bits);
        self.pieces.entry(ends).or_insert_with(work_out).clone()
    }
}

/// Screen points of depth by which a face must lie in front of the symbol of
/// the origin plane `id` to hide it. Below zero the plane is hidden also by a
/// face it lies in: on a flat part it would run over the whole drawing. Where
/// it is selected, or a running command can take it, it stays in sight.
pub(super) fn plane_slack(session: &Session, id: FeatureId) -> f64 {
    let asked = session.active_id().is_some() && session.pickable(&SelItem::Feature(id));
    if asked || session.cx.is_selected(id) {
        SYMBOL_SLACK
    } else {
        -SYMBOL_SLACK
    }
}

impl Viewport {
    /// Whether a visible solid lies between the camera and the world point.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn is_hidden(&self, session: &Session, p: DVec3) -> bool {
        self.point_hidden(session, self.rect.center(), p)
    }

    /// Whether the cursor at the world point `p` is on a face at `p`: the
    /// nearest face under it is there, not in front, behind or edge-on (a test
    /// helper picks the view a person would click a face in).
    #[cfg(test)]
    pub fn shows_face_at(&self, session: &Session, p: DVec3) -> bool {
        if !faces_hide(session) {
            return false;
        }
        let center = self.rect.center();
        let ray = self.cam.ray(center, self.cam.project(center, p).0);
        let depth = (p - ray.origin).dot(ray.dir);
        let slack = 2.0 / self.cam.scale;
        session
            .cx
            .build
            .shapes
            .iter()
            .filter(|s| session.shows_solid(s.feature))
            .filter_map(|s| cut::cast(session, &self.finers, s, &ray).map(|(d, _)| d))
            .fold(None, |best: Option<f64>, d| {
                Some(best.map_or(d, |b| b.min(d)))
            })
            .is_some_and(|d| (d - depth).abs() <= slack)
    }

    /// Whether a shown solid hides a wireframe symbol (origin, axis system,
    /// reference element) drawn at screen position `at` with the depth of
    /// `p`: a ray through `at` meets a face more than `SYMBOL_SLACK` in front
    /// of `p`. A symbol lying in a face is not hidden by it, as an edge is
    /// not. Nothing is hidden where faces are not drawn (wireframe).
    pub(crate) fn occluded_at(&self, session: &Session, center: Pos2, at: Pos2, p: DVec3) -> bool {
        self.occluded_by(session, center, at, p, SYMBOL_SLACK)
    }

    /// `occluded_at` with `slack` screen points of depth.
    pub(super) fn occluded_by(
        &self,
        session: &Session,
        center: Pos2,
        at: Pos2,
        p: DVec3,
        slack: f64,
    ) -> bool {
        if !faces_hide(session) {
            return false;
        }
        let ray = self.cam.ray(center, at);
        let depth = (p - ray.origin).dot(ray.dir);
        let slack = slack / self.cam.scale;
        session
            .cx
            .build
            .shapes
            .iter()
            .filter(|s| session.shows_solid(s.feature))
            .any(|s| cut::blocked(session, &self.finers, s, &ray, depth - slack))
    }

    /// `occluded_at` at the point's own pixel.
    pub(crate) fn occluded(&self, session: &Session, center: Pos2, p: DVec3) -> bool {
        self.occluded_at(session, center, self.cam.project(center, p).0, p)
    }

    /// Whether any of `points` is hidden by a solid: a symbol drawn as one
    /// piece (a patch's fill, a letter) is left out as soon as a part of it
    /// is behind a face.
    pub(crate) fn any_occluded(&self, session: &Session, center: Pos2, points: &[DVec3]) -> bool {
        points.iter().any(|p| self.occluded(session, center, *p))
    }

    /// Whether a screen rectangle (a letter) standing for the point `p` is
    /// hidden: `p` itself is behind a face, or a face lies in front of a
    /// corner or the centre of the rectangle by more than twice the rectangle's
    /// size (a letter beside a point on an edge stays; one over a face in
    /// front of its point goes).
    pub(crate) fn rect_occluded(
        &self,
        session: &Session,
        center: Pos2,
        rect: Rect,
        p: DVec3,
    ) -> bool {
        let size = 2.0 * f64::from(rect.size().max_elem());
        self.occluded(session, center, p)
            || [
                rect.center(),
                rect.left_top(),
                rect.right_top(),
                rect.left_bottom(),
                rect.right_bottom(),
            ]
            .into_iter()
            .any(|at| self.occluded_by(session, center, at, p, size))
    }

    /// The pieces of the model segment `a`..`b` that no solid hides, the
    /// segment being cut into samples a few screen points apart (a wireframe
    /// symbol drawn by the painter, depth-tested as the GPU tests its lines).
    pub(crate) fn visible_pieces(
        &self,
        session: &Session,
        center: Pos2,
        a: DVec3,
        b: DVec3,
    ) -> Vec<[DVec3; 2]> {
        self.pieces_before(session, center, [a, b], SYMBOL_SLACK)
    }

    /// `visible_pieces` with `slack` screen points of depth.
    pub(super) fn pieces_before(
        &self,
        session: &Session,
        center: Pos2,
        [a, b]: [DVec3; 2],
        slack: f64,
    ) -> Vec<[DVec3; 2]> {
        if !faces_hide(session) || session.cx.build.shapes.is_empty() {
            return vec![[a, b]];
        }
        // The rays meet the meshes that are drawn: a finer one that came in
        // while the view rests hides other pieces.
        let seen = (&self.cam, center, self.finers.stamp());
        self.veil
            .borrow_mut()
            .pieces(session, seen, [a, b], slack, || {
                self.cut_by_solids(session, center, [a, b], slack)
            })
    }

    /// `visible_pieces` worked out: a ray for every sample.
    fn cut_by_solids(
        &self,
        session: &Session,
        center: Pos2,
        [a, b]: [DVec3; 2],
        slack: f64,
    ) -> Vec<[DVec3; 2]> {
        let length = self
            .cam
            .project(center, a)
            .0
            .distance(self.cam.project(center, b).0);
        let n = ((length / SYMBOL_STEP).ceil() as usize).clamp(1, 96);
        let shown: Vec<bool> = (0..=n)
            .map(|i| {
                let p = a.lerp(b, i as f64 / n as f64);
                !self.occluded_by(session, center, self.cam.project(center, p).0, p, slack)
            })
            .collect();
        let mut out = Vec::new();
        let mut start: Option<usize> = None;
        for (i, &seen) in shown.iter().enumerate() {
            match (seen, start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    if i - 1 > s {
                        out.push([
                            a.lerp(b, s as f64 / n as f64),
                            a.lerp(b, (i - 1) as f64 / n as f64),
                        ]);
                    }
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = start {
            if n > s {
                out.push([a.lerp(b, s as f64 / n as f64), b]);
            }
        }
        out
    }

    /// Whether a visible solid lies between the camera and `p`: a ray through
    /// the point's pixel meets a face nearer than the point (the same test that
    /// hides vertices and edges when picking). Nothing is hidden in wireframe.
    pub(super) fn point_hidden(&self, session: &Session, center: Pos2, p: DVec3) -> bool {
        if !faces_hide(session) {
            return false;
        }
        let ray = self.cam.ray(center, self.cam.project(center, p).0);
        let depth = (p - ray.origin).dot(ray.dir);
        let slack = HIDDEN_SLACK / self.cam.scale;
        session
            .cx
            .build
            .shapes
            .iter()
            .filter(|s| session.shows_solid(s.feature))
            .any(|s| cut::blocked(session, &self.finers, s, &ray, depth - slack))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mesh that comes in while the view rests hides other pieces: they
    /// are worked out again, and only then.
    #[test]
    fn a_finer_mesh_renews_the_pieces() {
        let (session, view) = (Session::new(), Viewport::default());
        let mut veil = Veil::default();
        let line = [DVec3::ZERO, DVec3::X];
        let mut worked = 0;
        for (meshes, expected) in [(0, 1), (0, 1), (1, 2), (1, 2)] {
            let seen = (&view.cam, Pos2::ZERO, meshes);
            veil.pieces(&session, seen, line, SYMBOL_SLACK, || {
                worked += 1;
                vec![line]
            });
            assert_eq!(worked, expected, "{meshes}");
        }
    }
}
