// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solver equations on a free curve itself (a spline or ellipse): the fitted
//! offset of one (`ConstraintKind::Offset` whose copy is a spline;
//! docs/design/spline.md, "Offset").

use super::curve_cache::CurveCache;
use super::Model;
use crate::curve_offset::FreeCurve;
use crate::sketch::{
    ConstraintKind, ElementId, OffsetJoint, OffsetLink, Part, Ref, Sketch, SketchEntity,
};
use glam::DVec2;
use kangal_solve::Point;
use kangal_solve::{Kind, Numeric, ParamId};
use std::sync::Arc;

/// The splines and ellipses of `sketch` as they are.
pub(super) fn curves(sketch: &Sketch) -> Vec<(ElementId, SketchEntity)> {
    sketch
        .elements
        .iter()
        .filter(|e| {
            matches!(
                e.curve,
                SketchEntity::Spline { .. } | SketchEntity::Ellipse { .. }
            )
        })
        .map(|e| (e.id, e.curve.clone()))
        .collect()
}

/// The curve of a spline or ellipse from the values of its unknowns, shaped
/// (closed, end tangents, arc or whole) like `template`.
pub(super) fn from_values(template: &SketchEntity, v: &[f64]) -> Option<FreeCurve> {
    FreeCurve::of(&entity_from_values(template, v)?)
}

/// The spline or ellipse itself.
pub(super) fn entity_from_values(template: &SketchEntity, v: &[f64]) -> Option<SketchEntity> {
    let at = |i: usize| DVec2::new(v[i], v[i + 1]);
    Some(match *template {
        SketchEntity::Spline {
            closed,
            start_tangent,
            end_tangent,
            ref shape,
            ..
        } => {
            let mut shape = shape.clone();
            let points = v.len() / 2 - shape.handles.len();
            for (k, h) in shape.handles.iter_mut().enumerate() {
                h.tip = at(2 * (points + k));
            }
            SketchEntity::Spline {
                points: (0..points).map(|k| at(2 * k)).collect(),
                closed,
                start_tangent,
                end_tangent,
                shape,
            }
        }
        SketchEntity::Ellipse { arc, .. } => SketchEntity::Ellipse {
            center: at(0),
            major: at(2) - at(0),
            minor: v[4],
            arc: arc.map(|_| [at(5), at(7)]),
        },
        _ => return None,
    })
}

/// A parameter of a free curve as a fraction of its domain: constant, or an
/// unknown (an end that a corner places).
#[derive(Clone, Copy)]
enum Fraction {
    At(f64),
    Unknown(ParamId),
}

