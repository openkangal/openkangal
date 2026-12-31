// SPDX-License-Identifier: AGPL-3.0-or-later
//! Distances measured from the side of a circle or arc instead of its
//! centre: `Part::Curve` is the side towards what is measured to,
//! `Part::FarSide` the one away from it (docs/design/sketch-options.md).
//!
//! With `c` the distance of the centres (or of the centre and a line) and
//! `s` the sum of the radii, a near side counted negative, the dimension is
//! `c + s`; where the circle reaches over what it is measured to that is
//! negative and the dimension is `-(c + s)`. `side` holds both choices: its
//! sign the side of the line the centre is on, 2 instead of 1 for a circle
//! that reaches over.

use super::equations::{side_of, sign};
use super::model::Model;
use crate::sketch::{ConstraintKind, Part, Ref, Sketch};
use glam::DVec2;
use kangal_solve::{Affine, Kind, ParamId, Point};

/// Is `r` a side of a circle or arc?
fn side(m: &Model, r: &Ref) -> Option<(Point, ParamId, f64)> {
    let k = match r.part {
        Part::Curve => -1.0,
        Part::FarSide => 1.0,
        _ => return None,
    };
    let whole = Ref {
        part: Part::Curve,
        ..*r
    };
    m.circle(&whole).map(|(c, radius)| (c, radius, k))
}

enum Between {
    Points(Point, Point),
    /// A centre and a line.
    Line(Point, (Point, Point)),
}

struct Sides {
    between: Between,
    radii: Vec<(ParamId, f64)>,
}

fn sides(m: &Model, a: &Ref, b: &Ref) -> Option<Sides> {
    let of = |r: &Ref| side(m, r);
    let radii: Vec<(ParamId, f64)> = [a, b]
        .into_iter()
        .filter_map(|r| of(r).map(|(_, radius, k)| (radius, k)))
        .collect();
    if radii.is_empty() {
        return None;
    }
    let point = |r: &Ref| of(r).map(|s| s.0).or_else(|| m.point(r));
    let between = match (point(a), point(b)) {
        (Some(p), Some(q)) => Between::Points(p, q),
        (Some(p), None) => Between::Line(p, m.line(b)?),
        (None, Some(q)) => Between::Line(q, m.line(a)?),
        (None, None) => return None,
    };
    Some(Sides { between, radii })
}

impl Sides {
    /// The signed distance of the centres, and with the radii.
    fn now(&self, m: &Model) -> (f64, f64) {
        let centres = match self.between {
            Between::Points(p, q) => m.at(p).distance(m.at(q)),
            Between::Line(p, (s, e)) => side_of(m.at(p), m.at(s), m.at(e)),
        };
        let radii: f64 = self.radii.iter().map(|(r, k)| k * m.sys.value(*r)).sum();
        (centres, centres.abs() + radii)
    }
}

/// `side` of a distance to the side of a circle as the sketch stands.
pub(super) fn branch(m: &Model, a: &Ref, b: &Ref) -> Option<i8> {
    let (centres, value) = sides(m, a, b)?.now(m);
    Some(sign(centres) as i8 * if value < -1e-9 { 2 } else { 1 })
}

pub(super) fn measured(m: &Model, a: &Ref, b: &Ref) -> Option<f64> {
    Some(sides(m, a, b)?.now(m).1.abs())
}

pub(super) fn equation(m: &Model, a: &Ref, b: &Ref, value: f64, side: i8) -> Option<Kind> {
    let s = sides(m, a, b)?;
    let over = if side.abs() == 2 { -1.0 } else { 1.0 };
    // The distance of the centres: the value less the radii.
    let on = match s.between {
        Between::Points(..) => 1.0,
        Between::Line(..) => f64::from(side.signum()),
    };
    let d = Affine {
        terms: s.radii.iter().map(|(r, k)| (*r, -k * on)).collect(),
        constant: over * value * on,
    };
    Some(match s.between {
        Between::Points(p, q) => Kind::Distance { p, q, d },
        Between::Line(p, (a, b)) => Kind::PointLine { p, a, b, d },
    })
}

/// The two places a distance from the side of a circle runs between, for
/// drawing it; `None` for any other constraint.
pub fn side_ends(sketch: &Sketch, kind: &ConstraintKind) -> Option<(DVec2, DVec2)> {
    let ConstraintKind::Distance { a, b, .. } = kind else {
        return None;
    };
    let m = Model::new(sketch);
    let s = sides(&m, a, b)?;
    let centre = |r: &Ref| side(&m, r).map(|s| s.0).or_else(|| m.point(r));
    let foot = |p: DVec2, (s, e): (Point, Point)| {
        let (s, e) = (m.at(s), m.at(e));
        s + (e - s) * ((p - s).dot(e - s) / (e - s).length_squared().max(1e-300))
    };
    let (p, q) = match s.between {
        Between::Points(p, q) => (m.at(p), m.at(q)),
        Between::Line(p, line) if centre(a).is_some() => (m.at(p), foot(m.at(p), line)),
        Between::Line(p, line) => (foot(m.at(p), line), m.at(p)),
    };
    let along = (q - p).normalize_or(DVec2::X);
    let rim = |r: &Ref, c: DVec2, towards: DVec2| match side(&m, r) {
        Some((_, radius, k)) => c - towards * k * m.sys.value(radius),
        None => c,
    };
    Some((rim(a, p, along), rim(b, q, -along)))
}
