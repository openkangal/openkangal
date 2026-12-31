// SPDX-License-Identifier: AGPL-3.0-or-later
//! The 3D compass and the motions that move components (the
//! compass and Manipulation, docs/design/assembly.md "Moving components").
//!
//! The compass sits in the corner of the view, where dragging it turns and
//! moves the view (the front end does that alone), or is placed on a
//! component: then it has a frame in space, and dragging its arrows, arcs
//! and plane moves the component. A drag reaches the core as rays from the
//! eye through the cursor; [`Motion::transform`] turns the ray at the press
//! and the ray now into the rigid motion of the drag.

use glam::{DMat3, DVec3};
use kangal_kernel::geom::Ray;
use kangal_kernel::transform::Transform;

use crate::product::ComponentId;

/// A part of the compass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// The arrow of axis 0, 1 or 2 (U, V, W; X, Y, Z in the corner): move
    /// along it.
    Axis(usize),
    /// The arc about axis 0, 1 or 2: turn about it.
    Arc(usize),
    /// The quarter disc across axis 0, 1 or 2, inside its arc: move in the
    /// plane of the two other axes.
    Plane(usize),
    /// The knob beyond the tip of axis 0, 1 or 2: turn the view freely.
    Knob(usize),
    /// The base at the centre: dragged onto a face, the compass is placed
    /// there; dropped on nothing, it goes back to the corner.
    Base,
}

/// The compass placed on components: its frame and what it moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// Its centre, mm.
    pub origin: DVec3,
    /// Its axes U, V, W as the columns: orthonormal, right-handed.
    pub axes: DMat3,
    /// The components it moves (of the active product).
    pub on: Vec<ComponentId>,
}

impl Placed {
    /// A frame at `origin` whose W axis is `normal` (any length); U is the
    /// world axis that lies best across the normal, made perpendicular.
    pub fn facing(origin: DVec3, normal: DVec3, on: Vec<ComponentId>) -> Placed {
        let w = normal.try_normalize().unwrap_or(DVec3::Z);
        let seed = [DVec3::X, DVec3::Y, DVec3::Z]
            .into_iter()
            .min_by(|a, b| a.dot(w).abs().total_cmp(&b.dot(w).abs()))
            .unwrap_or(DVec3::X);
        let u = (seed - w * seed.dot(w)).normalize();
        let v = w.cross(u);
        Placed {
            origin,
            axes: DMat3::from_cols(u, v, w),
            on,
        }
    }

    /// Axis `i` (0: U, 1: V, 2: W).
    pub fn axis(&self, i: usize) -> DVec3 {
        self.axes.col(i.min(2))
    }

    /// The compass carried by the rigid motion `t`.
    pub fn moved(&self, t: &Transform) -> Placed {
        Placed {
            origin: t.point(self.origin),
            axes: t.rot * self.axes,
            on: self.on.clone(),
        }
    }

    /// The motion a drag of `handle` makes; `None` for the handles that do
    /// not move components (the knobs, the base).
    pub fn motion(&self, handle: Handle) -> Option<Motion> {
        match handle {
            Handle::Axis(a) => Some(Motion::Along(self.axis(a))),
            Handle::Plane(a) => Some(Motion::InPlane(self.axis(a))),
            Handle::Arc(a) => Some(Motion::About {
                origin: self.origin,
                dir: self.axis(a),
            }),
            Handle::Knob(_) | Handle::Base => None,
        }
    }
}

/// What a drag may do to the components it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// Move along a direction.
    Along(DVec3),
    /// Move in the plane of this normal.
    InPlane(DVec3),
    /// Turn about the axis through `origin` along `dir`.
    About { origin: DVec3, dir: DVec3 },
}

/// The steps a drag goes in; 0: it follows the cursor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steps {
    /// Millimetres.
    pub length: f64,
    /// Radians.
    pub angle: f64,
}

/// How a drag of components behaves beyond its motion (Manipulation).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DragRules {
    /// Only within the freedom the constraints leave.
    pub respect: bool,
    /// What is tied to it by constraints comes along (asm_linkage.rs).
    pub linkage: bool,
    /// Clash detection on the way.
    pub watch: crate::clash::Watch,
    pub steps: Steps,
    /// Catches on the faces and axes of the other components.
    pub snap: bool,
}

/// `v` to the nearest whole number of `step`s; as it is without a step.
fn rounded(v: f64, step: f64) -> f64 {
    if step > 0.0 {
        (v / step).round() * step
    } else {
        v
    }
}

