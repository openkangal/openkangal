// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several views of the same model, the magnifier and the ground
//! (docs/design/view-display.md, "Several views"). `Viewport::cam` is always
//! the camera of the view being worked in; the others wait here.

use super::history::History;
use super::paint::Seen;
use super::*;
use kangal_core::view_settings::{CameraState, Layout};

/// The slot of the magnifier's picture, after those of the views.
const MAGNIFIER: usize = 4;
/// The magnifier: its side and its distance from the corner, in points.
const LENS: f32 = 220.0;
const LENS_GAP: f32 = 14.0;

/// A view that is not the one being worked in.
#[derive(Clone)]
pub(super) struct Pane {
    cam: Camera,
    goal: Option<Camera>,
    history: History,
}

/// The views: how they lie, their cameras, which is worked in (`now`, the
/// one under the cursor) and which commands go to (`chosen`, the one last
/// clicked).
#[derive(Clone, Default)]
pub(super) struct Panes {
    layout: Layout,
    views: Vec<Pane>,
    now: usize,
    chosen: usize,
}

impl Viewport {
    pub(super) fn drop_panes(&mut self) {
        self.panes = Panes::default();
    }

    fn pane_rect(&self, i: usize) -> Rect {
        let [l, t, r, b] = self.panes.layout.place(i);
        let (min, size) = (self.whole.min, self.whole.size());
        Rect::from_min_max(min + egui::vec2(l, t) * size, min + egui::vec2(r, b) * size)
    }

    /// Works in view `i`: its camera becomes `cam`.
    fn enter(&mut self, i: usize) {
        let now = self.panes.now;
        if i == now || i >= self.panes.views.len() {
            return;
        }
        let rest = Pane {
            cam: self.cam,
            goal: self.goal,
            history: std::mem::take(&mut self.history),
        };
        self.panes.views[now] = rest;
        let pane = self.panes.views[i].clone();
        (self.cam, self.goal, self.history) = (pane.cam, pane.goal, pane.history);
        self.panes.now = i;
    }

    /// The views as the settings want them. New ones look at the model from
    /// the front, the top and the right.
    fn lay_out(&mut self, session: &Session) {
        let layout = session.cx.view.layout;
        if layout == self.panes.layout {
            return;
        }
        self.enter(self.panes.chosen);
        self.panes = Panes {
            layout,
            ..Panes::default()
        };
        let own = Pane {
            cam: self.cam,
            goal: self.goal,
            history: History::default(),
        };
        self.panes.views = vec![own; layout.count()];
        let sides = [ViewRequest::Front, ViewRequest::Top, ViewRequest::Right];
        for (i, side) in sides.into_iter().enumerate().take(layout.count() - 1) {
            self.enter(i + 1);
            let rect = self.pane_rect(i + 1);
            self.apply_one(session, side, rect);
            if let Some(goal) = self.goal.take() {
                self.cam = goal;
            }
            self.cam = self.fit(session, rect);
        }
        self.enter(0);
    }

