// SPDX-License-Identifier: AGPL-3.0-or-later
//! The camera: projection, rays and the sight directions.

use super::*;

/// The rotation that looks along `right` x `up` (`up` is made square to
/// `right`); `None` when either is zero or not finite, or they are parallel.
pub(super) fn try_looking(right: DVec3, up: DVec3) -> Option<DQuat> {
    if !(right.is_finite() && up.is_finite()) {
        return None;
    }
    let right = right.normalize_or_zero();
    let up = (up - right * right.dot(up)).normalize_or_zero();
    if right == DVec3::ZERO || up == DVec3::ZERO {
        return None;
    }
    let q = DQuat::from_mat3(&DMat3::from_cols(right, up, right.cross(up)).transpose());
    q.is_finite().then(|| q.normalize())
}

/// [`try_looking`] for directions known to be fine (the standard views).
pub(super) fn looking(right: DVec3, up: DVec3) -> DQuat {
    try_looking(right, up).unwrap_or(DQuat::IDENTITY)
}

impl Camera {
    /// Perspective: distance from the eye to the target along the view axis (mm).
    pub(super) fn eye_distance(&self) -> f64 {
        self.eye / self.scale
    }

    /// Screen magnification of a point at view depth `z` (1 at the target).
    pub(super) fn magnification(&self, z: f64) -> f64 {
        if self.perspective {
            let d = self.eye_distance();
            // Points at or behind the eye are pushed to just in front of it.
            d / (d - z).max(d * 0.01)
        } else {
            1.0
        }
    }

    /// Screen position of `p`, and its depth (larger is nearer the viewer).
    pub(super) fn project(&self, center: Pos2, p: DVec3) -> (Pos2, f64) {
        let v = self.rot * (p - self.target);
        let k = self.scale * self.magnification(v.z);
        (
            Pos2::new(center.x + (v.x * k) as f32, center.y - (v.y * k) as f32),
            v.z,
        )
    }

    /// Does a face with world normal `n` through `p` face the viewer?
    pub(super) fn facing(&self, p: DVec3, n: DVec3) -> bool {
        let n = self.rot * n;
        if self.perspective {
            let v = self.rot * (p - self.target);
            n.dot(DVec3::new(0.0, 0.0, self.eye_distance()) - v) > 0.0
        } else {
            n.z > 0.0
        }
    }

    pub(super) fn ray(&self, center: Pos2, pos: Pos2) -> Ray {
        let inv = self.rot.inverse();
        let x = (pos.x - center.x) as f64 / self.scale;
        let y = -(pos.y - center.y) as f64 / self.scale;
        if self.perspective {
            let d = self.eye_distance();
            Ray {
                origin: self.target + inv * DVec3::new(0.0, 0.0, d),
                dir: (inv * DVec3::new(x, y, -d)).normalize(),
            }
        } else {
            Ray {
                origin: self.target + inv * DVec3::new(x, y, 1.0e6),
                dir: inv * DVec3::NEG_Z,
            }
        }
    }

    /// A pick tolerance of `points` on screen as a world radius at distance `t`
    /// from the ray origin (for BVH queries; conservative).
    pub(super) fn world_radius(&self, points: f32) -> impl Fn(f64) -> f64 {
        let (base, perspective, eye) = (
            points as f64 / self.scale,
            self.perspective,
            self.eye_distance(),
        );
        move |t| {
            if perspective {
                base * (t / eye).max(1.0)
            } else {
                base
            }
        }
    }

    /// The part of segment `a b` in front of the eye, on screen.
    pub(super) fn segment(&self, center: Pos2, a: DVec3, b: DVec3) -> Option<[Pos2; 2]> {
        if self.perspective {
            let near = self.eye_distance() * 0.95;
            let (za, zb) = (
                (self.rot * (a - self.target)).z,
                (self.rot * (b - self.target)).z,
            );
            let (a, b) = match (za < near, zb < near) {
                (true, true) => (a, b),
                (false, false) => return None,
                (true, false) => (a, a.lerp(b, (near - za) / (zb - za))),
                (false, true) => (b.lerp(a, (near - zb) / (za - zb)), b),
            };
            return Some([self.project(center, a).0, self.project(center, b).0]);
        }
        Some([self.project(center, a).0, self.project(center, b).0])
    }
}

impl Viewport {
    /// Radius of the rotation disc: a rotation that starts inside it turns the
    /// model freely, one that starts outside rolls it about the view axis.
    pub(super) fn disc_radius(rect: Rect) -> f32 {
        0.38 * rect.width().min(rect.height())
    }

    /// Free rotation: horizontal moves turn about the vertical screen axis,
    /// vertical moves about the horizontal one.
    pub(super) fn turn(&mut self, delta: egui::Vec2) {
        let (dx, dy) = (delta.x as f64, delta.y as f64);
        self.cam.rot = (DQuat::from_rotation_y(dx * 0.008)
            * DQuat::from_rotation_x(dy * 0.008)
            * self.cam.rot)
            .normalize();
    }

    /// Roll about the view axis through the centre of the view, following the
    /// cursor's angle around `center`.
    pub(super) fn roll(&mut self, center: Pos2, pos: Pos2, delta: egui::Vec2) {
        let (from, to) = (pos - delta - center, pos - center);
        if from.length() < 1.0 || to.length() < 1.0 {
            return;
        }
        // Counter-clockwise on screen (y up) from `from` to `to`.
        let angle = (-from.x * to.y + from.y * to.x).atan2(from.dot(to)) as f64;
        self.cam.rot = (DQuat::from_rotation_z(angle) * self.cam.rot).normalize();
    }

    /// Zooms by `factor`, keeping the point under screen position `at` in place.
    pub(super) fn zoom_at(&mut self, center: Pos2, at: Pos2, factor: f64) {
        let inv = self.cam.rot.inverse();
        let offset = DVec3::new((at.x - center.x) as f64, -(at.y - center.y) as f64, 0.0);
        let anchor = self.cam.target + inv * offset / self.cam.scale;
        let scale = (self.cam.scale * factor).clamp(1.0e-3, 1.0e4);
        self.cam.target = anchor - inv * offset / scale;
        self.cam.scale = scale;
    }
}
