// SPDX-License-Identifier: AGPL-3.0-or-later
//! Connect Curve: a curve joining two curves with point, tangent or
//! curvature continuity, or with the rate the curvature changes at
//! (docs/design/curve-laws.md).

use super::*;

/// The continuity of a Connect Curve at one end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Continuity {
    Point,
    #[default]
    Tangency,
    Curvature,
    /// The curvature also changes at the same rate.
    CurvatureRate,
}

impl Continuity {
    pub const ALL: [Continuity; 4] = [
        Continuity::Point,
        Continuity::Tangency,
        Continuity::Curvature,
        Continuity::CurvatureRate,
    ];
    pub const LABELS: &'static [&'static str] = &[
        "opt_connect_point",
        "opt_connect_tangency",
        "opt_connect_curvature",
        "opt_connect_curvature_rate",
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// One end of a Connect Curve.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConnectEnd {
    /// The curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<Reference>,
    /// A point on it (absent: the ends of the two curves nearest each
    /// other).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<Reference>,
    pub continuity: Continuity,
    /// How far the curve follows the tangent; parameter `Tension`.
    pub tension: f64,
    /// Turns the direction (the red arrow).
    pub reversed: bool,
}

impl Default for ConnectEnd {
    fn default() -> ConnectEnd {
        ConnectEnd {
            curve: None,
            point: None,
            continuity: Continuity::Tangency,
            tension: 1.0,
            reversed: false,
        }
    }
}

/// Connect Curve: a curve from a point of one curve to a point of
/// another, continuous with both.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ConnectCurve {
    pub first: ConnectEnd,
    pub second: ConnectEnd,
    /// The curves cut at the connect and joined to it (Trim elements).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trim: bool,
    /// A curve whose shape the connect takes between its ends (connect
    /// type Base Curve).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<Reference>,
}

impl ConnectCurve {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        [&self.first, &self.second]
            .into_iter()
            .flat_map(|e| e.curve.iter().chain(e.point.iter()))
            .chain(&self.base)
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [&mut self.first, &mut self.second]
            .into_iter()
            .flat_map(|e| e.curve.iter_mut().chain(e.point.iter_mut()))
            .chain(&mut self.base)
    }
}

/// Where a connect leaves a curve: the point, the direction out of the
/// curve into the connect, and the curvature vector.
#[derive(Clone, Copy)]
pub(super) struct Joint {
    pub(super) p: DVec3,
    pub(super) out: DVec3,
    k: DVec3,
    /// The third derivative by the length run out of the curve.
    j: DVec3,
    /// The piece of the chain and the parameter it is at.
    piece: usize,
    t: f64,
    /// The connect goes on the way the curve runs there.
    along: bool,
}

impl Joint {
    /// The place and the first three derivatives of a curve that leaves here
    /// at the speed `m`.
    pub(super) fn derivatives(&self, m: f64) -> [DVec3; 4] {
        [self.p, self.out * m, self.k * m.powi(2), self.j * m.powi(3)]
    }
}

/// The points of the Bézier curve over `0..1` that has the place and the
/// derivatives `a` at 0 and, run backwards, `b` at 1.
pub(super) fn ends_from(a: &[DVec3], b: &[DVec3]) -> Vec<DVec3> {
    let n = a.len() + b.len() - 1;
    let nf = n as f64;
    // The first points from an end.
    let from = |d: &[DVec3]| {
        let mut p = vec![d[0]];
        if d.len() > 1 {
            p.push(p[0] + d[1] / nf);
        }
        if d.len() > 2 {
            p.push(d[2] / (nf * (nf - 1.0)) + 2.0 * p[1] - p[0]);
        }
        if d.len() > 3 {
            let e = d[3] / (nf * (nf - 1.0) * (nf - 2.0));
            p.push(e + 3.0 * p[2] - 3.0 * p[1] + p[0]);
        }
        p
    };
    let mut points = from(a);
    points.extend(from(b).into_iter().rev());
    points
}

