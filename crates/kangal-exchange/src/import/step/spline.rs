// SPDX-License-Identifier: AGPL-3.0-or-later
//! STEP B-spline geometry and the swept and offset surfaces, to kernel
//! B-splines (docs/design/import.md, "B-spline").
//!
//! | STEP | kernel |
//! |------|--------|
//! | `B_SPLINE_CURVE_WITH_KNOTS`, `QUASI_UNIFORM_CURVE`, `BEZIER_CURVE`, with `RATIONAL_B_SPLINE_CURVE` in a complex instance | `Curve::Bspline` (clamped) |
//! | `B_SPLINE_SURFACE_WITH_KNOTS`, `QUASI_UNIFORM_SURFACE`, `BEZIER_SURFACE`, with `RATIONAL_B_SPLINE_SURFACE` | `Surface::Bspline`; a direction whose first and last rows meet is made periodic (its seam healed) |
//! | `SURFACE_OF_LINEAR_EXTRUSION` | a plane (a line swept) or a B-spline of degree 1 along the sweep |
//! | `SURFACE_OF_REVOLUTION` | a rational B-spline, periodic around the axis |
//! | `OFFSET_SURFACE` | the analytic surface moved along its normal, or the fitted offset of a B-spline |
//! | `TRIMMED_CURVE` | its basis curve (the edge's vertices bound it) |
//!
//! Every surface keeps STEP's parametrisation order, so its normal
//! `S_u × S_v` is the one `same_sense` refers to.

use super::brep::{missing, number, params, reference, Reader};
use super::parse::{Entity, Param, Record};
use crate::import::taken::{Changes, Many, Taking};
use crate::import::ImportError;
use glam::DVec3;
use kangal_kernel::bspline::{BsplineCurve, BsplineSurface, MAX_DEGREE};
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;
use kangal_kernel::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use std::f64::consts::TAU;
use std::sync::Arc;

/// The B-spline curve and surface forms read (simple or in a complex
/// instance).
pub const CURVE_FORMS: &[&str] = &[
    "B_SPLINE_CURVE_WITH_KNOTS",
    "QUASI_UNIFORM_CURVE",
    "BEZIER_CURVE",
];
pub const SURFACE_FORMS: &[&str] = &[
    "B_SPLINE_SURFACE_WITH_KNOTS",
    "QUASI_UNIFORM_SURFACE",
    "BEZIER_SURFACE",
];

fn bad(id: u64, why: impl std::fmt::Display) -> ImportError {
    ImportError::new("err_step_bad_geometry", format!("#{id}: {why}"))
}

/// The form record of a B-spline entity, and whether the instance is
/// simple (all attributes in one record, the name first).
fn form<'a>(e: &'a Entity, forms: &[&str]) -> Option<(&'a Record, bool)> {
    let simple = e.records.len() == 1;
    forms.iter().find_map(|f| e.record(f)).map(|r| (r, simple))
}

pub fn is_bspline_curve(e: &Entity) -> bool {
    form(e, CURVE_FORMS).is_some()
}

pub fn is_bspline_surface(e: &Entity) -> bool {
    form(e, SURFACE_FORMS).is_some()
}

/// Knots expanded from distinct values and their multiplicities, for `n`
/// points of degree `p`: that many and no more are made, whatever the file
/// says.
fn expand(
    id: u64,
    mults: &[Param],
    values: &[Param],
    (n, p): (usize, usize),
) -> Result<Vec<f64>, ImportError> {
    if mults.len() != values.len() {
        return Err(bad(id, "knot multiplicities and values differ in number"));
    }
    let mut knots = Vec::new();
    for (m, v) in mults.iter().zip(values) {
        let m = m.as_f64().ok_or_else(|| missing(id, "knot multiplicity"))?;
        let v = v.as_f64().ok_or_else(|| missing(id, "knot"))?;
        if !(m >= 1.0 && m.fract() == 0.0) {
            return Err(bad(id, "a knot multiplicity is not a positive integer"));
        }
        if m > (p + 1) as f64 {
            let why = format!("a knot stands {m} times, more than the degree {p} allows");
            return Err(bad(id, why));
        }
        if knots.len() + m as usize > n + p + 1 {
            return Err(bad(id, format!("more knots than its {n} points take")));
        }
        knots.extend(std::iter::repeat_n(v, m as usize));
    }
    Ok(knots)
}

