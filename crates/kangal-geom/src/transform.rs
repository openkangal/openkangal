// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rigid transformations of solids (docs/design/transform.md).
//!
//! A [`Transform`] is an isometry of space: a rotation matrix (determinant
//! +1, or -1 for a mirror) and a translation. [`Solid::transformed`] applies
//! it **exactly** to every vertex, curve and surface and keeps the topology:
//! index `i` of the result is index `i` of the input for vertices, edges,
//! faces, shells and lumps (the naming rule `kangal-core` relies on).
//!
//! A mirror turns the sense of every loop and every frame. Surfaces keep the
//! convention "right-handed frame" by negating the frame's `y` axis (the
//! surface is re-parametrised, `u -> -u`; a plane `v -> -v`), which leaves
//! the surface normal equal to the mirror image of the old one, so the
//! `reversed` flags stay. Curves keep their parametrisation (axes need only be
//! orthonormal), so edge ranges stay. Every loop is reversed so the material
//! stays on its left.

use crate::brep::{reversed_loop, Edge, Face, Solid};
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::geom::{Frame, Plane};
use crate::intersect::{End, MarchedCurve};
use crate::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use crate::tol;
use glam::{DMat3, DVec2, DVec3};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub mod scale;
pub use scale::{ScaleError, Scaling};

/// An isometry `p ↦ rot·p + translation`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// Orthogonal matrix, determinant +1 (motion) or -1 (mirror).
    pub rot: DMat3,
    pub translation: DVec3,
}

impl Default for Transform {
    fn default() -> Transform {
        Transform::identity()
    }
}

impl Transform {
    pub fn identity() -> Transform {
        Transform {
            rot: DMat3::IDENTITY,
            translation: DVec3::ZERO,
        }
    }

    /// `None` unless `rot` is orthogonal (within [`tol::PARAM`]) and
    /// everything is finite.
    pub fn from_parts(rot: DMat3, translation: DVec3) -> Option<Transform> {
        let ok = rot.to_cols_array().iter().all(|v| v.is_finite())
            && translation.is_finite()
            && (rot.transpose() * rot - DMat3::IDENTITY)
                .to_cols_array()
                .iter()
                .all(|v| v.abs() <= tol::PARAM);
        ok.then_some(Transform { rot, translation })
    }

    pub fn translation(v: DVec3) -> Transform {
        Transform {
            rot: DMat3::IDENTITY,
            translation: v,
        }
    }

    /// Rotation by `angle` radians (right-handed) about the line through
    /// `axis_origin` along `axis_dir`. `None` for a zero or non-finite axis.
    pub fn rotation(axis_origin: DVec3, axis_dir: DVec3, angle: f64) -> Option<Transform> {
        let dir = axis_dir.try_normalize()?;
        if !axis_origin.is_finite() || !angle.is_finite() {
            return None;
        }
        let rot = DMat3::from_axis_angle(dir, angle);
        Some(Transform {
            rot,
            translation: axis_origin - rot * axis_origin,
        })
    }

    /// The reflection in `plane` (a mirror).
    pub fn mirror(plane: &Plane) -> Transform {
        let n = plane.normal();
        let rot = DMat3::IDENTITY - 2.0 * outer(n, n);
        Transform {
            rot,
            translation: 2.0 * plane.origin.dot(n) * n,
        }
    }

    /// The point reflection in `p` (central symmetry; improper like a mirror).
    pub fn point_symmetry(p: DVec3) -> Transform {
        Transform {
            rot: -DMat3::IDENTITY,
            translation: 2.0 * p,
        }
    }

    /// Whether the transform reverses orientation (determinant -1).
    pub fn is_mirror(&self) -> bool {
        self.rot.determinant() < 0.0
    }

    pub fn point(&self, p: DVec3) -> DVec3 {
        self.rot * p + self.translation
    }

    /// A free vector (no translation).
    pub fn vector(&self, v: DVec3) -> DVec3 {
        self.rot * v
    }

    /// A unit direction stays unit.
    pub fn direction(&self, d: DVec3) -> DVec3 {
        self.rot * d
    }

    /// The transform that applies `self` first, then `next`.
    pub fn then(&self, next: &Transform) -> Transform {
        Transform {
            rot: next.rot * self.rot,
            translation: next.rot * self.translation + next.translation,
        }
    }

