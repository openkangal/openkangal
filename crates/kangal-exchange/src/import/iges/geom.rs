// SPDX-License-Identifier: AGPL-3.0-or-later
//! IGES curves and surfaces to kernel geometry.
//!
//! | IGES | kernel |
//! |------|--------|
//! | 100 circular arc | a circle, from its start counter-clockwise to its end |
//! | 102 composite curve | its segments, in order |
//! | 104 conic arc, form 1 (ellipse) | an ellipse (any centre and axes of the conic) |
//! | 106 copious data, forms 11, 12, 63 | lines between the points |
//! | 110 line | a line |
//! | 126 rational B-spline curve | a B-spline (clamped if the file's knots are not) |
//! | 142 curve on a surface | its model-space curve, else its parameter curve mapped onto a B-spline surface |
//! | 108 plane, 190 plane surface | a plane |
//! | 192, 194, 196, 198 | cylinder, cone, sphere, torus |
//! | 128 rational B-spline surface | a B-spline surface (periodic where it closes) |
//! | 118 ruled surface | a degree-(p, 1) B-spline between its two curves |
//! | 120 surface of revolution | a plane, cylinder, cone, sphere or torus when the generatrix is a line or an arc that makes one, else a rational B-spline |
//! | 122 tabulated cylinder | a plane or cylinder when it is one, else a degree-(p, 1) B-spline |
//! | 124 transformation matrix | applied to any entity that points to one (a rotation and a translation; scaling ones are refused) |
//!
//! Every length is turned into millimetres by the global section's unit.

use super::parse::{Entity, Graph, Param};
use crate::import::bounds::Budget;
use crate::import::step::spline;
use crate::import::taken::{Changes, Log, Taking};
use crate::import::ImportError;
use glam::{DMat3, DVec2, DVec3};
use kangal_kernel::bspline::{BsplineCurve, BsplineSurface, MAX_DEGREE};
use kangal_kernel::curve::{Circle, Curve, Ellipse, Line};
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use kangal_kernel::transform::Transform;
use std::cell::RefCell;
use std::collections::HashSet;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

/// A curve segment and its parameter range.
pub type Segment = (Curve, [f64; 2]);

/// Reads geometry from the entity graph, in millimetres.
pub struct Reader<'a> {
    pub g: &'a Graph,
    /// Millimetres per model unit.
    pub unit: f64,
    /// Merge tolerance (mm).
    pub merge: f64,
    /// The most an edge may lie off its faces (mm).
    pub widest: f64,
    /// What is asked of the surfaces, and what became of them so far.
    pub how: Taking,
    pub log: Log,
    /// Every entity read so far (what is left is free geometry).
    pub used: RefCell<HashSet<u32>>,
    /// What the file may still ask for: its curves, faces and loops point to
    /// each other, and one may be named many times.
    pub budget: Budget,
}

pub(super) fn bad(de: u32, what: impl std::fmt::Display) -> ImportError {
    ImportError::new("err_iges_bad_entity", format!("entity at D{de}: {what}"))
}

pub(super) fn bad_geometry(de: u32, what: impl std::fmt::Display) -> ImportError {
    ImportError::new("err_iges_bad_geometry", format!("entity at D{de}: {what}"))
}

pub(super) fn unmapped(e: &Entity, what: &str) -> ImportError {
    ImportError::new(
        "err_iges_unmapped",
        format!("{} ({}, form {}) at D{}", what, e.kind, e.form, e.de),
    )
}

/// The name of an entity type, for reports.
pub fn type_name(kind: u32) -> &'static str {
    match kind {
        100 => "circular arc",
        102 => "composite curve",
        104 => "conic arc",
        106 => "copious data",
        108 => "plane",
        110 => "line",
        112 => "parametric spline curve",
        114 => "parametric spline surface",
        116 => "point",
        118 => "ruled surface",
        120 => "surface of revolution",
        122 => "tabulated cylinder",
        126 => "rational B-spline curve",
        128 => "rational B-spline surface",
        130 => "offset curve",
        140 => "offset surface",
        141 => "boundary",
        142 => "curve on a parametric surface",
        143 => "bounded surface",
        144 => "trimmed surface",
        186 => "manifold solid B-rep object",
        190 => "plane surface",
        192 => "right circular cylindrical surface",
        194 => "right circular conical surface",
        196 => "spherical surface",
        198 => "toroidal surface",
        502 => "vertex list",
        504 => "edge list",
        508 => "loop",
        510 => "face",
        514 => "shell",
        _ => "entity",
    }
}