fn joint(pieces: &[Piece], piece: usize, t: f64, reversed: bool) -> Result<Joint, Failure> {
    let (c, [t0, t1]) = &pieces[piece];
    let d1 = c.d1(t);
    let len = d1.length();
    if len <= 1e-9 {
        return Err("err_connect_tangent".into());
    }
    let u = d1 / len;
    let d2 = c.d2(t);
    let k = (d2 - u * d2.dot(u)) / (len * len);
    let d3 = third(&pieces[piece], t);
    let rate = d3.dot(u) + len.powi(3) * k.length_squared();
    let j = (d3 - u * rate - k * (3.0 * len * d2.dot(u))) / len.powi(3);
    // Out of the curve: beyond its end, before its start; along it at a
    // point between.
    let tol = (t1 - t0).abs() * 1e-9;
    let at_start = piece == 0 && (t - t0).abs() <= tol;
    let at_end = piece + 1 == pieces.len() && (t - t1).abs() <= tol;
    let sense = if (t - t0).abs() <= tol { -1.0 } else { 1.0 };
    let sense = if reversed { -sense } else { sense };
    Ok(Joint {
        p: c.eval(t),
        out: u * sense,
        k,
        j: j * sense,
        piece,
        t,
        // From an end of the curve all of it is kept, whichever way the
        // connect leaves.
        along: at_end || (!at_start && sense > 0.0),
    })
}

/// The third derivative of a curve at its parameter `t`.
fn third((c, [t0, t1]): &Piece, t: f64) -> DVec3 {
    match c {
        Curve::Line(_) => DVec3::ZERO,
        // Run by their angle.
        Curve::Circle(_) | Curve::Ellipse(_) => -c.d1(t),
        Curve::Bspline(b) => curve_derivatives(b, t, 3)[3],
        _ => {
            // A cubic through four near points inside the range.
            let h = (t1 - t0) * 1e-2;
            let h = if t + 3.0 * h > t0.max(*t1) { -h } else { h };
            let at = |k: f64| c.d2(t + h * k);
            (at(1.0) * 4.0 - at(0.0) * 3.0 - at(2.0)) / (2.0 * h)
        }
    }
}

/// The part of `pieces` a trimmed connect keeps, running up to the joint.
fn kept(pieces: &[Piece], j: &Joint) -> Vec<Piece> {
    let (c, [t0, t1]) = &pieces[j.piece];
    let some = |a: f64, b: f64| b - a > 1e-9 * (t1 - t0).abs();
    let mut out: Vec<Piece> = Vec::new();
    if j.along {
        out.extend(pieces[..j.piece].iter().cloned());
        if some(*t0, j.t) {
            out.push((c.clone(), [*t0, j.t]));
        }
    } else {
        let back = |(c, r): &Piece| c.reversed_over(*r);
        out.extend(pieces[j.piece + 1..].iter().rev().map(back));
        if some(j.t, *t1) {
            out.push(c.reversed_over([j.t, *t1]));
        }
    }
    out
}

fn end_pieces(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    end: &ConnectEnd,
) -> Result<Vec<Piece>, Failure> {
    let r = end.curve.as_ref().ok_or("err_gsd_missing")?;
    let mut geo = Geo::default();
    wf::gather(doc, built, body_of, r, &mut geo)?;
    if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
        return Err("err_gsd_parallel_curve".into());
    }
    Ok(geo.curves)
}

/// Where `end` may join: at its point, or at any end of its curve.
fn candidates(
    end: &ConnectEnd,
    pieces: &[Piece],
    at: Option<DVec3>,
) -> Result<Vec<Joint>, Failure> {
    if let Some(p) = at {
        for (k, (c, range)) in pieces.iter().enumerate() {
            let t = c.project_in(p, range[0], range[1]);
            if c.eval(t).distance(p) <= 1e-5 {
                return Ok(vec![joint(pieces, k, t, end.reversed)?]);
            }
        }
        return Err("err_connect_point_off".into());
    }
    // The free ends of the chain.
    let last = pieces.len() - 1;
    Ok(vec![
        joint(pieces, 0, pieces[0].1[0], end.reversed)?,
        joint(pieces, last, pieces[last].1[1], end.reversed)?,
    ])
}

