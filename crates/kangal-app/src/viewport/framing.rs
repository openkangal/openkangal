// SPDX-License-Identifier: AGPL-3.0-or-later
//! Framing: fitting the document, view requests, view memory and the
//! animation between two views.

use super::*;

/// Corner `i` (0 to 7) of a box.
fn corner(lo: DVec3, hi: DVec3, i: usize) -> DVec3 {
    DVec3::new(
        if i & 1 == 0 { lo.x } else { hi.x },
        if i & 2 == 0 { lo.y } else { hi.y },
        if i & 4 == 0 { lo.z } else { hi.z },
    )
}

/// The box about each result shown.
fn shown_boxes(session: &Session) -> Vec<(DVec3, DVec3)> {
    let shapes = match session.scene() {
        Some(scene) => scene.shapes.iter(),
        None => session.cx.build.shapes.iter(),
    };
    shapes.filter_map(|s| s.mesh.bounds()).collect()
}

/// The box about `boxes` turned by `rot`: what is seen of them. Empty
/// (inverted) without any.
fn seen(rot: DQuat, boxes: &[(DVec3, DVec3)]) -> (DVec3, DVec3) {
    (boxes.iter())
        .flat_map(|&(l, h)| (0..8).map(move |i| rot * corner(l, h, i)))
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        })
}

impl Viewport {
    /// The camera of the document shown now, to keep while another is
    /// shown; a camera animation still running is taken as finished.
    pub fn memory(&self) -> ViewMemory {
        ViewMemory {
            cam: self.goal.unwrap_or(self.cam),
            saved: self.saved,
            fitted: self.fitted,
        }
    }

    /// Shows another document: its camera, or for one never shown the
    /// starting view, fitted to it once it draws. Drags in progress end.
    pub fn show_document(&mut self, memory: Option<ViewMemory>) {
        let fresh = Viewport::default();
        let m = memory.unwrap_or(ViewMemory {
            cam: fresh.cam,
            saved: None,
            fitted: false,
        });
        self.cam = m.cam;
        self.saved = m.saved;
        self.fitted = m.fitted;
        self.goal = None;
        self.navigating = false;
        self.compass_drag = None;
        self.rotation = None;
        self.trap = None;
        self.sketch_drag = None;
        self.label_drag = None;
        self.command_drag = false;
        self.handle_drag = None;
        self.untaken_press = None;
        self.history = Default::default();
        self.drop_panes();
        self.draw_all_again();
    }

    #[cfg(test)]
    pub fn camera_target(&self) -> DVec3 {
        self.cam.target
    }

    /// Looks along `right` x `up` at the whole part (snapshots of views
    /// no standard view gives, such as an isometric view from below).
    #[cfg(all(test, feature = "snapshots"))]
    pub fn look_for_tests(&mut self, session: &Session, right: DVec3, up: DVec3) {
        self.goal = None;
        self.cam.rot = looking(right, up);
        self.cam = self.fit(session, self.rect);
    }

    pub(super) fn fit(&self, session: &Session, rect: Rect) -> Camera {
        self.fit_boxes(&shown_boxes(session), self.clear_of_legend(session, rect))
    }