    pub fn inverse(&self) -> Transform {
        let rot = self.rot.transpose();
        Transform {
            rot,
            translation: -(rot * self.translation),
        }
    }

    /// The surface-parameter map of this transform for `surface` (the
    /// surface before the transformation): `surface.transformed(t)` at
    /// `map_uv(surface, uv)` is `t.point(surface.eval(uv))`.
    pub fn map_uv(&self, surface: &Surface, uv: DVec2) -> DVec2 {
        match (self.is_mirror(), surface) {
            (false, _) => uv,
            (true, Surface::Plane(_)) => DVec2::new(uv.x, -uv.y),
            (true, Surface::Extrusion(x)) => DVec2::new(x.mirror_u(uv.x), uv.y),
            (true, Surface::Sweep(_)) => DVec2::new(uv.x, 1.0 - uv.y),
            (true, Surface::Bspline(b)) => DVec2::new(uv.x, b.reversed_param(1, uv.y)),
            (true, _) => DVec2::new(-uv.x, uv.y),
        }
    }
}

fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

impl Frame {
    /// The frame moved by `t`. Under a mirror `y` is negated so the frame
    /// stays right-handed.
    pub fn transformed(&self, t: &Transform) -> Frame {
        let s = if t.is_mirror() { -1.0 } else { 1.0 };
        Frame {
            origin: t.point(self.origin),
            x: t.direction(self.x),
            y: t.direction(self.y) * s,
            z: t.direction(self.z),
        }
    }
}

impl Plane {
    /// The plane moved by `t`; under a mirror `y` is negated (the normal is
    /// the mirror image of the old one).
    pub fn transformed(&self, t: &Transform) -> Plane {
        let s = if t.is_mirror() { -1.0 } else { 1.0 };
        Plane {
            origin: t.point(self.origin),
            x: t.direction(self.x),
            y: t.direction(self.y) * s,
        }
    }
}

impl Surface {
    /// The surface moved by `t`, exactly; same kind and size. Parameters
    /// follow [`Transform::map_uv`].
    pub fn transformed(&self, t: &Transform) -> Surface {
        match self {
            Surface::Plane(p) => Surface::Plane(p.transformed(t)),
            Surface::Cylinder(c) => Surface::Cylinder(Cylinder {
                frame: c.frame.transformed(t),
                ..*c
            }),
            Surface::Cone(c) => Surface::Cone(Cone {
                frame: c.frame.transformed(t),
                ..*c
            }),
            Surface::Sphere(s) => Surface::Sphere(Sphere {
                frame: s.frame.transformed(t),
                ..*s
            }),
            Surface::Torus(s) => Surface::Torus(Torus {
                frame: s.frame.transformed(t),
                ..*s
            }),
            Surface::Extrusion(x) => Surface::Extrusion(x.surface_transformed(t)),
            Surface::Sweep(x) => Surface::Sweep(std::sync::Arc::new(x.transformed(t))),
            Surface::Bspline(x) => Surface::Bspline(std::sync::Arc::new(x.transformed(t))),
        }
    }
}

impl MarchedCurve {
    /// The curve moved by `t`: same parameter, points and surfaces moved,
    /// surface parameters mapped.
    pub fn transformed(&self, t: &Transform) -> MarchedCurve {
        self.moved_with(t, |s| s.transformed(t))
    }

    /// [`Self::transformed`] with `moved` for the surfaces.
    fn moved_with(&self, t: &Transform, moved: impl Fn(&Surface) -> Surface) -> MarchedCurve {
        let map_end = |e: End| match e {
            End::Point(p) => End::Point(t.point(p)),
            other => other,
        };
        MarchedCurve {
            a: moved(&self.a),
            b: moved(&self.b),
            points: self.points.iter().map(|&p| t.point(p)).collect(),
            uv_a: self.uv_a.iter().map(|&q| t.map_uv(&self.a, q)).collect(),
            uv_b: self.uv_b.iter().map(|&q| t.map_uv(&self.b, q)).collect(),
            params: self.params.clone(),
            start: map_end(self.start),
            end: map_end(self.end),
            deviation: self.deviation,
        }
    }
}