impl Motion {
    /// The motion `t` of this kind, in whole `steps`: counted from the
    /// press, in a plane along the two directions of a compass on it.
    pub fn in_steps(&self, t: &Transform, steps: &Steps) -> Transform {
        match *self {
            Motion::Along(dir) => {
                let d = dir.normalize_or_zero();
                Transform::translation(d * rounded(t.translation.dot(d), steps.length))
            }
            Motion::InPlane(normal) => {
                let c = Placed::facing(DVec3::ZERO, normal, Vec::new());
                let along = |i| c.axis(i) * rounded(t.translation.dot(c.axis(i)), steps.length);
                Transform::translation(along(0) + along(1))
            }
            Motion::About { origin, dir } => {
                let angle = rounded(angle_about(t, dir), steps.angle);
                Transform::rotation(origin, dir, angle).unwrap_or(*t)
            }
        }
    }

    /// The point of the motion's geometry the ray at the press grabs:
    /// where a translation starts from, the arm of a rotation. `None` when
    /// the ray runs along the geometry (no point to follow).
    pub fn grab(&self, at: DVec3, ray: &Ray) -> Option<DVec3> {
        match *self {
            Motion::Along(dir) => line_point(at, dir, ray),
            Motion::InPlane(normal) => plane_point(at, normal, ray),
            Motion::About { origin, dir } => plane_point(origin, dir, ray),
        }
    }

    /// The rigid motion from the press (which grabbed `grab`) to `ray`.
    /// `None` when the ray cannot be followed (it runs along the plane).
    pub fn transform(&self, grab: DVec3, ray: &Ray) -> Option<Transform> {
        match *self {
            Motion::Along(dir) => {
                let p = line_point(grab, dir, ray)?;
                Some(Transform::translation(p - grab))
            }
            Motion::InPlane(normal) => {
                let p = plane_point(grab, normal, ray)?;
                Some(Transform::translation(p - grab))
            }
            Motion::About { origin, dir } => {
                let p = plane_point(origin, dir, ray)?;
                let dir = dir.try_normalize()?;
                let (from, to) = (grab - origin, p - origin);
                if from.length() < 1e-9 || to.length() < 1e-9 {
                    return Some(Transform::identity());
                }
                let angle = from.cross(to).dot(dir).atan2(from.dot(to));
                Transform::rotation(origin, dir, angle)
            }
        }
    }
}

/// The angle `t` turns by about `dir`, within half a turn.
pub(crate) fn angle_about(t: &Transform, dir: DVec3) -> f64 {
    let Some(k) = dir.try_normalize() else {
        return 0.0;
    };
    let u = k.any_orthonormal_vector();
    let v = t.rot * u;
    u.cross(v).dot(k).atan2(u.dot(v))
}

/// The point of the line through `at` along `dir` nearest to `ray`.
fn line_point(at: DVec3, dir: DVec3, ray: &Ray) -> Option<DVec3> {
    let d = dir.try_normalize()?;
    let r = ray.dir.try_normalize()?;
    let w = at - ray.origin;
    let b = d.dot(r);
    let denom = 1.0 - b * b;
    // Seen end on, the line gives no position.
    if denom < 1e-6 {
        return None;
    }
    let t = (b * r.dot(w) - d.dot(w)) / denom;
    Some(at + d * t)
}