    /// The extent of one feature in space: a solid, a sketch's curves, or the
    /// origin plane symbol.
    fn feature_bounds(&self, session: &Session, id: FeatureId) -> Option<(DVec3, DVec3)> {
        let grow = |points: &mut dyn Iterator<Item = DVec3>| {
            let first = points.next()?;
            Some(points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
        };
        if let Some(shape) = session.cx.build.shape(id) {
            return shape.mesh.bounds();
        }
        let doc = &session.cx.doc;
        match &doc.feature(id)?.kind {
            FeatureKind::Plane(plane) => {
                let squares = session.visible().plane_squares;
                grow(&mut self.plane_corners(plane, squares).into_iter())
            }
            FeatureKind::Sketch(sketch) => {
                let plane = session.cx.sketch_plane(id)?;
                // Infinite lines have no extent to fit.
                grow(
                    &mut sketch
                        .elements
                        .iter()
                        .filter(|e| !e.infinite)
                        .flat_map(|e| entity_segments(&e.curve))
                        .flatten()
                        .map(|p| plane.point(p, 0.0)),
                )
            }
            _ => None,
        }
    }

    /// The camera looking as it does now (or will at the end of its way) at
    /// all of `boxes`, each a lowest and a highest corner; without any at a
    /// cube of 100 about the origin. What is seen of them from this side
    /// fills four fifths of the view, but a thing seen from its thin end
    /// stays small enough to be turned without leaving the view far.
    fn fit_boxes(&self, boxes: &[(DVec3, DVec3)], rect: Rect) -> Camera {
        const MOST_OVER_ALL_SIDES: f64 = 1.6;
        let cube = [(DVec3::splat(-50.0), DVec3::splat(50.0))];
        let most = if boxes.is_empty() {
            1.0
        } else {
            MOST_OVER_ALL_SIDES
        };
        let boxes = if boxes.is_empty() { &cube } else { boxes };
        let cam = self.goal.unwrap_or(self.cam);
        let (lo, hi) = seen(DQuat::IDENTITY, boxes);
        let seen = seen(cam.rot, boxes);
        let (w, h) = (rect.width() as f64, rect.height() as f64);
        let room = |have: f64, need: f64| 0.8 * have / need.max(1.0);
        let extent = seen.1 - seen.0;
        let tight = room(w, extent.x).min(room(h, extent.y));
        let any_side = room(w.min(h), (hi - lo).length());
        Camera {
            target: cam.rot.inverse() * ((seen.0 + seen.1) / 2.0),
            scale: tight.min(most * any_side).max(1.0e-3),
            ..cam
        }
    }

    /// [`Self::fit_boxes`] in the middle of the view; where the tree or an
    /// open dialog would lie over them there, in the part of the view these
    /// leave free: what is fitted is mostly clicked next.
    pub(super) fn fit_uncovered(&self, boxes: &[(DVec3, DVec3)], rect: Rect) -> Camera {
        let cam = self.fit_boxes(boxes, rect);
        let (lo, hi) = seen(cam.rot, boxes);
        let size = (hi - lo) * cam.scale;
        if boxes.is_empty() {
            return cam;
        }
        let drawn = Rect::from_center_size(rect.center(), egui::vec2(size.x as f32, size.y as f32));
        let covered = |r: Option<Rect>| r.is_some_and(|r| r.intersects(drawn));
        if !covered(self.covered) && !covered(self.tree) {
            return cam;
        }
        // Right of the tree, and there left of or below the window: where
        // the model comes out largest.
        let clear = match self.tree {
            Some(t) if covered(self.tree) => {
                Rect::from_min_max(egui::pos2(t.max.x, rect.min.y), rect.max)
            }
            _ => rect,
        };
        let strips = match self.covered.filter(|w| w.intersects(clear)) {
            Some(w) => vec![
                Rect::from_min_max(clear.min, egui::pos2(w.min.x, clear.max.y)),
                Rect::from_min_max(egui::pos2(clear.min.x, w.max.y), clear.max),
            ],
            None => vec![clear],
        };
        // A sliver is no place for a model: the whole view then.
        let (w, h) = (0.25 * rect.width(), 0.25 * rect.height());
        (strips.into_iter())
            .filter(|r| r.width() >= w && r.height() >= h)
            .map(|free| (self.fit_boxes(boxes, free), free))
            .max_by(|a, b| a.0.scale.total_cmp(&b.0.scale))
            .map_or(cam, |(cam, free)| Self::moved_to(cam, free, rect))
    }

    /// `cam` with what it has at the middle of the view `rect` in the
    /// middle of its part `free`.
    fn moved_to(mut cam: Camera, free: Rect, rect: Rect) -> Camera {
        let off = free.center() - rect.center();
        let shift = DVec3::new(off.x as f64, -off.y as f64, 0.0) / cam.scale;
        cam.target -= cam.rot.inverse() * shift;
        cam
    }

    /// Carries out the camera requests of the session, oldest first. The
    /// view remembered for leaving the Sketcher (`saved`) is set by `Save`,
    /// taken by `Restore`, and dropped as soon as the workbench is no
    /// longer the Sketcher: a view from before another document, or from a
    /// sketch left without a `Restore`, must never come back.
    pub(super) fn apply_view_request(&mut self, session: &mut Session, rect: Rect) {
        // Without a size the requests wait for a frame that has one.
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return;
        }
        for req in std::mem::take(&mut session.cx.view_requests) {
            self.apply_one(session, req, rect);
        }
        if session.cx.workbench != WorkbenchId::Sketcher {
            self.saved = None;
        }
    }