    /// Chooses the view this frame works in, and returns its rectangle.
    pub(super) fn choose_pane(&mut self, ui: &egui::Ui, session: &Session) -> Rect {
        self.lay_out(session);
        if self.panes.layout == Layout::One {
            return self.whole;
        }
        let (at, held, pressed) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.any_down() || i.pointer.any_released(),
                i.pointer.any_pressed(),
            )
        });
        let count = self.panes.layout.count();
        let whole = self.whole;
        let under = at.filter(|p| whole.contains(*p));
        let under = under.and_then(|p| (0..count).find(|i| self.pane_rect(*i).contains(p)));
        if !session.cx.view_requests.is_empty() {
            // A command of the view is for the view last clicked.
            self.enter(self.panes.chosen);
        } else if !held || pressed {
            self.enter(under.unwrap_or(self.panes.chosen));
            if pressed && under.is_some() {
                self.panes.chosen = self.panes.now;
            }
        }
        self.pane_rect(self.panes.now)
    }

    /// The slot of the picture of the view worked in.
    pub(super) fn pane_slot(&self) -> usize {
        self.panes.now
    }

    /// Draws the views not worked in, and the lines between all.
    pub(super) fn paint_other_panes(&mut self, ui: &egui::Ui, session: &mut Session) {
        if self.panes.layout == Layout::One {
            return;
        }
        let now = self.panes.now;
        let rect = self.rect;
        for i in (0..self.panes.layout.count()).filter(|i| *i != now) {
            self.enter(i);
            self.see_settings(session);
            self.animate(ui.ctx());
            self.rect = self.pane_rect(i);
            self.paint_view(ui, session, &Seen::nothing(i));
        }
        self.enter(now);
        self.rect = rect;
        let painter = ui.painter_at(self.whole);
        for i in 0..self.panes.layout.count() {
            let (width, ink) = if i == self.panes.chosen {
                (2.0, selected_ink(session).gamma_multiply(0.7))
            } else {
                (1.0, palette(session).plane.gamma_multiply(0.6))
            };
            painter.rect_stroke(
                self.pane_rect(i).shrink(1.0),
                0.0,
                Stroke::new(width, ink),
                egui::StrokeKind::Inside,
            );
        }
    }

    /// What is about the cursor, enlarged in the lower right corner of the
    /// view.
    pub(super) fn paint_magnifier(&mut self, ui: &egui::Ui, session: &mut Session, at: Pos2) {
        let side = LENS.min(0.4 * self.rect.width().min(self.rect.height()));
        if side < 40.0 {
            return;
        }
        let corner = self.rect.right_bottom() - egui::vec2(LENS_GAP, LENS_GAP);
        let lens = Rect::from_min_max(corner - egui::vec2(side, side), corner);
        // Under the lens itself there is nothing to enlarge.
        if lens.contains(at) {
            return;
        }
        let (cam, rect) = (self.cam, self.rect);
        let zoom = session.cx.view.magnifier_zoom;
        let off = at - rect.center();
        self.cam.target +=
            cam.rot.inverse() * DVec3::new(off.x as f64, -off.y as f64, 0.0) / cam.scale;
        self.cam.scale *= zoom;
        self.cam.eye *= zoom;
        self.rect = lens;
        self.paint_view(ui, session, &Seen::nothing(MAGNIFIER));
        (self.cam, self.rect) = (cam, rect);
        let painter = ui.painter_at(rect);
        let ink = palette(session).compass;
        painter.rect_stroke(lens, 0.0, Stroke::new(1.5, ink), egui::StrokeKind::Inside);
        let (c, d) = (lens.center(), 5.0);
        for d in [egui::vec2(d, 0.0), egui::vec2(0.0, d)] {
            painter.line_segment([c - d, c + d], Stroke::new(1.0, ink));
        }
    }

    /// Takes the settings of the camera over.
    pub(super) fn see_settings(&mut self, session: &Session) {
        use kangal_core::view_settings::ViewSettings;
        let half = |degrees: f64| (degrees.to_radians() / 2.0).tan();
        let angle = session.cx.view.view_angle;
        // Exactly the usual distance at the usual angle.
        self.cam.eye = EYE_DISTANCE * (half(ViewSettings::VIEW_ANGLE) / half(angle));
        if let Some(goal) = &mut self.goal {
            goal.eye = self.cam.eye;
        }
        if !session.cx.view.animate {
            if let Some(goal) = self.goal.take() {
                self.cam = goal;
            }
        }
        self.cam.perspective = session.cx.display.perspective;
    }

    /// Where the view looks from (or goes to), for the session.
    pub(super) fn camera_state(&self, rect: Rect) -> CameraState {
        let cam = self.goal.unwrap_or(self.cam);
        CameraState {
            target: cam.target,
            rot: cam.rot,
            height: f64::from(rect.height().max(1.0)) / cam.scale,
            perspective: cam.perspective,
        }
    }
}

/// The lines of the ground under the box `lo`..`hi`: a grid square to Z at
/// its lowest point, a round number of millimetres apart.
pub(super) fn ground((lo, hi): (DVec3, DVec3)) -> Vec<[DVec3; 2]> {
    let size = (hi - lo).truncate().max_element().max((hi - lo).z / 2.0);
    if !(size.is_finite() && size > 1e-9) {
        return Vec::new();
    }
    let rough = size / 8.0;
    let ten = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .map(|k| k * ten)
        .into_iter()
        .find(|s| *s >= rough)
        .unwrap_or(10.0 * ten);
    let reach = size * 0.5 + (hi - lo).truncate().max_element() * 0.5;
    let mid = (lo + hi) / 2.0;
    let span = |c: f64| {
        (
            ((c - reach) / step).floor() as i64,
            ((c + reach) / step).ceil() as i64,
        )
    };
    let ((x0, x1), (y0, y1)) = (span(mid.x), span(mid.y));
    let at = |x: i64, y: i64| DVec3::new(x as f64 * step, y as f64 * step, lo.z);
    let along_y = (x0..=x1).map(|x| [at(x, y0), at(x, y1)]);
    let along_x = (y0..=y1).map(|y| [at(x0, y), at(x1, y)]);
    along_y.chain(along_x).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_lies_under_the_model_on_round_numbers() {
        let lines = ground((DVec3::new(-3.0, 5.0, -12.0), DVec3::new(157.0, 85.0, 40.0)));
        assert!(!lines.is_empty() && lines.len() < 60);
        for [a, b] in &lines {
            assert_eq!((a.z, b.z), (-12.0, -12.0));
            assert_eq!(a.x % 20.0, 0.0);
        }
        let x = lines.iter().flatten().map(|p| p.x);
        assert!(x.clone().fold(f64::INFINITY, f64::min) < -3.0);
        assert!(x.fold(f64::NEG_INFINITY, f64::max) > 157.0);
        assert!(ground((DVec3::ZERO, DVec3::ZERO)).is_empty());
    }
}
