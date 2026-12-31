// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves of a file that no edge bounds: where they begin and end is said by
//! the file in one of several ways.
//!
//! | STEP | pieces |
//! |------|--------|
//! | `TRIMMED_CURVE` | its basis between the two trims |
//! | `CIRCLE`, `ELLIPSE` | whole |
//! | a B-spline curve | whole |
//! | `POLYLINE` | a line from point to point |
//! | `COMPOSITE_CURVE` | the pieces of its segments |
//! | `SURFACE_CURVE` and its kinds | those of its 3D curve |
//!
//! A `LINE` alone has no end and is not read.
//!
//! A trim is a parameter, a point or both. The parameter of a line counts in
//! lengths of its `VECTOR` (`p = o + t·m·d`, `m` the magnitude), that of a
//! circle or an ellipse in the file's unit of angle. Files have been seen
//! whose angles are in another unit than they say, so where a point is given
//! too and the parameter misses it, the point counts.

use super::brep::{missing, number, params, reference, unmapped, Reader};
use super::parse::{Entity, Param};
use super::spline;
use crate::import::bounds::DEPTH;
use crate::import::ImportError;
use glam::DVec3;
use kangal_kernel::curve::{Curve, Line};
use kangal_kernel::tol;
use std::f64::consts::TAU;
use std::sync::Arc;

pub type Piece = (Curve, [f64; 2]);

/// The bounded pieces of curve `id`, in its order.
pub fn pieces(r: &Reader, id: u64) -> Result<Vec<Piece>, ImportError> {
    let mut out = Vec::new();
    add(r, id, 0, &mut out)?;
    Ok(out)
}

fn add(r: &Reader, id: u64, depth: usize, out: &mut Vec<Piece>) -> Result<(), ImportError> {
    let e = r.g.get(id).ok_or_else(|| missing(id, "curve"))?;
    if depth > DEPTH.min(20) {
        return Err(missing(id, "a curve that does not contain itself"));
    }
    if spline::is_bspline_curve(e) {
        let curve = r.curve(id)?;
        let range = curve.domain().ok_or_else(|| missing(id, "knots"))?;
        out.push((curve, range));
        return Ok(());
    }
    let first = e.records.first().ok_or_else(|| missing(id, "curve"))?;
    let (name, ps) = (first.name.as_str(), first.params.as_slice());
    match name {
        "CIRCLE" | "ELLIPSE" => out.push((r.curve(id)?, [0.0, TAU])),
        "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" => {
            add(r, reference(ps, 1, id, name)?, depth + 1, out)?
        }
        "TRIMMED_CURVE" => trimmed(r, id, ps, out)?,
        "POLYLINE" => {
            let refs = ps.get(1).and_then(Param::as_list).unwrap_or(&[]).iter();
            let points = refs
                .map(|p| {
                    r.point(
                        p.as_ref_id()
                            .ok_or_else(|| missing(id, "CARTESIAN_POINT"))?,
                    )
                })
                .collect::<Result<Vec<DVec3>, _>>()?;
            out.extend((points.windows(2)).filter_map(|w| straight(w[0], w[1])));
        }
        _ if e.is("COMPOSITE_CURVE") => {
            let own = composite(e).ok_or_else(|| missing(id, "COMPOSITE_CURVE"))?;
            for segment in own.iter().filter_map(Param::as_ref_id) {
                const N: &str = "COMPOSITE_CURVE_SEGMENT";
                let parent = reference(params(r.g, segment, N)?, 2, segment, N)?;
                add(r, parent, depth + 1, out)?;
            }
        }
        _ => return Err(unmapped(&[(e.type_name(), 1)])),
    }
    Ok(())
}

/// The segments of a composite curve, in either form of the entity.
fn composite(e: &Entity) -> Option<&[Param]> {
    let ps = &e.record("COMPOSITE_CURVE")?.params;
    ps.iter().find_map(Param::as_list)
}

fn straight(a: DVec3, b: DVec3) -> Option<Piece> {
    let long = a.distance(b);
    (long > tol::LINEAR).then(|| (Curve::Line(Line::through(a, b)), [0.0, long]))
}