    pub(super) fn apply_one(&mut self, session: &Session, req: ViewRequest, rect: Rect) {
        // A degenerate pair of directions (a plane with a zero axis) keeps
        // the rotation the camera has.
        let turn = |right: DVec3, up: DVec3| {
            let now = self.goal.unwrap_or(self.cam);
            Camera {
                rot: try_looking(right, up).unwrap_or(now.rot),
                ..now
            }
        };
        let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
        self.goal = Some(match req {
            ViewRequest::NormalTo(plane) => turn(plane.x, plane.y),
            // The view the camera is going to, not one in the middle of
            // an animation.
            ViewRequest::Save => {
                self.saved = Some(self.goal.unwrap_or(self.cam));
                return;
            }
            ViewRequest::Restore => match self.saved.take() {
                Some(cam) => cam,
                None => return,
            },
            ViewRequest::FitAll => {
                let boxes = shown_boxes(session);
                let rect = self.clear_of_legend(session, rect);
                self.fit_uncovered(&boxes, rect)
            }
            ViewRequest::ShowPreview => {
                let Some((plo, phi)) = session.preview.as_ref().and_then(|m| m.bounds()) else {
                    return;
                };
                let cam = self.goal.unwrap_or(self.cam);
                let rect = self.clear_of_legend(session, rect);
                let center = rect.center();
                let margin = 0.04 * rect.width().min(rect.height());
                let inside = rect.shrink(margin);
                if (0..8)
                    .map(|i| corner(plo, phi, i))
                    .all(|c| inside.contains(cam.project(center, c).0))
                {
                    return;
                }
                // Out of view: take in the model and the preview, as Fit All.
                let shapes = session.cx.build.shapes.iter();
                let all = shapes.filter_map(|s| s.mesh.bounds());
                let all: Vec<_> = all.chain([(plo, phi)]).collect();
                self.fit_boxes(&all, rect)
            }
            ViewRequest::ZoomArea { min, max } => {
                // The rectangle (fractions of the view) fills the view, the
                // direction kept: look at the point now at its middle, and
                // scale up by the larger of the two ratios.
                let cam = self.goal.unwrap_or(self.cam);
                let size = (max - min).max(DVec2::splat(1.0e-6));
                let mid = (min + max) / 2.0 - DVec2::splat(0.5);
                let off = DVec3::new(
                    mid.x * rect.width() as f64,
                    -mid.y * rect.height() as f64,
                    0.0,
                );
                Camera {
                    target: cam.target + cam.rot.inverse() * off / cam.scale,
                    scale: (cam.scale / size.x.max(size.y)).clamp(1.0e-3, 1.0e6),
                    ..cam
                }
            }
            ViewRequest::ReframeOn(id) => match self.feature_bounds(session, id) {
                Some(bounds) => Camera {
                    rot: self.goal.unwrap_or(self.cam).rot,
                    ..self.fit_boxes(&[bounds], rect)
                },
                None => return,
            },
            ViewRequest::ReframeSketch { min, max } => {
                let Some(plane) = session
                    .cx
                    .active_sketch
                    .and_then(|id| session.cx.sketch_plane(id))
                else {
                    return;
                };
                let (lo, hi) = (plane.point(min, 0.0), plane.point(max, 0.0));
                // Fit into the part of the view no window covers, then move
                // the target so the middle of the box lands in that part.
                let free = self.free_rect(rect);
                let cam = self.fit_boxes(&[(lo.min(hi), lo.max(hi))], free);
                Self::moved_to(cam, free, rect)
            }
            ViewRequest::Previous | ViewRequest::Next => {
                match self.history.step(matches!(req, ViewRequest::Previous)) {
                    Some(cam) => Camera {
                        eye: self.cam.eye,
                        perspective: self.cam.perspective,
                        ..cam
                    },
                    None => return,
                }
            }
            ViewRequest::ShowBox { lo, hi } => {
                let rect = self.clear_of_legend(session, rect);
                self.fit_uncovered(&[(lo, hi)], rect)
            }
            ViewRequest::LookAt(target) => Camera {
                target,
                ..self.goal.unwrap_or(self.cam)
            },
            ViewRequest::TurnView { axis, angle } => {
                let cam = self.goal.unwrap_or(self.cam);
                let Some(axis) = axis.try_normalize() else {
                    return;
                };
                Camera {
                    rot: (DQuat::from_axis_angle(axis, angle) * cam.rot).normalize(),
                    ..cam
                }
            }
            ViewRequest::TurnAbout {
                origin,
                axis,
                angle,
            } => {
                // The axis stays where it is on the screen.
                let cam = self.goal.unwrap_or(self.cam);
                let Some(axis) = axis.try_normalize() else {
                    return;
                };
                let model = DQuat::from_axis_angle(axis, angle);
                Camera {
                    rot: (cam.rot * model).normalize(),
                    target: origin + model.inverse() * (cam.target - origin),
                    ..cam
                }
            }
            ViewRequest::Zoom(factor) => {
                let cam = self.goal.unwrap_or(self.cam);
                Camera {
                    scale: (cam.scale * factor).clamp(1.0e-3, 1.0e6),
                    ..cam
                }
            }
            ViewRequest::Camera(state) => Camera {
                target: state.target,
                rot: state.rot,
                scale: (f64::from(rect.height()) / state.height).clamp(1.0e-3, 1.0e6),
                perspective: state.perspective,
                ..self.cam
            },
            ViewRequest::Iso => turn(DVec3::new(-1.0, 1.0, 0.0), DVec3::new(-1.0, -1.0, 2.0)),
            ViewRequest::Front => turn(y, z),
            ViewRequest::Back => turn(-y, z),
            ViewRequest::Left => turn(x, z),
            ViewRequest::Right => turn(-x, z),
            ViewRequest::Top => turn(x, y),
            ViewRequest::Bottom => turn(x, -y),
        });
    }

    /// Ends the camera animation at once on the next frame: the camera jumps
    /// to where it is going, so a screenshot of that frame shows the view
    /// asked for.
    pub fn end_animation(&mut self) {
        self.settle = true;
    }

    /// Whether the camera is still moving towards a view asked for.
    #[cfg(test)]
    pub fn animating(&self) -> bool {
        self.goal.is_some()
    }

    pub(super) fn animate(&mut self, ctx: &egui::Context) {
        let Some(goal) = self.goal else { return };
        let rot = if self.cam.rot.dot(goal.rot) < 0.0 {
            -goal.rot
        } else {
            goal.rot
        };
        self.cam.rot = self.cam.rot.slerp(rot, 0.3).normalize();
        self.cam.target = self.cam.target.lerp(goal.target, 0.3);
        self.cam.scale += (goal.scale - self.cam.scale) * 0.3;
        let done = self.cam.rot.dot(rot) > 0.999_999
            && self.cam.target.distance(goal.target) * goal.scale < 0.5
            && (self.cam.scale / goal.scale - 1.0).abs() < 0.002;
        if done {
            self.cam = Camera { rot, ..goal };
            self.goal = None;
        }
        ctx.request_repaint();
    }
}