impl Curve {
    /// The curve moved by `t`; the parametrisation (and so every edge range)
    /// is unchanged.
    pub fn transformed(&self, t: &Transform) -> Curve {
        match self {
            Curve::Line(l) => Curve::Line(Line {
                origin: t.point(l.origin),
                dir: t.direction(l.dir),
            }),
            Curve::Circle(c) => Curve::Circle(Circle {
                center: t.point(c.center),
                x: t.direction(c.x),
                y: t.direction(c.y),
                radius: c.radius,
            }),
            Curve::Ellipse(e) => Curve::Ellipse(Ellipse {
                center: t.point(e.center),
                x: t.direction(e.x),
                y: t.direction(e.y),
                ..*e
            }),
            Curve::Intersection(m) => Curve::Intersection(Arc::new(m.transformed(t))),
            Curve::Spline(s) => Curve::Spline(s.transformed(t)),
            Curve::Bspline(b) => Curve::Bspline(std::sync::Arc::new(b.map_points(|p| t.point(p)))),
        }
    }
}

/// The free-form surfaces of a solid, moved. Faces share them with the
/// intersection curves on them, hundreds of a bladed wheel: each is moved
/// once (it works out its seeds for the closest-point search anew) and stays
/// shared.
struct MovedSurfaces(HashMap<usize, Surface>);

/// Where the data of a free-form surface lies.
fn address(s: &Surface) -> Option<usize> {
    match s {
        Surface::Sweep(x) => Some(Arc::as_ptr(x) as usize),
        Surface::Bspline(x) => Some(Arc::as_ptr(x) as usize),
        _ => None,
    }
}

impl MovedSurfaces {
    fn of(solid: &Solid, t: &Transform) -> MovedSurfaces {
        let on_curves = solid.edges.iter().flat_map(|e| match &e.curve {
            Curve::Intersection(m) => vec![&m.a, &m.b],
            _ => Vec::new(),
        });
        let mut met = HashSet::new();
        let each: Vec<(usize, &Surface)> = (solid.faces.iter().map(|f| &f.surface))
            .chain(on_curves)
            .filter_map(|s| Some((address(s)?, s)))
            .filter(|(at, _)| met.insert(*at))
            .collect();
        let made =
            crate::parallel::map_if(each.len() > 4, each.len(), |i| each[i].1.transformed(t));
        MovedSurfaces(each.iter().map(|e| e.0).zip(made).collect())
    }

    fn get(&self, s: &Surface) -> Option<Surface> {
        self.0.get(&address(s)?).cloned()
    }
}

impl Solid {
    /// The solid moved by `t`. Vertex, edge, face, shell and lump `i` of the
    /// result is `i` of `self`. A solid that passes `check_solid` still does.
    pub fn transformed(&self, t: &Transform) -> Solid {
        let mirror = t.is_mirror();
        let shared = MovedSurfaces::of(self, t);
        let moved = |s: &Surface| shared.get(s).unwrap_or_else(|| s.transformed(t));
        Solid {
            vertices: self.vertices.iter().map(|&p| t.point(p)).collect(),
            edges: self
                .edges
                .iter()
                .map(|e| Edge {
                    curve: match &e.curve {
                        Curve::Intersection(m) => {
                            Curve::Intersection(Arc::new(m.moved_with(t, moved)))
                        }
                        other => other.transformed(t),
                    },
                    ..e.clone()
                })
                .collect(),
            faces: self
                .faces
                .iter()
                .map(|f| Face {
                    surface: moved(&f.surface),
                    reversed: f.reversed,
                    loops: if mirror {
                        f.loops.iter().map(|l| reversed_loop(l)).collect()
                    } else {
                        f.loops.clone()
                    },
                })
                .collect(),
            shells: self.shells.clone(),
            lumps: self.lumps.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bspline::BsplineSurface;

    #[test]
    fn faces_that_share_a_surface_share_the_moved_one() {
        let patch =
            BsplineSurface::from_surface(&Surface::Plane(Plane::XY), [0.0, 1.0], [0.0, 2.0]);
        let shared = Surface::Bspline(Arc::new(patch.unwrap().surface));
        let face = Face {
            surface: shared.clone(),
            reversed: false,
            loops: Vec::new(),
        };
        let solid = Solid {
            faces: vec![face.clone(), face],
            ..Solid::default()
        };
        let t = Transform::translation(DVec3::Z);
        let moved = solid.transformed(&t);
        let data = |k: usize| address(&moved.faces[k].surface);
        assert!(data(0).is_some() && data(0) == data(1));
        assert_ne!(data(0), address(&shared));
        assert!(moved.faces[0].surface == shared.transformed(&t));
    }
}