/// Where `ray` meets the plane through `at` of `normal`.
fn plane_point(at: DVec3, normal: DVec3, ray: &Ray) -> Option<DVec3> {
    let n = normal.try_normalize()?;
    let r = ray.dir.try_normalize()?;
    let along = r.dot(n);
    // Seen edge on, the plane gives no position.
    if along.abs() < 1e-3 {
        return None;
    }
    let t = (at - ray.origin).dot(n) / along;
    Some(ray.origin + r * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn ray(from: DVec3, to: DVec3) -> Ray {
        Ray {
            origin: from,
            dir: (to - from).normalize(),
        }
    }

    #[test]
    fn along_an_axis_follows_the_nearest_point_of_the_ray() {
        let m = Motion::Along(DVec3::X);
        let eye = DVec3::new(0.0, -100.0, 50.0);
        let grab = m.grab(DVec3::ZERO, &ray(eye, DVec3::ZERO)).unwrap();
        assert!(grab.abs_diff_eq(DVec3::ZERO, 1e-9));
        let t = m.transform(grab, &ray(eye, DVec3::new(25.0, 0.0, 0.0)));
        assert!(t
            .unwrap()
            .translation
            .abs_diff_eq(DVec3::new(25.0, 0.0, 0.0), 1e-9));
        // End on, nothing to follow.
        assert!(m
            .transform(grab, &ray(DVec3::new(100.0, 0.0, 0.0), DVec3::ZERO))
            .is_none());
    }

    #[test]
    fn in_a_plane_follows_where_the_ray_meets_it() {
        let m = Motion::InPlane(DVec3::Z);
        let eye = DVec3::new(10.0, 10.0, 100.0);
        let grab = m.grab(
            DVec3::new(0.0, 0.0, 5.0),
            &ray(eye, DVec3::new(0.0, 0.0, 5.0)),
        );
        let grab = grab.unwrap();
        let t = m
            .transform(grab, &ray(eye, DVec3::new(7.0, -3.0, 5.0)))
            .unwrap();
        assert!(t.translation.abs_diff_eq(DVec3::new(7.0, -3.0, 0.0), 1e-9));
    }

    #[test]
    fn steps_count_from_the_press() {
        let steps = Steps {
            length: 5.0,
            angle: FRAC_PI_2 / 6.0,
        };
        let far = Transform::translation(DVec3::new(12.6, -7.4, 0.0));
        let t = Motion::Along(DVec3::X).in_steps(&far, &steps);
        assert!(t.translation.abs_diff_eq(DVec3::new(15.0, 0.0, 0.0), 1e-12));
        let t = Motion::InPlane(DVec3::Z).in_steps(&far, &steps);
        assert!(t
            .translation
            .abs_diff_eq(DVec3::new(15.0, -5.0, 0.0), 1e-12));
        let about = Motion::About {
            origin: DVec3::X,
            dir: DVec3::Z,
        };
        let turned = Transform::rotation(DVec3::X, DVec3::Z, 0.7).unwrap();
        // 40.1 degrees: 45 in steps of 15.
        let t = about.in_steps(&turned, &steps);
        assert!((angle_about(&t, DVec3::Z) - FRAC_PI_2 / 2.0).abs() < 1e-12);
        assert!(t.point(DVec3::X).abs_diff_eq(DVec3::X, 1e-12));
        // Without a step it is the motion itself.
        let free = about.in_steps(&turned, &Steps::default());
        assert!((angle_about(&free, DVec3::Z) - 0.7).abs() < 1e-12);
    }

    #[test]
    fn about_an_axis_turns_by_the_angle_swept_around_it() {
        let m = Motion::About {
            origin: DVec3::new(1.0, 1.0, 0.0),
            dir: DVec3::Z,
        };
        let eye = DVec3::new(1.0, 1.0, 50.0);
        let grab = m
            .grab(DVec3::ZERO, &ray(eye, DVec3::new(11.0, 1.0, 0.0)))
            .unwrap();
        let t = m
            .transform(grab, &ray(eye, DVec3::new(1.0, 11.0, 0.0)))
            .unwrap();
        // A quarter turn counter-clockwise about +Z through (1, 1).
        assert!(t
            .point(DVec3::new(2.0, 1.0, 0.0))
            .abs_diff_eq(DVec3::new(1.0, 2.0, 0.0), 1e-9));
        let quarter = Transform::rotation(DVec3::new(1.0, 1.0, 0.0), DVec3::Z, FRAC_PI_2).unwrap();
        assert!(t.rot.abs_diff_eq(quarter.rot, 1e-9));
    }

    #[test]
    fn a_compass_facing_a_normal_is_right_handed_and_moves_with_its_components() {
        let c = Placed::facing(
            DVec3::new(5.0, 0.0, 0.0),
            DVec3::new(0.0, 0.0, 2.0),
            vec![3],
        );
        assert!(c.axis(2).abs_diff_eq(DVec3::Z, 1e-12));
        assert!((c.axes.determinant() - 1.0).abs() < 1e-12);
        assert!(c.axis(0).dot(c.axis(2)).abs() < 1e-12);
        let t = Transform::rotation(DVec3::ZERO, DVec3::Z, FRAC_PI_2).unwrap();
        let m = c.moved(&t);
        assert!(m.origin.abs_diff_eq(DVec3::new(0.0, 5.0, 0.0), 1e-9));
        assert_eq!(m.on, vec![3]);
        for a in 0..3 {
            assert_eq!(c.motion(Handle::Plane(a)), Some(Motion::InPlane(c.axis(a))));
        }
        assert_eq!(c.motion(Handle::Base), None);
    }
}