impl<'a> Reader<'a> {
    pub fn entity(&self, de: u32) -> Result<&'a Entity, ImportError> {
        let e = self.g.get(de).ok_or_else(|| {
            ImportError::new(
                "err_iges_bad_entity",
                format!("a pointer to D{de}, which is no entity"),
            )
        })?;
        self.used.borrow_mut().insert(de);
        Ok(e)
    }

    /// Entity `de`, which must be of type `kind`.
    pub fn typed(&self, de: u32, kinds: &[u32]) -> Result<&'a Entity, ImportError> {
        let e = self.entity(de)?;
        if !kinds.contains(&e.kind) {
            let kinds: Vec<String> = kinds.iter().map(u32::to_string).collect();
            let why = format!("{} where {} was expected", e.kind, kinds.join(" or "));
            return Err(bad(de, why));
        }
        Ok(e)
    }

    pub fn num(&self, e: &Entity, i: usize) -> Result<f64, ImportError> {
        e.param(i)
            .as_f64()
            .ok_or_else(|| bad(e.de, format!("parameter {i} is not a number")))
    }

    /// Parameter `i` as a number, `default` when empty.
    pub fn num_or(&self, e: &Entity, i: usize, default: f64) -> Result<f64, ImportError> {
        match e.param(i) {
            Param::Empty => Ok(default),
            _ => self.num(e, i),
        }
    }

    pub fn int(&self, e: &Entity, i: usize) -> Result<i64, ImportError> {
        match e.param(i) {
            Param::Empty => Ok(0),
            p => p
                .as_i64()
                .ok_or_else(|| bad(e.de, format!("parameter {i} is not an integer"))),
        }
    }

    /// Entity `de` is used `times` more.
    pub fn spend(&self, de: u32, times: usize) -> Result<(), ImportError> {
        let why = "it is used far more often than a shape can";
        (self.budget.spend(times).then_some(())).ok_or_else(|| bad(de, why))
    }

    /// The degree of a B-spline.
    fn degree(&self, e: &Entity, i: usize) -> Result<usize, ImportError> {
        let m = self.count(e, i)?;
        if (1..=MAX_DEGREE).contains(&m) {
            return Ok(m);
        }
        let why = format!("the degree {m} is not from 1 to {MAX_DEGREE}");
        Err(bad_geometry(e.de, why))
    }

    /// A count, at most `max` (guards against a broken file asking for
    /// billions).
    pub fn count(&self, e: &Entity, i: usize) -> Result<usize, ImportError> {
        let n = self.int(e, i)?;
        if n < 0 || n as usize > e.params.len() + 2 {
            return Err(bad(e.de, format!("parameter {i} is no count: {n}")));
        }
        Ok(n as usize)
    }

    /// A pointer parameter (its sign dropped; 0: none).
    pub fn ptr(&self, e: &Entity, i: usize) -> Result<u32, ImportError> {
        u32::try_from(self.int(e, i)?.unsigned_abs())
            .map_err(|_| bad(e.de, format!("parameter {i} points to no entity")))
    }

    /// A length in millimetres.
    pub fn len(&self, e: &Entity, i: usize) -> Result<f64, ImportError> {
        Ok(self.num(e, i)? * self.unit)
    }

    /// Three parameters from `i` as a point, scaled by `k`.
    fn xyz(&self, e: &Entity, i: usize, k: f64) -> Result<DVec3, ImportError> {
        Ok(DVec3::new(self.num(e, i)?, self.num(e, i + 1)?, self.num(e, i + 2)?) * k)
    }

    /// The transformation an entity's directory entry points to (with the
    /// matrices that matrix points to in turn), translations scaled by
    /// `k`; the identity when there is none.
    pub fn placement(&self, e: &Entity, k: f64) -> Result<Transform, ImportError> {
        let mut t = Transform::identity();
        let mut next = e.transform;
        let mut depth = 0;
        while next != 0 {
            depth += 1;
            if depth > 32 {
                return Err(bad(e.de, "transformation matrices that point in a ring"));
            }
            let m = self.typed(next, &[124])?;
            let n = |i| self.num(m, i);
            let rot = DMat3::from_cols_array(&[
                n(1)?,
                n(5)?,
                n(9)?,
                n(2)?,
                n(6)?,
                n(10)?,
                n(3)?,
                n(7)?,
                n(11)?,
            ]);
            let translation = DVec3::new(n(4)?, n(8)?, n(12)?) * k;
            let own = Transform::from_parts(rot, translation)
                .ok_or_else(|| unmapped(m, "a transformation matrix that scales or shears"))?;
            t = t.then(&own);
            next = m.transform;
        }
        Ok(t)
    }

    /// A point entity (116), placed.
    pub fn point(&self, de: u32) -> Result<DVec3, ImportError> {
        let e = self.typed(de, &[116])?;
        let p = self.xyz(e, 1, self.unit)?;
        Ok(self.placement(e, self.unit)?.point(p))
    }

    /// A direction entity (123), placed, unit length.
    pub fn direction(&self, de: u32) -> Result<DVec3, ImportError> {
        let e = self.typed(de, &[123])?;
        let d = self.xyz(e, 1, 1.0)?;
        let d = self.placement(e, self.unit)?.direction(d);
        d.try_normalize()
            .ok_or_else(|| bad_geometry(de, "a zero direction"))
    }

    /// The model-space segments of curve `de`, in millimetres.
    pub fn curves(&self, de: u32) -> Result<Vec<Segment>, ImportError> {
        self.curves_scaled(de, self.unit, 0)
    }

    /// The segments of a curve, lengths times `k`: 1 for one in the parameters
    /// `u`, `v` of a surface, which are its `x` and `y`.
    fn curves_scaled(&self, de: u32, k: f64, depth: usize) -> Result<Vec<Segment>, ImportError> {
        let e = self.entity(de)?;
        if depth > 16 {
            return Err(bad(de, "composite curves nested too deep"));
        }
        self.spend(de, 1)?;
        let place = self.placement(e, k)?;
        let mut out: Vec<Segment> = match e.kind {
            110 => {
                let a = self.xyz(e, 1, k)?;
                let b = self.xyz(e, 4, k)?;
                let l = a.distance(b);
                if l <= 0.0 {
                    return Ok(Vec::new());
                }
                vec![(Curve::Line(Line::through(a, b)), [0.0, l])]
            }
            100 => {
                let z = self.num(e, 1)? * k;
                let c = DVec2::new(self.num(e, 2)?, self.num(e, 3)?) * k;
                let s = DVec2::new(self.num(e, 4)?, self.num(e, 5)?) * k - c;
                let f = DVec2::new(self.num(e, 6)?, self.num(e, 7)?) * k - c;
                let r = s.length();
                if r <= 0.0 {
                    return Err(bad_geometry(de, "an arc of radius 0"));
                }
                let a0 = s.y.atan2(s.x);
                let mut sweep = (f.y.atan2(f.x) - a0).rem_euclid(TAU);
                if sweep <= 1e-12 || (s - f).length() <= 1e-9 * r.max(1.0) {
                    sweep = TAU;
                }
                let x = DVec3::new(a0.cos(), a0.sin(), 0.0);
                let y = DVec3::new(-a0.sin(), a0.cos(), 0.0);
                vec![(
                    Curve::Circle(Circle {
                        center: c.extend(z),
                        x,
                        y,
                        radius: r,
                    }),
                    [0.0, sweep],
                )]
            }
            104 => vec![self.conic(e, k)?],
            106 => self.copious(e, k)?,
            126 => vec![self.bspline_curve(e, k)?],
            102 => {
                let n = self.count(e, 1)?;
                let mut out = Vec::new();
                for i in 0..n {
                    let c = self.ptr(e, 2 + i)?;
                    out.extend(self.curves_scaled(c, k, depth + 1)?);
                }
                chain(out)
            }
            142 => {
                let c = self.ptr(e, 4)?;
                if c != 0 {
                    self.curves_scaled(c, k, depth + 1)?
                } else {
                    let s = self.ptr(e, 2)?;
                    let b = self.ptr(e, 3)?;
                    self.mapped(s, b, depth + 1)?
                }
            }
            _ => return Err(unmapped(e, type_name(e.kind))),
        };
        if place != Transform::identity() {
            for s in &mut out {
                s.0 = s.0.transformed(&place);
            }
        }
        Ok(out)
    }

    /// 104 conic arc: only the ellipse (form 1, or a conic that is one).
    fn conic(&self, e: &Entity, k: f64) -> Result<Segment, ImportError> {
        let [a, b, c, d, f_, g] = [1, 2, 3, 4, 5, 6].map(|i| self.num(e, i));
        let (a, b, c, d, ee, f) = (a?, b?, c?, d?, f_?, g?);
        let z = self.num(e, 7)? * k;
        let p0 = DVec2::new(self.num(e, 8)?, self.num(e, 9)?) * k;
        let p1 = DVec2::new(self.num(e, 10)?, self.num(e, 11)?) * k;
        // A x² + B xy + C y² + D x + E y + F = 0 in model units: the
        // centre solves the gradient, the axes the quadratic part.
        let det = 4.0 * a * c - b * b;
        if det <= 0.0 {
            return Err(unmapped(e, "a conic arc that is no ellipse"));
        }
        let cx = (b * ee - 2.0 * c * d) / det;
        let cy = (b * d - 2.0 * a * ee) / det;
        let f0 = a * cx * cx + b * cx * cy + c * cy * cy + d * cx + ee * cy + f;
        let theta = 0.5 * b.atan2(a - c);
        let (cs, sn) = (theta.cos(), theta.sin());
        let l1 = a * cs * cs + b * cs * sn + c * sn * sn;
        let l2 = a * sn * sn - b * cs * sn + c * cs * cs;
        if -f0 / l1 <= 0.0 || -f0 / l2 <= 0.0 {
            return Err(bad_geometry(e.de, "an ellipse with no points"));
        }
        let (ra, rb) = ((-f0 / l1).sqrt() * k, (-f0 / l2).sqrt() * k);
        let centre = DVec2::new(cx, cy) * k;
        let x = DVec3::new(cs, sn, 0.0);
        let y = DVec3::new(-sn, cs, 0.0);
        let angle = |p: DVec2| {
            let q = p - centre;
            let (u, v) = (q.dot(x.truncate()) / ra, q.dot(y.truncate()) / rb);
            v.atan2(u)
        };
        let t0 = angle(p0);
        let mut t1 = angle(p1);
        while t1 <= t0 + 1e-12 {
            t1 += TAU;
        }
        if (p0 - p1).length() <= 1e-9 * ra {
            t1 = t0 + TAU;
        }
        // The kernel's ellipse takes the major axis first: swapping the
        // axes shifts the parameter by a quarter turn.
        let (ra, rb, x, y, shift) = if ra >= rb {
            (ra, rb, x, y, 0.0)
        } else {
            (rb, ra, y, -x, -FRAC_PI_2)
        };
        Ok((
            Curve::Ellipse(Ellipse {
                center: centre.extend(z),
                x,
                y,
                a: ra,
                b: rb,
            }),
            [t0 + shift, t1 + shift],
        ))
    }

    /// 106 copious data as a path of lines (forms 11, 12, 63).
    fn copious(&self, e: &Entity, k: f64) -> Result<Vec<Segment>, ImportError> {
        if !matches!(e.form, 11 | 12 | 63) {
            return Err(unmapped(e, "copious data that is no path"));
        }
        let ip = self.int(e, 1)?;
        let n = self.count(e, 2)?;
        let mut pts = Vec::with_capacity(n);
        match ip {
            1 => {
                let z = self.num(e, 3)? * k;
                for i in 0..n {
                    pts.push(
                        DVec3::new(self.num(e, 4 + 2 * i)?, self.num(e, 5 + 2 * i)?, 0.0) * k
                            + DVec3::Z * z,
                    );
                }
            }
            2 | 3 => {
                let stride = if ip == 2 { 3 } else { 6 };
                for i in 0..n {
                    pts.push(self.xyz(e, 3 + stride * i, k)?);
                }
            }
            _ => return Err(bad(e.de, format!("interpretation flag {ip}"))),
        }
        Ok(pts
            .windows(2)
            .filter(|w| w[0].distance(w[1]) > 0.0)
            .map(|w| {
                (
                    Curve::Line(Line::through(w[0], w[1])),
                    [0.0, w[0].distance(w[1])],
                )
            })
            .collect())
    }

    /// 126 rational B-spline curve.
    fn bspline_curve(&self, e: &Entity, k: f64) -> Result<Segment, ImportError> {
        let kk = self.count(e, 1)?;
        let m = self.degree(e, 2)?;
        let polynomial = self.int(e, 5)? == 1;
        let n = kk + 1;
        let nk = kk + m + 2;
        let mut i = 7;
        let mut knots = Vec::with_capacity(nk);
        for _ in 0..nk {
            knots.push(self.num(e, i)?);
            i += 1;
        }
        let mut w = Vec::with_capacity(n);
        for _ in 0..n {
            w.push(self.num(e, i)?);
            i += 1;
        }
        let mut pts = Vec::with_capacity(n);
        for _ in 0..n {
            pts.push(self.xyz(e, i, k)?);
            i += 3;
        }
        let v0 = self.num_or(e, i, knots[m])?;
        let v1 = self.num_or(e, i + 1, knots[n])?;
        let weights =
            (!polynomial && w.iter().any(|x| (x - w[0]).abs() > 1e-12 * w[0].abs())).then_some(w);
        let (knots, pts, weights) = clamped(m, knots, pts, weights)
            .ok_or_else(|| bad_geometry(e.de, "knots that do not increase"))?;
        let c = BsplineCurve::new(m, knots, pts, weights)
            .map_err(|why| bad_geometry(e.de, why.to_string()))?;
        let [d0, d1] = c.domain();
        let (t0, t1) = (v0.clamp(d0, d1), v1.clamp(d0, d1));
        let range = if t1 > t0 { [t0, t1] } else { [d0, d1] };
        Ok((Curve::Bspline(Arc::new(c)), range))
    }

    /// The parameter curve `b` of B-spline surface `s` as a model-space
    /// curve (a 142 with no model-space curve).
    fn mapped(&self, s: u32, b: u32, depth: usize) -> Result<Vec<Segment>, ImportError> {
        let se = self.entity(s)?;
        // Asked first: a surface of another kind may stand on this curve.
        if se.kind != 128 {
            return Err(unmapped(
                se,
                "a curve on a surface given only in the parameters of a surface other than a B-spline",
            ));
        }
        let surface = self.surface(s)?;
        let mut out = Vec::new();
        for (c, [t0, t1]) in self.curves_scaled(b, 1.0, depth)? {
            let f = |t: f64| {
                let p = c.eval(t);
                surface.eval(DVec2::new(p.x, p.y))
            };
            let fit = BsplineCurve::approximate(f, t0, t1, false, 3, self.merge)
                .map_err(|why| bad_geometry(b, why.to_string()))?;
            let [d0, d1] = fit.curve.domain();
            out.push((Curve::Bspline(Arc::new(fit.curve)), [d0, d1]));
        }
        Ok(out)
    }

    /// Surface `de`, placed, in millimetres.
    pub fn surface(&self, de: u32) -> Result<Surface, ImportError> {
        let e = self.entity(de)?;
        let place = self.placement(e, self.unit)?;
        let frame = |origin: DVec3, axis: u32, refd: u32| -> Result<Frame, ImportError> {
            let z = self.direction(axis)?;
            let hint = if refd != 0 && e.form == 1 {
                self.direction(refd)?
            } else {
                z.any_orthogonal_vector()
            };
            let hint = if hint.cross(z).length() < 1e-9 {
                z.any_orthogonal_vector()
            } else {
                hint
            };
            Frame::new(origin, z, hint).ok_or_else(|| bad_geometry(de, "a degenerate frame"))
        };
        let s = match e.kind {
            108 => {
                let n = DVec3::new(self.num(e, 1)?, self.num(e, 2)?, self.num(e, 3)?);
                let d = self.num(e, 4)? * self.unit;
                let len = n.length();
                if len <= 0.0 {
                    return Err(bad_geometry(de, "a plane without a normal"));
                }
                let z = n / len;
                let f = Frame::new(z * (d / len), z, z.any_orthogonal_vector())
                    .ok_or_else(|| bad_geometry(de, "a degenerate plane"))?;
                Surface::Plane(Plane {
                    origin: z * (d / len),
                    x: f.x,
                    y: f.y,
                })
            }
            190 => {
                let o = self.point(self.ptr(e, 1)?)?;
                let f = frame(o, self.ptr(e, 2)?, self.ptr(e, 3)?)?;
                Surface::Plane(Plane {
                    origin: o,
                    x: f.x,
                    y: f.y,
                })
            }
            192 => {
                let o = self.point(self.ptr(e, 1)?)?;
                Surface::Cylinder(Cylinder {
                    frame: frame(o, self.ptr(e, 2)?, self.ptr(e, 4)?)?,
                    radius: self.len(e, 3)?,
                })
            }
            194 => {
                let o = self.point(self.ptr(e, 1)?)?;
                let angle = self.num(e, 4)?.to_radians();
                if !(angle > 0.0 && angle < FRAC_PI_2) {
                    return Err(bad_geometry(
                        de,
                        "a cone semi-angle outside 0 to 90 degrees",
                    ));
                }
                Surface::Cone(Cone {
                    frame: frame(o, self.ptr(e, 2)?, self.ptr(e, 5)?)?,
                    radius: self.len(e, 3)?,
                    half_angle: angle,
                })
            }
            196 => {
                let o = self.point(self.ptr(e, 1)?)?;
                let f = if e.form == 1 {
                    frame(o, self.ptr(e, 3)?, self.ptr(e, 4)?)?
                } else {
                    Frame {
                        origin: o,
                        ..Frame::WORLD
                    }
                };
                Surface::Sphere(Sphere {
                    frame: f,
                    radius: self.len(e, 2)?,
                })
            }
            198 => {
                let o = self.point(self.ptr(e, 1)?)?;
                Surface::Torus(Torus {
                    frame: frame(o, self.ptr(e, 2)?, self.ptr(e, 5)?)?,
                    major: self.len(e, 3)?,
                    minor: self.len(e, 4)?,
                })
            }
            128 => self.bspline_surface(e)?,
            118 => self.ruled(e)?,
            120 => self.revolution(e)?,
            122 => self.tabulated(e)?,
            _ => return Err(unmapped(e, type_name(e.kind))),
        };
        s.validate().map_err(|why| bad_geometry(de, why))?;
        Ok(if place != Transform::identity() {
            s.transformed(&place)
        } else {
            s
        })
    }

    fn join(&self) -> spline::Join {
        spline::Join::all(self.merge, self.how)
    }

    /// The surface of a net, what became of it noted.
    fn netted(&self, (surface, changes): (Surface, Changes)) -> Surface {
        self.log.note(changes);
        surface
    }

    /// 128 rational B-spline surface.
    fn bspline_surface(&self, e: &Entity) -> Result<Surface, ImportError> {
        let k1 = self.count(e, 1)?;
        let k2 = self.count(e, 2)?;
        let m1 = self.degree(e, 3)?;
        let m2 = self.degree(e, 4)?;
        let polynomial = self.int(e, 7)? == 1;
        let (nu, nv) = (k1 + 1, k2 + 1);
        // Two counts are a net: all of it has to be in the file. A weight and
        // three coordinates for each point.
        let net = nu.checked_mul(nv).and_then(|n| n.checked_mul(4));
        if net.is_none_or(|n| n > e.params.len()) {
            let why = format!("a net of {nu} by {nv} points that is not there");
            return Err(bad(e.de, why));
        }
        let mut i = 10;
        let read = |n: usize, i: &mut usize| -> Result<Vec<f64>, ImportError> {
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                v.push(self.num(e, *i)?);
                *i += 1;
            }
            Ok(v)
        };
        let su = read(k1 + m1 + 2, &mut i)?;
        let sv = read(k2 + m2 + 2, &mut i)?;
        let w_file = read(nu * nv, &mut i)?;
        let mut p_file = Vec::with_capacity(nu * nv);
        for _ in 0..nu * nv {
            p_file.push(self.xyz(e, i, self.unit)?);
            i += 3;
        }
        // The file runs the first index fastest; the kernel's net is
        // row by row along u.
        let at = |iu: usize, jv: usize| jv * nu + iu;
        let mut h: Vec<Vec<[f64; 4]>> = (0..nv)
            .map(|j| {
                (0..nu)
                    .map(|iu| {
                        let (p, w) = (p_file[at(iu, j)], w_file[at(iu, j)]);
                        [p.x * w, p.y * w, p.z * w, w]
                    })
                    .collect()
            })
            .collect();
        // Clamp along u (each v column a sequence), then along v.
        let su = clamp_all(m1, su, &mut h)
            .ok_or_else(|| bad_geometry(e.de, "u knots that do not increase"))?;
        let nu = h[0].len();
        let mut cols: Vec<Vec<[f64; 4]>> = (0..nu)
            .map(|iu| h.iter().map(|row| row[iu]).collect())
            .collect();
        let sv = clamp_all(m2, sv, &mut cols)
            .ok_or_else(|| bad_geometry(e.de, "v knots that do not increase"))?;
        let nv = cols[0].len();
        let mut points = Vec::with_capacity(nu * nv);
        let mut weights = Vec::with_capacity(nu * nv);
        for col in &cols {
            for q in col {
                points.push(DVec3::new(q[0], q[1], q[2]) / q[3]);
                weights.push(q[3]);
            }
        }
        let rational = !polynomial
            && weights
                .iter()
                .any(|w| (w - weights[0]).abs() > 1e-12 * weights[0].abs());
        spline::net(
            e.de as u64,
            [m1, m2],
            [su, sv],
            [nu, nv],
            points,
            rational.then_some(weights),
            self.join(),
        )
        .map(|made| self.netted(made))
        .map_err(|why| {
            ImportError::new(
                "err_iges_bad_geometry",
                format!("entity at D{}: {}", e.de, why.detail),
            )
        })
    }

    /// The single curve of `de` as an exact B-spline over its range.
    fn one_bspline(&self, de: u32, what: &Entity) -> Result<BsplineCurve, ImportError> {
        let segs = self.curves(de)?;
        let [(c, [t0, t1])] = &segs[..] else {
            return Err(unmapped(what, "a surface built on a composite curve"));
        };
        BsplineCurve::from_curve(c, *t0, *t1)
            .map(|(b, _)| b)
            .map_err(|why| bad_geometry(de, why.to_string()))
    }

    /// 118 ruled surface: v from the first curve to the second.
    fn ruled(&self, e: &Entity) -> Result<Surface, ImportError> {
        let a = self.one_bspline(self.ptr(e, 1)?, e)?;
        let mut b = self.one_bspline(self.ptr(e, 2)?, e)?;
        if self.int(e, 3)? == 1 {
            b = b.reversed();
        }
        let both = kangal_kernel::bspline::make_compatible(&[a.to_clamped(), b.to_clamped()])
            .map_err(|why| bad_geometry(e.de, why.to_string()))?;
        let (a, b) = (&both[0], &both[1]);
        let wa = a.weights().map(<[f64]>::to_vec);
        let wb = b.weights().map(<[f64]>::to_vec);
        if wa != wb {
            let close = match (&wa, &wb) {
                (Some(x), Some(y)) => x
                    .iter()
                    .zip(y)
                    .all(|(p, q)| (p - q).abs() <= 1e-9 * p.abs()),
                _ => false,
            };
            if !close {
                return Err(unmapped(
                    e,
                    "a ruled surface between rational curves of unlike weights",
                ));
            }
        }
        let n = a.points().len();
        let mut points = Vec::with_capacity(2 * n);
        let mut weights = Vec::with_capacity(2 * n);
        for i in 0..n {
            points.push(a.points()[i]);
            points.push(b.points()[i]);
            let w = wa.as_ref().map_or(1.0, |w| w[i]);
            weights.push(w);
            weights.push(w);
        }
        let s = BsplineSurface::new(
            [a.degree(), 1],
            [a.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
            [n, 2],
            points,
            wa.is_some().then_some(weights),
        )
        .map_err(|why| bad_geometry(e.de, why.to_string()))?;
        Ok(Surface::Bspline(Arc::new(s)))
    }

    /// 120 surface of revolution: the generatrix turned about the axis
    /// line from the start angle to the terminate angle.
    fn revolution(&self, e: &Entity) -> Result<Surface, ImportError> {
        let axis_segs = self.curves(self.ptr(e, 1)?)?;
        let [(Curve::Line(axis), _)] = &axis_segs[..] else {
            return Err(bad(e.de, "the axis is no line"));
        };
        let (o, z) = (axis.origin, axis.dir);
        let gen = self.curves(self.ptr(e, 2)?)?;
        let (sa, ta) = (self.num(e, 3)?, self.num(e, 4)?);
        let tol = self.merge;
        let on_axis = |p: DVec3| (p - o).reject_from_normalized(z).length() <= tol;
        let foot = |p: DVec3| o + z * (p - o).dot(z);
        if let [(c, [t0, t1])] = &gen[..] {
            match c {
                Curve::Line(l) => {
                    let (p, q) = (l.eval(*t0), l.eval(*t1));
                    let d = l.dir;
                    let coplanar = (p - o).dot(z.cross(d)).abs() <= tol;
                    if d.cross(z).length() <= 1e-9 {
                        let r = (p - foot(p)).length();
                        if let Some(f) = Frame::new(foot(p), z, p - foot(p)) {
                            return Ok(Surface::Cylinder(Cylinder {
                                frame: f,
                                radius: r,
                            }));
                        }
                    } else if coplanar && d.dot(z).abs() <= 1e-9 {
                        let f = Frame::new(foot(p), z, z.any_orthogonal_vector())
                            .ok_or_else(|| bad_geometry(e.de, "a degenerate plane"))?;
                        return Ok(Surface::Plane(Plane {
                            origin: foot(p),
                            x: f.x,
                            y: f.y,
                        }));
                    } else if coplanar {
                        // A cone: its apex where the line meets the axis,
                        // the radius growing away from it.
                        let (rp, rd) = (
                            (p - o).reject_from_normalized(z),
                            d.reject_from_normalized(z),
                        );
                        let apex = p - d * (rp.dot(rd) / rd.dot(rd));
                        let far = if (p - foot(p)).length() >= (q - foot(q)).length() {
                            p
                        } else {
                            q
                        };
                        let r = (far - foot(far)).length();
                        let h = (foot(far) - foot(apex)).length();
                        if r > tol && h > tol {
                            let up = (foot(far) - foot(apex)) / h;
                            if let Some(f) = Frame::new(foot(far), up, far - foot(far)) {
                                return Ok(Surface::Cone(Cone {
                                    frame: f,
                                    radius: r,
                                    half_angle: (r / h).atan(),
                                }));
                            }
                        }
                    }
                }
                Curve::Circle(c) => {
                    let n = c.x.cross(c.y);
                    let in_plane = n.dot(z).abs() <= 1e-9 && (c.center - o).dot(n).abs() <= tol;
                    if in_plane && on_axis(c.center) {
                        if let Some(f) = Frame::new(c.center, z, z.any_orthogonal_vector()) {
                            return Ok(Surface::Sphere(Sphere {
                                frame: f,
                                radius: c.radius,
                            }));
                        }
                    } else if in_plane {
                        let ctr = foot(c.center);
                        if let Some(f) = Frame::new(ctr, z, c.center - ctr) {
                            return Ok(Surface::Torus(Torus {
                                frame: f,
                                major: (c.center - ctr).length(),
                                minor: c.radius,
                            }));
                        }
                    }
                }
                _ => {}
            }
        }
        let b = self.one_bspline(self.ptr(e, 2)?, e)?.to_clamped();
        if !(ta > sa) {
            return Err(bad_geometry(e.de, "a revolution through no angle"));
        }
        let circle = BsplineCurve::circle_arc(DVec3::ZERO, DVec3::X, DVec3::Y, 1.0, sa, ta)
            .map_err(|why| bad_geometry(e.de, why.to_string()))?;
        let (nu, nv) = (circle.points().len(), b.points().len());
        let mut points = Vec::with_capacity(nu * nv);
        let mut w = Vec::with_capacity(nu * nv);
        for (i, q) in circle.points().iter().enumerate() {
            for (j, p) in b.points().iter().enumerate() {
                // The control point turned about the axis: the unit
                // circle's control point in the frame (r, z × r).
                let c = foot(*p);
                let r = *p - c;
                points.push(c + r * q.x + z.cross(r) * q.y);
                w.push(
                    circle.weights().map_or(1.0, |ws| ws[i]) * b.weights().map_or(1.0, |ws| ws[j]),
                );
            }
        }
        spline::net(
            e.de as u64,
            [circle.degree(), b.degree()],
            [circle.knots().to_vec(), b.knots().to_vec()],
            [nu, nv],
            points,
            Some(w),
            self.join().turned(),
        )
        .map(|made| self.netted(made))
        .map_err(|why| {
            ImportError::new(
                "err_iges_bad_geometry",
                format!("entity at D{}: {}", e.de, why.detail),
            )
        })
    }

    /// 122 tabulated cylinder: the directrix moved along the generatrix,
    /// from the directrix's start to the given point.
    fn tabulated(&self, e: &Entity) -> Result<Surface, ImportError> {
        let segs = self.curves(self.ptr(e, 1)?)?;
        let end = self.xyz(e, 2, self.unit)?;
        let [(c, [t0, _])] = &segs[..] else {
            return Err(unmapped(e, "a tabulated cylinder on a composite curve"));
        };
        let d = end - c.eval(*t0);
        if d.length() <= self.merge {
            return Err(bad_geometry(e.de, "a tabulated cylinder of no length"));
        }
        match c {
            Curve::Line(l) if l.dir.cross(d).length() > 1e-9 * d.length() => {
                let y = d.reject_from_normalized(l.dir).normalize();
                return Ok(Surface::Plane(Plane {
                    origin: l.origin,
                    x: l.dir,
                    y,
                }));
            }
            Curve::Circle(ci) if ci.x.cross(ci.y).cross(d).length() <= 1e-9 * d.length() => {
                if let Some(f) = Frame::new(ci.center, d, ci.x) {
                    return Ok(Surface::Cylinder(Cylinder {
                        frame: f,
                        radius: ci.radius,
                    }));
                }
            }
            _ => {}
        }
        let b = self.one_bspline(self.ptr(e, 1)?, e)?.to_clamped();
        let n = b.points().len();
        let mut points = Vec::with_capacity(2 * n);
        let mut weights = Vec::with_capacity(2 * n);
        for i in 0..n {
            points.push(b.points()[i]);
            points.push(b.points()[i] + d);
            let w = b.weights().map_or(1.0, |w| w[i]);
            weights.push(w);
            weights.push(w);
        }
        let s = BsplineSurface::new(
            [b.degree(), 1],
            [b.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
            [n, 2],
            points,
            b.weights().is_some().then_some(weights),
        )
        .map_err(|why| bad_geometry(e.de, why.to_string()))?;
        Ok(Surface::Bspline(Arc::new(s)))
    }
}

/// Segments put end to start: one that meets the previous by its end is
/// turned round.
pub fn chain(mut segs: Vec<Segment>) -> Vec<Segment> {
    let ends = |s: &Segment| (s.0.eval(s.1[0]), s.0.eval(s.1[1]));
    // A closed piece (a whole circle) starts where it ends: its ends cannot
    // say which way it runs, so it keeps the way the file gives it. Only a
    // clear difference turns an open piece (not the rounding of one point
    // against itself).
    let closed = |s: &Segment| {
        let (a, b) = ends(s);
        a.distance(b) <= 1e-9 * (1.0 + a.length())
    };
    for i in 1..segs.len() {
        let (_, prev_end) = ends(&segs[i - 1]);
        let (a, b) = ends(&segs[i]);
        let gap = 1e-9 * (1.0 + prev_end.length());
        if !closed(&segs[i]) && b.distance(prev_end) + gap < a.distance(prev_end) {
            if i == 1 && !closed(&segs[0]) {
                // The first may be the one turned the wrong way.
                let (p0, _) = ends(&segs[0]);
                if a.distance(p0).min(b.distance(p0)) + gap
                    < a.distance(prev_end).min(b.distance(prev_end))
                {
                    let (c, r) = segs[0].0.reversed_over(segs[0].1);
                    segs[0] = (c, r);
                    continue;
                }
            }
            let (c, r) = segs[i].0.reversed_over(segs[i].1);
            segs[i] = (c, r);
        }
    }
    segs
}

/// A B-spline in clamped form: a knot vector whose ends are not repeated
/// `degree + 1` times gets them by knot insertion (in homogeneous
/// coordinates), the parts outside the domain dropped. `None` when the
/// knots do not increase.
fn clamped(
    p: usize,
    knots: Vec<f64>,
    points: Vec<DVec3>,
    weights: Option<Vec<f64>>,
) -> Option<(Vec<f64>, Vec<DVec3>, Option<Vec<f64>>)> {
    let rational = weights.is_some();
    let mut h: Vec<Vec<[f64; 4]>> = vec![points
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let w = weights.as_ref().map_or(1.0, |w| w[i]);
            [q.x * w, q.y * w, q.z * w, w]
        })
        .collect()];
    let knots = clamp_all(p, knots, &mut h)?;
    let h = h.pop()?;
    let pts = h
        .iter()
        .map(|q| DVec3::new(q[0], q[1], q[2]) / q[3])
        .collect();
    let w = rational.then(|| h.iter().map(|q| q[3]).collect());
    Some((knots, pts, w))
}