/// The implicit knots of the quasi-uniform and Bézier forms for `n` points
/// of degree `p`.
fn implicit(id: u64, name: &str, n: usize, p: usize) -> Result<Vec<f64>, ImportError> {
    if n < p + 1 {
        return Err(bad(id, "too few control points for the degree"));
    }
    if name.starts_with("QUASI_UNIFORM") {
        let inner = n - p - 1;
        let mut k = vec![0.0; p + 1];
        k.extend((1..=inner).map(|i| i as f64));
        k.extend(std::iter::repeat_n((inner + 1) as f64, p + 1));
        Ok(k)
    } else {
        // Bézier: pieces of degree p sharing their end points.
        if p == 0 || (n - 1) % p != 0 {
            return Err(bad(
                id,
                "a Bezier form whose points do not make whole pieces",
            ));
        }
        let pieces = (n - 1) / p;
        let mut k = vec![0.0; p + 1];
        for s in 1..pieces {
            k.extend(std::iter::repeat_n(s as f64, p));
        }
        k.extend(std::iter::repeat_n(pieces as f64, p + 1));
        Ok(k)
    }
}

fn degree(p: &Param, id: u64) -> Result<usize, ImportError> {
    p.as_f64()
        .filter(|d| (1.0..=MAX_DEGREE as f64).contains(d) && d.fract() == 0.0)
        .map(|d| d as usize)
        .ok_or_else(|| {
            let why = format!("the degree is no whole number from 1 to {MAX_DEGREE}");
            bad(id, why)
        })
}

fn weights(list: &[Param], id: u64) -> Result<Vec<f64>, ImportError> {
    list.iter()
        .map(|w| w.as_f64().ok_or_else(|| missing(id, "weight")))
        .collect()
}

/// Periodic full form of a clamped sequence closed by its ends (the first
/// and the last of `n` items equal): the `m = n − 1` distinct items, the
/// first `p` repeated, and the knot vector with the seam knot `p` times.
/// Returns the knots and, for each item of the full form, the index of the
/// clamped item it is.
pub fn periodic_form(knots: &[f64], n: usize, p: usize) -> Option<(Vec<f64>, Vec<usize>)> {
    let m = n.checked_sub(1)?;
    if m < p.max(2) || knots.len() != n + p + 1 {
        return None;
    }
    let (a, b) = (knots[p], knots[n]);
    let period = b - a;
    if period <= 0.0 {
        return None;
    }
    // One period of knots from index 1: the seam p times, then the inner
    // knots of the clamped vector.
    let base = |r: usize| -> f64 {
        if r <= p {
            a
        } else {
            knots[r]
        }
    };
    let full = m + p;
    let k = (0..full + p + 1)
        .map(|i| {
            let j = i as isize - 1;
            let q = j.div_euclid(m as isize);
            let r = j.rem_euclid(m as isize) as usize + 1;
            base(r) + q as f64 * period
        })
        .collect();
    Some((k, (0..full).map(|i| i % m).collect()))
}