/// The equations of one link whose copy is the fitted offset of a spline or
/// ellipse: each point of the copy stays on the exact offset at its fraction
/// of the way between the copy's ends. An end at a corner slides along the
/// offset until it meets its neighbour.
pub(super) fn offset_equations(
    m: &mut Model,
    link: &OffsetLink,
    d: f64,
    before: OffsetJoint,
    out: &mut Vec<Kind>,
) -> Option<()> {
    let source = link.source.element()?;
    let copy = link.copy.element()?;
    let template = m.free.iter().find(|f| f.0 == source)?.1.clone();
    let su = m.unknowns(source)?.to_vec();
    let cu = m.unknowns(copy)?.to_vec();
    let closed = m.spline(copy)?;
    let values: Vec<f64> = su.iter().map(|&p| m.sys.value(p)).collect();
    let curve = from_values(&template, &values)?;
    let [a, b] = curve.domain();
    let n = cu.len() / 2;
    let at: Vec<f64> = (0..n)
        .map(|k| {
            let p = m.at((cu[2 * k], cu[2 * k + 1]));
            (curve.project(p) - a) / (b - a)
        })
        .collect();
    // The ends: where they are along the source, and whether this link
    // places them.
    let mut ends = [Fraction::At(0.0), Fraction::At(1.0)];
    let mut placed = [true, true];
    if !closed {
        for (own, end) in ends.iter_mut().enumerate() {
            // Travelled backwards, the curve's own end is where it starts.
            let arriving = (own == 1) != link.reversed;
            let joint = if arriving { link.next } else { before };
            match joint {
                OffsetJoint::Open => {}
                OffsetJoint::Smooth => placed[own] = arriving,
                OffsetJoint::Corner => {
                    let k = if own == 0 { 0 } else { n - 1 };
                    *end = Fraction::Unknown(m.sys.param(at[k]));
                }
            }
        }
    }
    let (first, last) = (at[0], at[n - 1]);
    let span = if (last - first).abs() < 1.0e-9 {
        1.0
    } else {
        last - first
    };
    // One cache for the whole link: every equation reads the same source.
    let cache = CurveCache::new(template);
    for (k, &t) in at.iter().enumerate() {
        let end = if closed {
            None
        } else if k == 0 {
            Some(0)
        } else if k + 1 == n {
            Some(1)
        } else {
            None
        };
        if end.is_some_and(|i| !placed[i]) {
            continue;
        }
        // The fraction the point sits at: from `from` towards `to` by
        // `share`.
        let (from, to, share) = match end {
            Some(i) => (ends[i], ends[i], 0.0),
            None if closed => (Fraction::At(t), Fraction::At(t), 0.0),
            None => (ends[0], ends[1], (t - first) / span),
        };
        for axis in 0..2 {
            let mut params = su.clone();
            params.push(cu[2 * k + axis]);
            let mut slot = |f: Fraction| match f {
                Fraction::At(v) => Err(v),
                Fraction::Unknown(p) => {
                    params.push(p);
                    Ok(params.len() - 1)
                }
            };
            let (from, to) = (slot(from), slot(to));
            let cache = cache.clone();
            let count = su.len();
            let f = move |v: &[f64]| {
                let Some(curve) = cache.get(&v[..count]) else {
                    return 0.0;
                };
                let value = |f: Result<usize, f64>| match f {
                    Ok(i) => v[i],
                    Err(x) => x,
                };
                let u = value(from) + share * (value(to) - value(from));
                let [a, b] = curve.domain();
                let p = curve.offset_point(a + u * (b - a), d);
                v[count] - if axis == 0 { p.x } else { p.y }
            };
            out.push(Kind::Numeric {
                params,
                f: Numeric(Arc::new(f)),
            });
        }
    }
    Some(())
}

/// The spline a curve reference names: its values and shape.
fn spline_of(m: &Model, r: &Ref) -> Option<(Vec<ParamId>, SketchEntity)> {
    let id = r.element().filter(|_| r.part == Part::Curve)?;
    m.spline(id)?;
    let template = m.free.iter().find(|f| f.0 == id)?.1.clone();
    Some((m.unknowns(id)?.to_vec(), template))
}

/// The length of a spline, as a part of a sum.
pub(super) fn curve_length(m: &Model, r: &Ref) -> Option<Kind> {
    let (su, template) = spline_of(m, r)?;
    Some(on_spline(&su, &template, Vec::new(), |c, _| c.length()))
}

/// The fraction of the way along the spline of the point nearest `p`.
fn fraction_near(m: &Model, su: &[ParamId], template: &SketchEntity, p: DVec2) -> Option<f64> {
    let values: Vec<f64> = su.iter().map(|&u| m.sys.value(u)).collect();
    let curve = from_values(template, &values)?;
    let [a, b] = curve.domain();
    Some((curve.project(p) - a) / (b - a))
}

/// A numeric equation over the spline's values followed by `extra`: `f` of
/// the curve and the values of `extra`.
fn on_spline(
    su: &[ParamId],
    template: &SketchEntity,
    extra: Vec<ParamId>,
    f: impl Fn(&FreeCurve, &[f64]) -> f64 + Send + Sync + 'static,
) -> Kind {
    let count = su.len();
    let cache = CurveCache::new(template.clone());
    let mut params = su.to_vec();
    params.extend(extra);
    Kind::Numeric {
        params,
        f: Numeric(Arc::new(move |v: &[f64]| {
            cache.get(&v[..count]).map_or(0.0, |c| f(&c, &v[count..]))
        })),
    }
}

/// The point and the derivative at fraction `u` of the way along `curve`.
fn at_fraction(curve: &FreeCurve, u: f64) -> (DVec2, DVec2) {
    let [a, b] = curve.domain();
    let t = a + u * (b - a);
    (curve.point(t), curve.derivative(t))
}