/// Clamps the knot vector of degree `p` and every sequence of homogeneous
/// points in `seqs` (all of the same length) alike.
fn clamp_all(p: usize, mut u: Vec<f64>, seqs: &mut [Vec<[f64; 4]>]) -> Option<Vec<f64>> {
    let n = seqs.first()?.len();
    if u.len() != n + p + 1 || u.windows(2).any(|w| w[1] < w[0]) || n <= p {
        return None;
    }
    let (a, b) = (u[p], u[n]);
    if !(b > a) {
        return None;
    }
    let mult = |u: &[f64], t: f64| u.iter().filter(|&&k| k == t).count();
    // The start: right-hand span.
    while mult(&u, a) < p + 1 {
        let k = (0..u.len() - 1)
            .rev()
            .find(|&i| u[i] <= a && a < u[i + 1])?;
        insert(p, &mut u, seqs, a, k);
    }
    let s0 = u.iter().position(|&k| k == a)?;
    u.drain(..s0);
    for s in seqs.iter_mut() {
        s.drain(..s0);
    }
    // The end: left-hand span.
    while mult(&u, b) < p + 1 {
        let k = (0..u.len() - 1).find(|&i| u[i] < b && b <= u[i + 1])?;
        insert(p, &mut u, seqs, b, k);
    }
    let e0 = u.iter().position(|&k| k == b)?;
    u.truncate(e0 + p + 1);
    for s in seqs.iter_mut() {
        s.truncate(e0);
    }
    Some(u)
}