/// `TRIMMED_CURVE(name, basis, trim_1, trim_2, sense, master)`.
fn trimmed(r: &Reader, id: u64, ps: &[Param], out: &mut Vec<Piece>) -> Result<(), ImportError> {
    const N: &str = "TRIMMED_CURVE";
    let basis = reference(ps, 1, id, N)?;
    let curve = r.curve(basis)?;
    let (mut from, mut to) = (
        trim(r, basis, &curve, ps.get(2)).ok_or_else(|| missing(id, "its first trim"))?,
        trim(r, basis, &curve, ps.get(3)).ok_or_else(|| missing(id, "its second trim"))?,
    );
    // Against the basis the same points are run through the other way.
    if ps.get(4).and_then(Param::as_bool) == Some(false) {
        std::mem::swap(&mut from, &mut to);
    }
    if let Some(period) = curve.period() {
        if to < from {
            to += period * ((from - to) / period).ceil();
        }
        // From a point round to the same one: all of it.
        if to - from <= tol::PARAM || to - from > period {
            to = from + period;
        }
        out.push((curve, [from, to]));
        return Ok(());
    }
    if let Curve::Bspline(b) = &curve {
        let [d0, d1] = b.domain();
        let (from, to) = (from.clamp(d0, d1), to.clamp(d0, d1));
        let cut = |a: f64, c: f64| -> Result<Option<Piece>, ImportError> {
            if c - a <= tol::PARAM {
                return Ok(None);
            }
            if a <= d0 && c >= d1 {
                return Ok(Some((curve.clone(), [d0, d1])));
            }
            let piece = b
                .segment(a, c)
                .map_err(|e| ImportError::new("err_step_bad_geometry", format!("#{id}: {e}")))?;
            let range = piece.domain();
            Ok(Some((Curve::Bspline(Arc::new(piece)), range)))
        };
        // Over the ends of a curve that closes there: in two pieces.
        if to <= from + tol::PARAM {
            if b.eval(d0).distance(b.eval(d1)) > r.merge() {
                return Err(missing(id, "trims in the order of its basis"));
            }
            out.extend(cut(from, d1)?);
            out.extend(cut(d0, to)?);
        } else {
            out.extend(cut(from, to)?);
        }
        return Ok(());
    }
    // A line: the way it runs does not matter.
    out.push((curve, [from.min(to), from.max(to)]));
    Ok(())
}

/// The parameter of a trim on `curve`.
fn trim(r: &Reader, basis: u64, curve: &Curve, trim: Option<&Param>) -> Option<f64> {
    let own = trim.map(std::slice::from_ref)?;
    let given = trim.and_then(Param::as_list).unwrap_or(own);
    let point = (given.iter().filter_map(Param::as_ref_id)).find_map(|p| r.point(p).ok());
    let value = given.iter().find_map(|p| match p {
        Param::Typed(_, v) => v.first()?.as_f64(),
        p => p.as_f64(),
    });
    let t = value
        .filter(|t| t.is_finite())
        .and_then(|t| Some(t * unit(r, basis, curve)?));
    match (t, point) {
        (Some(t), Some(p)) if curve.eval(t).distance(p) > 10.0 * r.merge() => {
            Some(curve.project(p))
        }
        (Some(t), _) => Some(t),
        (None, Some(p)) => Some(curve.project(p)),
        (None, None) => None,
    }
}

/// What one unit of the file's parameter is on the curve read from `basis`.
fn unit(r: &Reader, basis: u64, curve: &Curve) -> Option<f64> {
    match curve {
        Curve::Line(_) => {
            let line = params(r.g, basis, "LINE").ok()?;
            let v = reference(line, 2, basis, "LINE").ok()?;
            let long = number(params(r.g, v, "VECTOR").ok()?, 2, v, "VECTOR").ok()?;
            Some(long * r.units.length)
        }
        Curve::Circle(_) | Curve::Ellipse(_) => Some(r.units.angle),
        _ => Some(1.0),
    }
}
