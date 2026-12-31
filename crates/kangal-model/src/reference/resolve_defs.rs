// SPDX-License-Identifier: AGPL-3.0-or-later
//! The geometry of point, line and plane definitions.

use super::bitangent::{tangents, Touched};
use super::curve_item::{chain_at, chain_length, chained, ellipse_center, CurveItem};
use super::planes::{
    angle_on, axis_normal_to, equation_axis, symmetric_eigen, tangent_plane, turn_into,
};
use super::{plane_between, CurveMeasure, Item, LineDef, PlaneDef, PointDef, Resolver, EPS};
use crate::build;
use crate::doc::Reference;
use glam::DVec3;
use kangal_kernel::curve_on_surface::support::Support;
use kangal_kernel::geom::Plane;
use std::f64::consts::TAU;

impl Resolver<'_> {
    pub fn point_def(&self, def: &PointDef) -> Result<DVec3, &'static str> {
        let p = match def {
            // An external reference is where it was last taken from its
            // source (in-context.md).
            PointDef::Explicit { at, .. } => DVec3::from_array(*at),
            PointDef::Middle { .. } | PointDef::Nearest { .. } => self.measured_point(def)?,
            PointDef::Coordinates { x, y, z, reference } => {
                let base = match reference {
                    Some(r) => self.point(r)?,
                    None => DVec3::ZERO,
                };
                base + DVec3::new(*x, *y, *z)
            }
            PointDef::OnCurve {
                curve,
                measure,
                distance,
                ratio,
                reversed,
            } => {
                let (length, at): (f64, Box<dyn Fn(f64) -> DVec3>) = match self.item(curve)? {
                    Item::Segment(a, b) => {
                        let (from, to) = if *reversed { (b, a) } else { (a, b) };
                        let len = from.distance(to);
                        (len, Box::new(move |s| from.lerp(to, s / len)))
                    }
                    Item::Arc { circle, t0, t1 } => {
                        let len = circle.radius * (t1 - t0);
                        let r = circle.radius;
                        let rev = *reversed;
                        (
                            len,
                            Box::new(move |s| {
                                circle.eval(if rev { t1 - s / r } else { t0 + s / r })
                            }),
                        )
                    }
                    Item::Curve(chain) if chained(&chain) => {
                        let len = chain_length(&chain);
                        let rev = *reversed;
                        (
                            len,
                            Box::new(move |s| chain_at(&chain, if rev { len - s } else { s })),
                        )
                    }
                    _ => return Err("err_ref_not_curve"),
                };
                if length <= EPS {
                    return Err("err_ref_not_curve");
                }
                let s = match measure {
                    CurveMeasure::Distance => *distance,
                    CurveMeasure::Ratio => ratio * length,
                };
                if !s.is_finite() {
                    return Err("err_bad_value");
                }
                if s < -EPS || s > length + EPS {
                    return Err("err_point_off_curve");
                }
                at(s.clamp(0.0, length))
            }
            PointDef::OnPlane {
                plane,
                h,
                v,
                reference,
            } => {
                let p = self.plane(plane)?;
                let base = match reference {
                    Some(r) => self.point(r)?,
                    None => DVec3::ZERO,
                };
                let n = p.normal();
                let o = base - n * n.dot(base - p.origin);
                o + p.x * *h + p.y * *v
            }
            PointDef::Center { element } => match self.item(element)? {
                Item::Arc { circle, .. } => circle.center,
                Item::Axis(o, _) => o,
                Item::Sphere(c) => c,
                Item::Curve(chain) => ellipse_center(&chain).ok_or("err_ref_not_center")?,
                _ => return Err("err_ref_not_center"),
            },
            PointDef::Between {
                first,
                second,
                ratio,
                reversed,
            } => {
                let (a, b) = (self.point(first)?, self.point(second)?);
                let (a, b) = if *reversed { (b, a) } else { (a, b) };
                a.lerp(b, *ratio)
            }
            PointDef::TangentOnCurve {
                curve,
                direction,
                other,
            } => {
                let CurveItem::Arc { circle, t0, t1 } = self.curve(curve)? else {
                    // A straight curve is tangent to its own direction
                    // everywhere: no single point.
                    return Err("err_point_no_tangent");
                };
                let n = circle.x.cross(circle.y);
                let d = self.direction(direction)?.reject_from_normalized(n);
                let d = d.try_normalize().ok_or("err_point_no_tangent")?;
                // The tangent is along `d` where the radius is normal to it.
                let radial = n.cross(d);
                let tol = EPS / circle.radius;
                let found: Vec<f64> = [radial, -radial]
                    .into_iter()
                    .map(|r| turn_into(angle_on(&circle, circle.center + r), t0))
                    .map(|t| {
                        if t > t1 + tol && t - TAU >= t0 - tol {
                            t - TAU
                        } else {
                            t
                        }
                    })
                    .filter(|&t| t <= t1 + tol)
                    .collect();
                let t = match (found.as_slice(), other) {
                    ([], _) => return Err("err_point_no_tangent"),
                    ([t], _) | ([t, ..], false) => *t,
                    ([_, t, ..], true) => *t,
                };
                circle.eval(t.clamp(t0, t1))
            }
            PointDef::OnSurface {
                surface,
                direction,
                distance,
                reference,
                across,
            } => {
                let q = self.point_or_origin(reference)?;
                let face = self.curved_face(surface)?;
                // The tangent plane at the reference point's projection.
                let tangent = match &face {
                    Some(face) => tangent_plane(face, q)?,
                    None => {
                        let p = self
                            .plane(surface)
                            .map_err(|_| "err_plane_tangent_surface")?;
                        let n = p.normal();
                        Plane {
                            origin: q - n * n.dot(q - p.origin),
                            ..p
                        }
                    }
                };
                let d = match direction {
                    Some(r) => self
                        .direction(r)?
                        .reject_from_normalized(tangent.normal())
                        .try_normalize()
                        .ok_or("err_point_surface_direction")?,
                    None => tangent.x,
                };
                if let Some(across) = across {
                    let square = tangent.normal().cross(d);
                    let Some(face) = &face else {
                        return Ok(tangent.origin + d * *distance + square * *across);
                    };
                    // The walk turns left as seen from the surface's normal.
                    let left = if face.reversed { -*across } else { *across };
                    let support = Support::surface(&face.surface);
                    let by = [*distance, left];
                    return (support.walk_two(tangent.origin, d, by, 1e-3))
                        .map(|s| s.point)
                        .filter(|p| p.is_finite())
                        .ok_or("err_point_surface_walk");
                }
                let moved = tangent.origin + d * *distance;
                match &face {
                    Some(face) => face.surface.closest(moved).1,
                    None => moved,
                }
            }
        };
        if p.is_finite() {
            Ok(p)
        } else {
            Err("err_bad_value")
        }
    }

    pub fn line_def(&self, def: &LineDef) -> Result<(DVec3, DVec3), &'static str> {
        let along = |p: DVec3, d: DVec3, start: f64, end: f64| (p + d * start, p + d * end);
        let def = &def.extended();
        let (a, b) = match def {
            LineDef::Explicit { start, end, .. } => {
                (DVec3::from_array(*start), DVec3::from_array(*end))
            }
            LineDef::PointPoint {
                first,
                second,
                start,
                end,
                ..
            } => {
                let (a, b) = (self.point(first)?, self.point(second)?);
                let d = (b - a).try_normalize().ok_or("err_line_points_coincide")?;
                (a - d * *start, b + d * *end)
            }
            LineDef::PointDirection {
                point,
                direction,
                start,
                end,
                reversed,
                ..
            } => {
                let p = self.point(point)?;
                let d = self.direction(direction)?;
                let d = if *reversed { -d } else { d };
                along(p, d, *start, *end)
            }
            LineDef::Normal {
                point,
                surface,
                start,
                end,
                reversed,
                ..
            } => {
                let p = self.point(point)?;
                // On a curved face the normal at the nearest place, which
                // goes through the point.
                let n = match self.curved_face(surface)? {
                    Some(face) => tangent_plane(&face, p)?.normal(),
                    None => self.plane(surface)?.normal(),
                };
                let n = if *reversed { -n } else { n };
                along(p, n, *start, *end)
            }
            LineDef::AngleToCurve {
                curve,
                support,
                point,
                angle,
                start,
                end,
                reversed,
                ..
            } => {
                let c = self.curve(curve)?;
                let (p, t) = c.project(self.point(point)?)?;
                let n = match (support, &c) {
                    (Some(s), _) => self.plane(s)?.normal(),
                    (None, CurveItem::Arc { circle, .. }) => circle.x.cross(circle.y),
                    (None, CurveItem::Segment(..) | CurveItem::Chain(_)) => {
                        return Err("err_line_support")
                    }
                };
                let t = t
                    .reject_from_normalized(n)
                    .try_normalize()
                    .ok_or("err_line_support")?;
                let d = t * angle.cos() + n.cross(t) * angle.sin();
                let d = if *reversed { -d } else { d };
                along(p, d, *start, *end)
            }
            LineDef::TangentToCurve {
                curve,
                point,
                start,
                end,
                reversed,
                ..
            } => {
                let (p, t) = self.curve(curve)?.project(self.point(point)?)?;
                let t = if *reversed { -t } else { t };
                along(p, t, *start, *end)
            }
            LineDef::Bitangent {
                first,
                second,
                solution,
                start,
                end,
                ..
            } => {
                let lines = tangents(&self.touched(first)?, &self.touched(second)?)?;
                let one = (*solution as usize).checked_sub(1);
                let (a, b) = *one
                    .and_then(|i| lines.get(i))
                    .ok_or("err_line_tangent_solution")?;
                let d = (b - a).try_normalize().ok_or("err_line_tangent_none")?;
                (a - d * *start, b + d * *end)
            }
            LineDef::Bisecting {
                first,
                second,
                point,
                other,
                start,
                end,
                reversed,
                ..
            } => {
                let (a1, b1) = self.line(first)?;
                let (a2, b2) = self.line(second)?;
                let d1 = (b1 - a1).normalize();
                let d2 = (b2 - a2).normalize();
                let w = d1.cross(d2);
                let parallel = w.length() <= 1e-9;
                let p = match point {
                    Some(r) => self.point(r)?,
                    None if parallel => {
                        // Midway between the two lines.
                        let foot = a2 + d2 * d2.dot(a1 - a2);
                        if foot.distance(a1) <= EPS {
                            return Err("err_plane_lines_collinear");
                        }
                        (a1 + foot) / 2.0
                    }
                    None => {
                        // Where the lines meet: the closest points coincide.
                        let n = w.normalize();
                        if n.dot(a2 - a1).abs() > 1e-6 {
                            return Err("err_line_bisect_skew");
                        }
                        let s = (a2 - a1).cross(d2).dot(w) / w.length_squared();
                        a1 + d1 * s
                    }
                };
                let d = if parallel {
                    d1
                } else if *other {
                    (d1 - d2).normalize()
                } else {
                    (d1 + d2).normalize()
                };
                let d = if *reversed { -d } else { d };
                along(p, d, *start, *end)
            }
        };
        if !(a.is_finite() && b.is_finite()) {
            return Err("err_bad_value");
        }
        if a.distance(b) <= EPS {
            return Err("err_line_zero_length");
        }
        Ok((a, b))
    }

    /// What a bi-tangent line touches.
    fn touched(&self, r: &Reference) -> Result<Touched, &'static str> {
        match self.item(r)? {
            Item::Point(p) => Ok(Touched::Point(p)),
            Item::Arc { circle, t0, t1 } => Ok(Touched::Arc { circle, t0, t1 }),
            _ => Err("err_line_tangent_circle"),
        }
    }

    pub fn plane_def(&self, def: &PlaneDef) -> Result<Plane, &'static str> {
        // A plane through `origin` with axis `x` and normal `n` (both unit,
        // perpendicular).
        let frame = |origin: DVec3, x: DVec3, n: DVec3| Plane {
            origin,
            x,
            y: n.cross(x),
        };
        let plane = match def {
            PlaneDef::Explicit { origin, x, y, .. } => {
                crate::in_context::stored_plane(origin, x, y)
            }
            PlaneDef::Offset {
                plane,
                offset,
                reversed,
            } => {
                let p = self.plane(plane)?;
                let sign = if *reversed { -1.0 } else { 1.0 };
                Plane {
                    origin: p.origin + p.normal() * (offset * sign),
                    ..p
                }
            }
            PlaneDef::ParallelThroughPoint { plane, point } => {
                let p = self.plane(plane)?;
                let q = self.point(point)?;
                let n = p.normal();
                Plane {
                    origin: p.origin + n * n.dot(q - p.origin),
                    ..p
                }
            }
            PlaneDef::Angle { axis, plane, angle } => {
                let (a, b) = self.line(axis)?;
                let n = self.plane(plane)?.normal();
                let d = b - a;
                let d = (d - n * n.dot(d))
                    .try_normalize()
                    .ok_or("err_plane_axis_normal")?;
                let normal = n * angle.cos() + d.cross(n) * angle.sin();
                frame(a, d, normal.normalize())
            }
            PlaneDef::ThreePoints {
                first,
                second,
                third,
            } => {
                let (a, b, c) = (self.point(first)?, self.point(second)?, self.point(third)?);
                let x = (b - a)
                    .try_normalize()
                    .ok_or("err_plane_points_collinear")?;
                let n = (b - a)
                    .cross(c - a)
                    .try_normalize()
                    .filter(|_| (b - a).cross(c - a).length() > EPS * (b - a).length().max(1.0))
                    .ok_or("err_plane_points_collinear")?;
                frame(a, x, n)
            }
            PlaneDef::TwoLines { first, second } => {
                let (a1, b1) = self.line(first)?;
                let (a2, b2) = self.line(second)?;
                let d1 = (b1 - a1).normalize();
                let d2 = (b2 - a2).normalize();
                let w = d1.cross(d2);
                let n = if w.length() > 1e-9 {
                    w
                } else {
                    // Parallel lines: the plane through both.
                    d1.cross(a2 - a1)
                };
                let n = n
                    .try_normalize()
                    .filter(|_| n.length() > EPS)
                    .ok_or("err_plane_lines_collinear")?;
                frame(a1, d1, n)
            }
            PlaneDef::PointLine { point, line } => {
                let p = self.point(point)?;
                let (a, b) = self.line(line)?;
                let d = (b - a).normalize();
                let w = d.cross(p - a);
                let n = w
                    .try_normalize()
                    .filter(|_| w.length() > EPS)
                    .ok_or("err_plane_point_on_line")?;
                frame(a, d, n)
            }
            PlaneDef::Tangent { surface, point } => {
                let q = self.point(point)?;
                match self.curved_face(surface)? {
                    Some(face) => tangent_plane(&face, q)?,
                    None => {
                        let p = self
                            .plane(surface)
                            .map_err(|_| "err_plane_tangent_surface")?;
                        let n = p.normal();
                        Plane {
                            origin: q - n * n.dot(q - p.origin),
                            ..p
                        }
                    }
                }
            }
            PlaneDef::NormalToCurve { curve, point } => {
                let c = self.curve(curve)?;
                let (p, t) = match point {
                    Some(r) => c.project(self.point(r)?)?,
                    None => c.middle(),
                };
                frame(p, axis_normal_to(t), t)
            }
            PlaneDef::Equation { a, b, c, d, point } => {
                let abc = DVec3::new(*a, *b, *c);
                let len = abc.length();
                if len.is_nan() || len <= EPS {
                    return Err("err_plane_equation");
                }
                let n = abc / len;
                let q = self.point_or_origin(point)?;
                let origin = q - n * (n.dot(q) - d / len);
                frame(origin, equation_axis(n), n)
            }
            PlaneDef::ThroughCurve { curve } => self.curve_plane(curve)?,
            PlaneDef::Between {
                first,
                second,
                ratio,
            } => {
                if !ratio.is_finite() {
                    return Err("err_bad_value");
                }
                plane_between(&self.plane(first)?, &self.plane(second)?, *ratio)
            }
            PlaneDef::MeanThroughPoints { points } => {
                let ps = points
                    .iter()
                    .map(|r| self.point(r))
                    .collect::<Result<Vec<_>, _>>()?;
                if ps.len() < 3 {
                    return Err("err_plane_mean_points");
                }
                let c = ps.iter().copied().sum::<DVec3>() / ps.len() as f64;
                let mut m = [[0.0; 3]; 3];
                for p in &ps {
                    let r = (*p - c).to_array();
                    for (i, row) in m.iter_mut().enumerate() {
                        for (j, v) in row.iter_mut().enumerate() {
                            *v += r[i] * r[j];
                        }
                    }
                }
                let [(_, n), (mid, _), (big, _)] = symmetric_eigen(m);
                // All on one line (or one point): no plane.
                if mid <= 1e-12 * big.max(1.0) {
                    return Err("err_plane_mean_points");
                }
                // The normal follows the points' order round the centroid.
                let turn: DVec3 = (0..ps.len())
                    .map(|i| (ps[i] - c).cross(ps[(i + 1) % ps.len()] - c))
                    .sum();
                let n = if turn.dot(n) < 0.0 { -n } else { n };
                let x = ps
                    .iter()
                    .map(|p| (*p - c).reject_from_normalized(n))
                    .find(|v| v.length() > EPS)
                    .map_or_else(|| axis_normal_to(n), |v| v.normalize());
                frame(c, x, n)
            }
        };
        let ok = plane.origin.is_finite() && plane.x.is_finite() && plane.y.is_finite();
        if ok {
            Ok(plane)
        } else {
            Err("err_bad_value")
        }
    }

    /// The plane a planar curve lies in (Through planar curve): a whole
    /// sketch's own plane; a circle's or arc's plane, its origin the centre; a
    /// chain's plane through its start, its x axis towards the point of the
    /// chain farthest from the start. A straight curve lies in no single plane
    /// (it is refused).
    fn curve_plane(&self, r: &Reference) -> Result<Plane, &'static str> {
        if let Reference::Plane(id) = r {
            if self.doc.sketch(*id).is_some() {
                return build::profile_plane(self.doc, self.built, *id);
            }
        }
        let points: Vec<DVec3> = match self.item(r)? {
            Item::Arc { circle, .. } => {
                return Ok(Plane {
                    origin: circle.center,
                    x: circle.x,
                    y: circle.y,
                })
            }
            Item::Segment(..) => return Err("err_plane_curve_straight"),
            Item::Curve(chain) if chained(&chain) => chain
                .iter()
                .flat_map(|(c, t)| {
                    (0..=16).map(move |k| c.eval(t[0] + (t[1] - t[0]) * k as f64 / 16.0))
                })
                .collect(),
            _ => return Err("err_ref_not_curve"),
        };
        let p0 = points[0];
        let far = |from: &dyn Fn(DVec3) -> f64| {
            points
                .iter()
                .copied()
                .max_by(|a, b| from(*a).total_cmp(&from(*b)))
                .unwrap_or(p0)
        };
        let p1 = far(&|p| p.distance(p0));
        let size = p1.distance(p0);
        if size <= EPS {
            return Err("err_ref_not_curve");
        }
        let x = (p1 - p0) / size;
        let p2 = far(&|p| (p - p0).reject_from_normalized(x).length());
        let n = x.cross(p2 - p0);
        if n.length() <= 1e-9 * size {
            return Err("err_plane_curve_straight");
        }
        let n = n.normalize();
        if points
            .iter()
            .any(|p| n.dot(*p - p0).abs() > 1e-6 * size.max(1.0))
        {
            return Err("err_plane_curve_not_planar");
        }
        Ok(Plane {
            origin: p0,
            x,
            y: n.cross(x),
        })
    }
}