/// Inserts knot `t` once in span `k` (Boehm).
fn insert(p: usize, u: &mut Vec<f64>, seqs: &mut [Vec<[f64; 4]>], t: f64, k: usize) {
    for s in seqs.iter_mut() {
        let mut q = Vec::with_capacity(s.len() + 1);
        for i in 0..=s.len() {
            let v = if i + p <= k {
                s[i]
            } else if i > k {
                s[i - 1]
            } else {
                let den = u[i + p] - u[i];
                let al = if den > 0.0 { (t - u[i]) / den } else { 0.0 };
                let (a, b) = (s[i - 1], s[i]);
                [0, 1, 2, 3].map(|c| (1.0 - al) * a[c] + al * b[c])
            };
            q.push(v);
        }
        *s = q;
    }
    u.insert(k + 1, t);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An unclamped uniform cubic and its clamped form agree on the domain.
    #[test]
    fn unclamped_curves_are_clamped_exactly() {
        let knots: Vec<f64> = (0..9).map(f64::from).collect();
        let pts: Vec<DVec3> = (0..5)
            .map(|i| DVec3::new(f64::from(i), f64::from(i * i % 3), 0.5 * f64::from(i)))
            .collect();
        let (k2, p2, w2) = clamped(3, knots.clone(), pts.clone(), None).unwrap();
        assert!(w2.is_none());
        let c = BsplineCurve::new(3, k2, p2, None).unwrap();
        assert_eq!(c.domain(), [3.0, 5.0]);
        // de Boor on the original knots.
        let eval = |t: f64| {
            let k = (3..5).rev().find(|&i| knots[i] <= t).unwrap();
            let mut d: Vec<DVec3> = (0..=3).map(|j| pts[j + k - 3]).collect();
            for r in 1..=3 {
                for j in (r..=3).rev() {
                    let i = j + k - 3;
                    let a = (t - knots[i]) / (knots[i + 4 - r] - knots[i]);
                    d[j] = d[j - 1] * (1.0 - a) + d[j] * a;
                }
            }
            d[3]
        };
        for s in [3.0, 3.3, 4.0, 4.7, 4.999] {
            assert!(c.eval(s).distance(eval(s)) < 1e-9, "at {s}");
        }
    }
}