impl Reader<'_> {
    fn points(&self, ps: &[Param], id: u64) -> Result<Vec<DVec3>, ImportError> {
        ps.iter()
            .map(|p| {
                self.point(
                    p.as_ref_id()
                        .ok_or_else(|| missing(id, "CARTESIAN_POINT"))?,
                )
            })
            .collect()
    }

    /// A B-spline curve in any of its forms.
    pub fn bspline_curve(&self, id: u64, e: &Entity) -> Result<Curve, ImportError> {
        let (r, simple) = form(e, CURVE_FORMS).ok_or_else(|| missing(id, "B_SPLINE_CURVE"))?;
        // The B_SPLINE_CURVE attributes: degree, points, form, closed, self.
        let (base, own): (&[Param], &[Param]) = if simple {
            (
                r.params.get(1..).unwrap_or(&[]),
                r.params.get(6..).unwrap_or(&[]),
            )
        } else {
            let b = e
                .record("B_SPLINE_CURVE")
                .ok_or_else(|| missing(id, "B_SPLINE_CURVE"))?;
            (&b.params, &r.params)
        };
        let p = degree(base.first().ok_or_else(|| missing(id, "degree"))?, id)?;
        let pts = self.points(
            base.get(1)
                .and_then(Param::as_list)
                .ok_or_else(|| missing(id, "control points"))?,
            id,
        )?;
        let knots = if r.name == "B_SPLINE_CURVE_WITH_KNOTS" {
            let mults = own
                .first()
                .and_then(Param::as_list)
                .ok_or_else(|| missing(id, "knot multiplicities"))?;
            let values = own
                .get(1)
                .and_then(Param::as_list)
                .ok_or_else(|| missing(id, "knots"))?;
            expand(id, mults, values, (pts.len(), p))?
        } else {
            implicit(id, &r.name, pts.len(), p)?
        };
        let w = match e.record("RATIONAL_B_SPLINE_CURVE") {
            Some(rr) => Some(weights(
                rr.params
                    .first()
                    .and_then(Param::as_list)
                    .ok_or_else(|| missing(id, "weights"))?,
                id,
            )?),
            None => None,
        };
        // All weights one: not rational.
        let w = w.filter(|w| w.iter().any(|&x| (x - w[0]).abs() > 1e-12));
        let curve = BsplineCurve::new(p, knots, pts, w).map_err(|why| bad(id, why.to_string()))?;
        Ok(Curve::Bspline(Arc::new(curve)))
    }

    /// A B-spline surface in any of its forms; a closed direction is made
    /// periodic.
    pub fn bspline_surface(&self, id: u64, e: &Entity) -> Result<Surface, ImportError> {
        let (r, simple) = form(e, SURFACE_FORMS).ok_or_else(|| missing(id, "B_SPLINE_SURFACE"))?;
        // B_SPLINE_SURFACE: u degree, v degree, points, form, u closed,
        // v closed, self intersecting.
        let (base, own): (&[Param], &[Param]) = if simple {
            (
                r.params.get(1..).unwrap_or(&[]),
                r.params.get(8..).unwrap_or(&[]),
            )
        } else {
            let b = e
                .record("B_SPLINE_SURFACE")
                .ok_or_else(|| missing(id, "B_SPLINE_SURFACE"))?;
            (&b.params, &r.params)
        };
        let pu = degree(base.first().ok_or_else(|| missing(id, "u degree"))?, id)?;
        let pv = degree(base.get(1).ok_or_else(|| missing(id, "v degree"))?, id)?;
        let rows = base
            .get(2)
            .and_then(Param::as_list)
            .ok_or_else(|| missing(id, "control points"))?;
        let mut points = Vec::new();
        let mut nv = None;
        for row in rows {
            let row = row
                .as_list()
                .ok_or_else(|| missing(id, "control point row"))?;
            if *nv.get_or_insert(row.len()) != row.len() {
                return Err(bad(id, "control point rows differ in length"));
            }
            points.extend(self.points(row, id)?);
        }
        let count = [rows.len(), nv.unwrap_or(0)];
        let knots = if r.name == "B_SPLINE_SURFACE_WITH_KNOTS" {
            let l = |k: usize, what: &str| {
                own.get(k)
                    .and_then(Param::as_list)
                    .ok_or_else(|| missing(id, what))
            };
            [
                expand(
                    id,
                    l(0, "u multiplicities")?,
                    l(2, "u knots")?,
                    (count[0], pu),
                )?,
                expand(
                    id,
                    l(1, "v multiplicities")?,
                    l(3, "v knots")?,
                    (count[1], pv),
                )?,
            ]
        } else {
            [
                implicit(id, &r.name, count[0], pu)?,
                implicit(id, &r.name, count[1], pv)?,
            ]
        };
        let w = match e.record("RATIONAL_B_SPLINE_SURFACE") {
            Some(rr) => {
                let mut w = Vec::new();
                for row in rr
                    .params
                    .first()
                    .and_then(Param::as_list)
                    .ok_or_else(|| missing(id, "weights"))?
                {
                    w.extend(weights(
                        row.as_list().ok_or_else(|| missing(id, "weights"))?,
                        id,
                    )?);
                }
                Some(w)
            }
            None => None,
        };
        let w = w.filter(|w| w.iter().any(|&x| (x - w[0]).abs() > 1e-12));
        self.netted(net(id, [pu, pv], knots, count, points, w, self.join()))
    }

    fn join(&self) -> Join {
        Join::all(self.merge(), self.how)
    }

    /// The surface of a net, what became of it noted.
    fn netted(
        &self,
        made: Result<(Surface, Changes), ImportError>,
    ) -> Result<Surface, ImportError> {
        let (surface, changes) = made?;
        self.log.note(changes);
        Ok(surface)
    }

    /// The NURBS form of a swept curve over the part of it the face uses
    /// (`hint`: points of the face; lines need a range).
    fn swept(&self, c: Curve, hint: &[DVec3], id: u64) -> Result<BsplineCurve, ImportError> {
        let (t0, t1) = match &c {
            Curve::Bspline(b) => return Ok((**b).clone()),
            Curve::Line(l) => {
                let ts: Vec<f64> = hint.iter().map(|p| (*p - l.origin).dot(l.dir)).collect();
                let (lo, hi) = span(&ts);
                let reach = reach(hint);
                (lo - reach, hi + reach)
            }
            _ => (0.0, TAU),
        };
        BsplineCurve::from_curve(&c, t0, t1)
            .map(|(b, _)| b)
            .map_err(|why| bad(id, why.to_string()))
    }

    /// `SURFACE_OF_LINEAR_EXTRUSION(name, swept_curve, extrusion_axis)`.
    pub fn extrusion(&self, id: u64, ps: &[Param], hint: &[DVec3]) -> Result<Surface, ImportError> {
        const N: &str = "SURFACE_OF_LINEAR_EXTRUSION";
        let c = self.curve(reference(ps, 1, id, N)?)?;
        let v = reference(ps, 2, id, N)?;
        let vp = params(self.g, v, "VECTOR")?;
        let dir = self.direction(reference(vp, 1, v, "VECTOR")?)?;
        let magnitude = number(vp, 2, v, "VECTOR")? * self.units.length;
        if magnitude.abs() < 1e-12 {
            return Err(bad(id, "the extrusion vector is zero"));
        }
        let axis = dir * magnitude;
        if let Curve::Line(l) = &c {
            // A plane: x along the line, y across it towards the sweep, so
            // that x × y is S_u × S_v.
            let y = (axis - l.dir * axis.dot(l.dir))
                .try_normalize()
                .ok_or_else(|| bad(id, "a line extruded along itself"))?;
            return Ok(Surface::Plane(Plane {
                origin: l.origin,
                x: l.dir,
                y,
            }));
        }
        let b = self.swept(c, hint, id)?;
        // v such that the face's points lie within C(u) + v·axis.
        let d = dir;
        let along: Vec<f64> = hint.iter().map(|p| p.dot(d)).collect();
        let on: Vec<f64> = b.points().iter().map(|p| p.dot(d)).collect();
        let (hlo, hhi) = span(&along);
        let (clo, chi) = span(&on);
        let reach = reach(hint).max(chi - clo);
        let (mut v0, mut v1) = (
            (hlo - chi - reach) / magnitude,
            (hhi - clo + reach) / magnitude,
        );
        if v0 > v1 {
            std::mem::swap(&mut v0, &mut v1);
        }
        let n = b.points().len();
        let mut points = Vec::with_capacity(2 * n);
        let mut w = Vec::with_capacity(2 * n);
        for (i, p) in b.points().iter().enumerate() {
            for v in [v0, v1] {
                points.push(*p + axis * v);
                w.push(b.weights().map_or(1.0, |ws| ws[i]));
            }
        }
        let w = b.weights().is_some().then_some(w);
        self.netted(net(
            id,
            [b.degree(), 1],
            [b.knots().to_vec(), vec![v0, v0, v1, v1]],
            [n, 2],
            points,
            w,
            self.join(),
        ))
    }

    /// `SURFACE_OF_REVOLUTION(name, swept_curve, axis_position)`: u the
    /// angle, v along the curve (STEP's order).
    pub fn revolution(
        &self,
        id: u64,
        ps: &[Param],
        hint: &[DVec3],
    ) -> Result<Surface, ImportError> {
        const N: &str = "SURFACE_OF_REVOLUTION";
        let c = self.curve(reference(ps, 1, id, N)?)?;
        let a = reference(ps, 2, id, N)?;
        let ap = params(self.g, a, "AXIS1_PLACEMENT")?;
        let origin = self.point(reference(ap, 1, a, "AXIS1_PLACEMENT")?)?;
        let axis = match ap.get(2).and_then(Param::as_ref_id) {
            Some(d) => self.direction(d)?,
            None => DVec3::Z,
        };
        let b = self.swept(c, hint, id)?;
        let circle = BsplineCurve::circle_arc(DVec3::ZERO, DVec3::X, DVec3::Y, 1.0, 0.0, TAU)
            .map_err(|why| bad(id, why.to_string()))?;
        let (nu, nv) = (circle.points().len(), b.points().len());
        let mut points = Vec::with_capacity(nu * nv);
        let mut w = Vec::with_capacity(nu * nv);
        for (i, q) in circle.points().iter().enumerate() {
            for (j, p) in b.points().iter().enumerate() {
                let c = origin + axis * (*p - origin).dot(axis);
                let r = *p - c;
                let x = r
                    .try_normalize()
                    .unwrap_or_else(|| axis.any_orthogonal_vector());
                let y = axis.cross(x);
                let rad = r.length();
                points.push(c + (x * q.x + y * q.y) * rad);
                w.push(
                    circle.weights().map_or(1.0, |ws| ws[i]) * b.weights().map_or(1.0, |ws| ws[j]),
                );
            }
        }
        self.netted(net(
            id,
            [circle.degree(), b.degree()],
            [circle.knots().to_vec(), b.knots().to_vec()],
            [nu, nv],
            points,
            Some(w),
            self.join().turned(),
        ))
    }

    /// `OFFSET_SURFACE(name, basis_surface, distance, self_intersect)`.
    pub fn offset(&self, id: u64, ps: &[Param], hint: &[DVec3]) -> Result<Surface, ImportError> {
        const N: &str = "OFFSET_SURFACE";
        let basis = self.surface_near(reference(ps, 1, id, N)?, hint)?;
        let d = number(ps, 2, id, N)? * self.units.length;
        let grown = |r: f64| {
            if r > 0.0 {
                Ok(r)
            } else {
                Err(bad(id, "the offset turns the surface inside out"))
            }
        };
        Ok(match basis {
            Surface::Plane(p) => Surface::Plane(Plane {
                origin: p.origin + p.x.cross(p.y).normalize() * d,
                ..p
            }),
            Surface::Cylinder(c) => Surface::Cylinder(Cylinder {
                radius: grown(c.radius + d)?,
                ..c
            }),
            Surface::Cone(c) => Surface::Cone(Cone {
                radius: grown(c.radius + d / c.half_angle.cos())?,
                ..c
            }),
            Surface::Sphere(s) => Surface::Sphere(Sphere {
                radius: grown(s.radius + d)?,
                ..s
            }),
            Surface::Torus(t) => Surface::Torus(Torus {
                minor: grown(t.minor + d)?,
                ..t
            }),
            Surface::Bspline(b) => {
                if self.how.exact {
                    return Err(bad(id, "the offset of a free form can only be fitted"));
                }
                let fit = b.offset(d).map_err(|why| bad(id, why.to_string()))?;
                let mut fitted = Many::default();
                fitted.add(fit.deviation);
                self.log.note(Changes {
                    fitted,
                    ..Changes::default()
                });
                Surface::Bspline(Arc::new(fit.surface))
            }
            _ => return Err(bad(id, "an offset of this surface is not supported")),
        })
    }
}