/// The equations of point `p` on a spline (a coincidence): an unknown
/// place along the curve, and the point there in x and y. `None` when
/// `curve` is no spline.
pub(super) fn point_on(m: &mut Model, p: Point, curve: &Ref) -> Option<Vec<Kind>> {
    let (su, template) = spline_of(m, curve)?;
    let u = fraction_near(m, &su, &template, m.at(p))?;
    let u = m.sys.param(u);
    Some(
        [p.0, p.1]
            .into_iter()
            .enumerate()
            .map(|(axis, coordinate)| {
                on_spline(&su, &template, vec![coordinate, u], move |c, v| {
                    let q = at_fraction(c, v[1]).0;
                    v[0] - if axis == 0 { q.x } else { q.y }
                })
            })
            .collect(),
    )
}

/// The equations of a line or circle touching a spline somewhere: an unknown
/// place along the curve where the two meet in the same direction. `None`
/// when neither reference is a spline or the other is no line or circle.
pub(super) fn tangent(m: &mut Model, a: &Ref, b: &Ref) -> Option<Vec<Kind>> {
    let ((su, template), other) = match (spline_of(m, a), spline_of(m, b)) {
        (Some(s), None) => (s, b),
        (None, Some(s)) => (s, a),
        _ => return None,
    };
    let values: Vec<f64> = su.iter().map(|&u| m.sys.value(u)).collect();
    let curve = from_values(&template, &values)?;
    let [t0, t1] = curve.domain();
    let samples = curve.samples(t0, t1, 24);
    if let Some((s, e)) = m.line(other) {
        let (p, q) = (m.at(s), m.at(e));
        let along = (q - p).try_normalize()?;
        // Start where the curve comes closest to running along the line.
        let miss = |t: f64| {
            let d = curve.point(t) - p;
            d.perp_dot(along).abs() + curve.tangent(t).perp_dot(along).abs() * d.length()
        };
        let t = *samples
            .iter()
            .min_by(|x, y| miss(**x).total_cmp(&miss(**y)))?;
        let u = m.sys.param((t - t0) / (t1 - t0));
        let line = vec![s.0, s.1, e.0, e.1, u];
        let touch = on_spline(&su, &template, line.clone(), |c, v| {
            let (p, q) = (DVec2::new(v[0], v[1]), DVec2::new(v[2], v[3]));
            (q - p)
                .normalize_or_zero()
                .perp_dot(at_fraction(c, v[4]).0 - p)
        });
        let along = on_spline(&su, &template, line, |c, v| {
            let d = DVec2::new(v[2] - v[0], v[3] - v[1]).normalize_or_zero();
            d.perp_dot(at_fraction(c, v[4]).1.normalize_or_zero())
        });
        return Some(vec![touch, along]);
    }
    let (centre, radius) = m.circle(other)?;
    let (c, r) = (m.at(centre), m.sys.value(radius));
    let t = *samples.iter().min_by(|x, y| {
        let miss = |t: f64| (curve.point(t).distance(c) - r).abs();
        miss(**x).total_cmp(&miss(**y))
    })?;
    let u = m.sys.param((t - t0) / (t1 - t0));
    let circle = vec![centre.0, centre.1, radius, u];
    let touch = on_spline(&su, &template, circle.clone(), |c, v| {
        at_fraction(c, v[3]).0.distance(DVec2::new(v[0], v[1])) - v[2]
    });
    let square = on_spline(&su, &template, circle, |c, v| {
        let (p, d) = at_fraction(c, v[3]);
        (p - DVec2::new(v[0], v[1])).dot(d.normalize_or_zero())
    });
    Some(vec![touch, square])
}

/// The end tangents of the splines that are offset.
pub(super) fn offset_source_tangents(sketch: &Sketch) -> Vec<Option<DVec2>> {
    sketch
        .constraints
        .iter()
        .filter_map(|c| match &c.kind {
            ConstraintKind::Offset { links, .. } => Some(links),
            _ => None,
        })
        .flatten()
        .filter_map(|l| match &sketch.element(l.source.element()?)?.curve {
            SketchEntity::Spline {
                start_tangent,
                end_tangent,
                ..
            } => Some([*start_tangent, *end_tangent]),
            _ => None,
        })
        .flatten()
        .collect()
}

/// How far the fitted copy of `link` lies from its source (its middle point).
pub(super) fn offset_distance(sketch: &Sketch, link: &OffsetLink) -> Option<f64> {
    let curve = |id| sketch.element(id).map(|e| &e.curve);
    let source = FreeCurve::of(curve(link.source.element()?)?)?;
    let SketchEntity::Spline { points, .. } = curve(link.copy.element()?)? else {
        return None;
    };
    let p = *points.get(points.len() / 2)?;
    Some(source.point(source.project(p)).distance(p))
}