/// The Bézier curve of a Connect Curve, with the curves it joins when they
/// are trimmed.
pub fn connect(
    doc: &Document,
    built: &Build,
    def: &ConnectCurve,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let first = end_pieces(doc, built, body_of, &def.first)?;
    let second = end_pieces(doc, built, body_of, &def.second)?;
    let point = |end: &ConnectEnd| match &end.point {
        Some(r) => wf::point(doc, built, body_of, r).map(Some),
        None => Ok(None),
    };
    let points = [point(&def.first)?, point(&def.second)?];
    let base = match &def.base {
        Some(r) => Some(Chain::gather(doc, built, body_of, r)?),
        None => None,
    };
    let pieces = connected_along(def, [&first, &second], points, base.as_ref())?;
    wf::wire_body(feature, &pieces)
}

/// Where a tension is dragged: the end, the direction it pulls in, and how
/// far a tension of 1 reaches.
#[derive(Clone, Copy, Debug)]
pub struct Pull {
    pub at: DVec3,
    pub way: DVec3,
    pub reach: f64,
}

/// The pulls at the two ends of a Connect Curve.
pub fn pulls(
    doc: &Document,
    built: &Build,
    def: &ConnectCurve,
    body_of: BodyOf,
) -> Result<[Pull; 2], Failure> {
    let first = end_pieces(doc, built, body_of, &def.first)?;
    let second = end_pieces(doc, built, body_of, &def.second)?;
    let point = |end: &ConnectEnd| match &end.point {
        Some(r) => wf::point(doc, built, body_of, r).map(Some),
        None => Ok(None),
    };
    let points = [point(&def.first)?, point(&def.second)?];
    let (a, b) = joints(def, [&first, &second], points)?;
    // A third of the way: where the inner points of a tangent connect are.
    let reach = a.p.distance(b.p) / 3.0;
    Ok([a, b].map(|j| Pull {
        at: j.p,
        way: j.out,
        reach,
    }))
}

/// The ends of the two chains the connect runs between.
fn joints(
    def: &ConnectCurve,
    [first, second]: [&[Piece]; 2],
    points: [Option<DVec3>; 2],
) -> Result<(Joint, Joint), Failure> {
    let a = candidates(&def.first, first, points[0])?;
    let b = candidates(&def.second, second, points[1])?;
    a.iter()
        .flat_map(|x| b.iter().map(move |y| (*x, *y)))
        .min_by(|u, v| u.0.p.distance(u.1.p).total_cmp(&v.0.p.distance(v.1.p)))
        .ok_or_else(|| "err_gsd_missing".into())
}

/// The connect between two chains of curves, from the `points` on them or
/// the ends nearest each other; the references of `def` are not read.
pub fn connected(
    def: &ConnectCurve,
    chains: [&[Piece]; 2],
    points: [Option<DVec3>; 2],
) -> Result<Vec<Piece>, Failure> {
    connected_along(def, chains, points, None)
}

/// [`connected`] in the shape of the curve `base`.
pub fn connected_along(
    def: &ConnectCurve,
    [first, second]: [&[Piece]; 2],
    points: [Option<DVec3>; 2],
    base: Option<&Chain>,
) -> Result<Vec<Piece>, Failure> {
    let (a, b) = joints(def, [first, second], points)?;
    let chord = a.p.distance(b.p);
    if chord <= kangal_kernel::tol::LINEAR {
        return Err("err_connect_same".into());
    }
    let ok = |t: f64| t.is_finite() && t > 0.0;
    if !ok(def.first.tension) || !ok(def.second.tension) {
        return Err("err_bad_value".into());
    }
    let mut pieces = vec![match base {
        Some(base) => super::connect_base::shaped(def, base, &a, &b)?,
        None => {
            let from = |j: &Joint, end: &ConnectEnd| {
                j.derivatives(end.tension * chord)[..=end.continuity.index()].to_vec()
            };
            let points = ends_from(&from(&a, &def.first), &from(&b, &def.second));
            let curve = BsplineCurve::bezier(points, None).map_err(|e| Failure {
                key: "err_gsd_failed",
                detail: Some(Detail::raw(e.to_string())),
            })?;
            let range = curve.domain();
            (Curve::Bspline(Arc::new(curve)), range)
        }
    }];
    if def.trim {
        let mut all = kept(first, &a);
        all.append(&mut pieces);
        all.extend(
            kept(second, &b)
                .iter()
                .rev()
                .map(|(c, r)| c.reversed_over(*r)),
        );
        pieces = all;
    }
    Ok(pieces)
}