fn span(v: &[f64]) -> (f64, f64) {
    let (lo, hi) = v
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &x| {
            (lo.min(x), hi.max(x))
        });
    if lo <= hi {
        (lo, hi)
    } else {
        (0.0, 0.0)
    }
}

/// A margin around the face's points: their size, at least 1 mm.
fn reach(hint: &[DVec3]) -> f64 {
    let lo = hint.iter().fold(DVec3::INFINITY, |a, p| a.min(*p));
    let hi = hint.iter().fold(DVec3::NEG_INFINITY, |a, p| a.max(*p));
    if hint.is_empty() {
        1000.0
    } else {
        (hi - lo).length().max(1.0)
    }
}

/// What to do where the first and the last row of a net nearly meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ends {
    /// The last is laid onto the first, and it is noted.
    Joined,
    /// They stay as the file has them: joined only when they are the same.
    Given,
    /// The reader made them itself, by turning a curve about an axis: they
    /// differ by rounding alone.
    Made,
}

/// How the net of a surface is closed in each direction.
#[derive(Clone, Copy, Debug)]
pub struct Join {
    /// Rows nearer to each other than this meet, mm.
    merge: f64,
    ends: [Ends; 2],
}

impl Join {
    pub fn all(merge: f64, how: Taking) -> Join {
        let ends = match how.exact {
            true => Ends::Given,
            false => Ends::Joined,
        };
        Join {
            merge,
            ends: [ends; 2],
        }
    }

    /// For a surface whose first direction the reader made by turning.
    pub fn turned(self) -> Join {
        Join {
            ends: [Ends::Made, self.ends[1]],
            ..self
        }
    }
}

/// A clamped net, each direction whose first and last rows meet made periodic
/// (the rows set equal first), as `join` says; and what that changed.
pub fn net(
    id: u64,
    degree: [usize; 2],
    mut knots: [Vec<f64>; 2],
    mut count: [usize; 2],
    mut points: Vec<DVec3>,
    mut weights: Option<Vec<f64>>,
    join: Join,
) -> Result<(Surface, Changes), ImportError> {
    if weights.as_ref().is_some_and(|w| w.len() != points.len()) {
        return Err(bad(id, "not one weight for each control point"));
    }
    let mut periodic = [false, false];
    let mut changes = Changes::default();
    for dir in 0..2 {
        let [nu, nv] = count;
        let at = |a: usize, b: usize| if dir == 0 { a * nv + b } else { b * nv + a };
        let (n, across) = if dir == 0 { (nu, nv) } else { (nv, nu) };
        if n < 3 || knots[dir].len() != n + degree[dir] + 1 {
            continue;
        }
        let closes = (0..across).all(|j| {
            points[at(0, j)].distance(points[at(n - 1, j)]) <= join.merge
                && weights.as_ref().is_none_or(|w| {
                    (w[at(0, j)] - w[at(n - 1, j)]).abs() <= 1e-9 * w[at(0, j)].abs()
                })
        });
        if !closes {
            continue;
        }
        let apart = (0..across)
            .map(|j| points[at(0, j)].distance(points[at(n - 1, j)]))
            .fold(0.0, f64::max);
        if join.ends[dir] == Ends::Given && apart > 0.0 {
            changes.open.add(apart);
            continue;
        }
        let Some((k, map)) = periodic_form(&knots[dir], n, degree[dir]) else {
            continue;
        };
        if join.ends[dir] == Ends::Joined && apart > 0.0 {
            changes.joined.add(apart);
        }
        let full = map.len();
        let mut p2 = Vec::with_capacity(full * across);
        let mut w2 = weights.as_ref().map(|_| Vec::with_capacity(full * across));
        // Rows of the new net in order (`i·n_v + j` with i along u).
        let (rows, cols) = if dir == 0 { (full, nv) } else { (nu, full) };
        for i in 0..rows {
            for j in 0..cols {
                let src = if dir == 0 {
                    map[i] * nv + j
                } else {
                    i * nv + map[j]
                };
                p2.push(points[src]);
                if let (Some(w2), Some(w)) = (w2.as_mut(), weights.as_ref()) {
                    w2.push(w[src]);
                }
            }
        }
        points = p2;
        weights = w2;
        knots[dir] = k;
        count[dir] = full;
        periodic[dir] = true;
    }
    let s = BsplineSurface::new_periodic(degree, knots, count, points, weights, periodic)
        .map_err(|why| bad(id, why.to_string()))?;
    Ok((Surface::Bspline(Arc::new(s)), changes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A closed clamped curve and its periodic form agree everywhere.
    #[test]
    fn a_closed_clamped_curve_becomes_periodic_exactly() {
        let c = BsplineCurve::circle_arc(DVec3::ZERO, DVec3::X, DVec3::Y, 3.0, 0.0, TAU).unwrap();
        let n = c.points().len();
        let (k, map) = periodic_form(c.knots(), n, c.degree()).unwrap();
        let points = map.iter().map(|&i| c.points()[i]).collect();
        let w = c.weights().map(|w| map.iter().map(|&i| w[i]).collect());
        let p = BsplineCurve::new_periodic(c.degree(), k, points, w).unwrap();
        let [a, b] = c.domain();
        assert_eq!(p.domain(), [a, b]);
        for s in 0..=40 {
            let t = a + (b - a) * s as f64 / 40.0;
            assert!(c.eval(t).distance(p.eval(t)) < 1e-12, "{t}");
        }
    }

    #[test]
    fn implicit_knots_are_clamped() {
        assert_eq!(
            implicit(1, "QUASI_UNIFORM_CURVE", 5, 2).unwrap(),
            vec![0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0]
        );
        assert_eq!(
            implicit(1, "BEZIER_CURVE", 7, 3).unwrap(),
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0]
        );
        assert!(implicit(1, "BEZIER_CURVE", 6, 3).is_err());
    }

    /// A file cannot ask for more knots than its points take.
    #[test]
    fn knots_are_no_more_than_the_points_take() {
        let list = |v: &[f64]| v.iter().map(|x| Param::Real(*x)).collect::<Vec<_>>();
        let of = |m: &[f64], n| expand(1, &list(m), &list(&vec![0.5; m.len()]), (n, 2));
        assert_eq!(of(&[3.0, 1.0, 3.0], 4).unwrap().len(), 7);
        // A count that is no number does not come as far as the knots.
        assert!(of(&[3.0, f64::INFINITY], 4).is_err());
        for m in [&[1e12, 3.0][..], &[3.0; 1000]] {
            assert_eq!(of(m, 4).unwrap_err().key, "err_step_bad_geometry");
        }
        for d in [0.0, 2.5, 16.0, 1e300, f64::NAN] {
            assert!(degree(&Param::Real(d), 1).is_err(), "{d}");
        }
    }

    #[test]
    fn a_surface_without_all_its_weights_is_refused() {
        let made = net(
            1,
            [1, 1],
            [vec![0.0, 0.0, 1.0, 2.0, 2.0], vec![0.0, 0.0, 1.0, 1.0]],
            [3, 2],
            vec![DVec3::ZERO; 6],
            Some(vec![1.0; 2]),
            Join::all(1e-3, Taking::default()),
        );
        assert!(made.is_err());
    }

    fn graph(data: &str) -> super::super::parse::Graph {
        let text =
            format!("ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n{data}\nENDSEC;\nEND-ISO-10303-21;\n");
        super::super::parse::parse(text.as_bytes()).unwrap()
    }

    const POINTS: &str = "#1=CARTESIAN_POINT('',(1.,0.,0.));\n\
        #2=CARTESIAN_POINT('',(1.,1.,0.));\n\
        #3=CARTESIAN_POINT('',(0.,1.,0.));\n\
        #4=CARTESIAN_POINT('',(0.,0.,0.));\n\
        #5=DIRECTION('',(0.,0.,1.));\n\
        #6=DIRECTION('',(1.,0.,0.));\n";

    /// A rational curve in a complex instance: a quarter of the unit circle.
    #[test]
    fn a_complex_rational_curve_is_read_with_its_weights() {
        let g = graph(&format!(
            "{POINTS}#10=(BOUNDED_CURVE()B_SPLINE_CURVE(2,(#1,#2,#3),.CIRCULAR_ARC.,.F.,.F.)\
             B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.,1.),.UNSPECIFIED.)CURVE()\
             GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE((1.,0.70710678118654757,1.))\
             REPRESENTATION_ITEM(''));"
        ));
        let r = Reader::new(&g, Default::default(), Default::default());
        let c = r.curve(10).unwrap();
        let Curve::Bspline(b) = &c else {
            panic!("{c:?}")
        };
        assert!(b.weights().is_some());
        for k in 0..=8 {
            let p = c.eval(k as f64 / 8.0);
            assert!((p.length() - 1.0).abs() < 1e-12, "{p}");
        }
    }

    /// A line revolved about z is a cylinder, periodic around; a circle
    /// extruded along z too.
    #[test]
    fn swept_surfaces_become_b_splines_on_their_shape() {
        let g = graph(&format!(
            "{POINTS}#7=CARTESIAN_POINT('',(2.,0.,0.));\n\
             #20=LINE('',#7,#21);\n#21=VECTOR('',#5,1.);\n\
             #22=AXIS1_PLACEMENT('',#4,#5);\n\
             #23=SURFACE_OF_REVOLUTION('',#20,#22);\n\
             #24=AXIS2_PLACEMENT_3D('',#4,#5,#6);\n#25=CIRCLE('',#24,2.);\n\
             #26=SURFACE_OF_LINEAR_EXTRUSION('',#25,#21);"
        ));
        let r = Reader::new(&g, Default::default(), Default::default());
        let hint = [DVec3::new(2.0, 0.0, 0.0), DVec3::new(-2.0, 0.0, 5.0)];
        for id in [23, 26] {
            let s = r.surface_near(id, &hint).unwrap();
            let Surface::Bspline(b) = &s else {
                panic!("{s:?}")
            };
            let [u0, u1] = [b.knots(0)[b.degree()[0]], b.knots(0)[b.count()[0]]];
            let [v0, v1] = [b.knots(1)[b.degree()[1]], b.knots(1)[b.count()[1]]];
            for i in 0..=6 {
                for j in 0..=6 {
                    let u = u0 + (u1 - u0) * i as f64 / 6.0;
                    let v = v0 + (v1 - v0) * j as f64 / 6.0;
                    let p = s.eval(glam::DVec2::new(u, v));
                    assert!((p.truncate().length() - 2.0).abs() < 1e-9, "#{id} {p}");
                }
            }
            // The face's height is covered.
            let lo = b.points().iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
            let hi = b
                .points()
                .iter()
                .map(|p| p.z)
                .fold(f64::NEG_INFINITY, f64::max);
            assert!(lo < 0.0 && hi > 5.0, "#{id} {lo} {hi}");
        }
        let Surface::Bspline(b) = r.surface_near(23, &hint).unwrap() else {
            unreachable!()
        };
        assert_eq!(b.periodic(), [true, false]);
    }
}
