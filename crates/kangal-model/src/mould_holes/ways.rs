// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the holes run: the lines of the references, carried on to the outside,
//! and the axes of the pins through the body.

use super::{DrilledFrom, MouldHoles};
use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::operations::BodyOf;
use crate::wireframe::{gather, Geo};
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::curve::Curve;
use kangal_kernel::solid_distance::SolidDistance;
use kangal_mould::tool::{between, Way};

/// Two lines meet where they come this near, mm.
pub const MEET: f64 = 0.01;
/// How far a hole goes beyond the outside, more than its radius, mm.
const CLEAR: f64 = 1.0;

/// How a pin's face leans.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turned {
    /// From square to the pin, rad.
    pub lean: f64,
    /// Square to the pin, the way the face falls.
    pub falls: DVec3,
}

/// One hole.
#[derive(Clone, Debug, PartialEq)]
pub struct Bore {
    /// Its middle line within the body.
    pub within: Way,
    /// And as it is cut, beyond the outside.
    pub cut: Way,
    /// The faces it goes through on purpose.
    pub through: Vec<FaceId>,
    /// It goes through the skin of the part more often than in and out.
    pub breaks: bool,
    /// Of a pin: the face at its head.
    pub head: Option<Turned>,
}

impl Bore {
    pub fn along(&self) -> DVec3 {
        (self.cut[1] - self.cut[0]).normalize_or(DVec3::Z)
    }
}

/// Is face `f` the wall of a hole?
pub(super) fn of_a_hole(doc: &Document, body: &Body, f: FaceId) -> bool {
    let maker = body.faces.get(f).and_then(|n| doc.feature(n.feature));
    maker.is_some_and(|m| matches!(m.kind, FeatureKind::Hole(_) | FeatureKind::MouldHoles(_)))
}

fn numbered(key: &'static str, i: usize) -> Failure {
    Failure {
        key,
        detail: Some(Detail::raw(format!("{}", i + 1))),
    }
}

/// What the references stand for.
fn places(
    doc: &Document,
    built: &Build,
    x: &MouldHoles,
    me: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Geo, Failure> {
    let mut geo = Geo::default();
    for r in &x.places {
        if let Some(me) = me {
            if r.features().iter().any(|&f| doc.is_downstream(f, me)) {
                return Err("err_ref_later".into());
            }
        }
        gather(doc, built, body_of, r, &mut geo)?;
    }
    Ok(geo)
}

/// Every crossing of the line from `p` along `d` with the body.
fn crossings(
    skin: &SolidDistance,
    p: DVec3,
    d: DVec3,
) -> Result<Vec<(f64, FaceId, bool)>, Failure> {
    skin.crossings(p, d).map_err(|_| "err_mh_unclear".into())
}

/// The holes for water.
pub fn water(
    doc: &Document,
    built: &Build,
    x: &MouldHoles,
    me: Option<FeatureId>,
    body: &Body,
    skin: &SolidDistance,
    body_of: BodyOf,
) -> Result<Vec<Bore>, Failure> {
    let geo = places(doc, built, x, me, body_of)?;
    let mut lines: Vec<Way> = Vec::new();
    for (i, (curve, [a, b])) in geo.curves.iter().enumerate() {
        if !matches!(curve, Curve::Line(_)) {
            return Err(numbered("err_mh_not_straight", i));
        }
        let way = [curve.eval(*a), curve.eval(*b)];
        if way[0].distance(way[1]) < x.diameter * 1e-3 {
            return Err(numbered("err_mh_short", i));
        }
        lines.push(way);
    }
    if lines.is_empty() {
        return Err("err_mh_no_line".into());
    }
    let radius = 0.5 * x.diameter;
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let along = (line[1] - line[0]).normalize();
        let carried = match x.from {
            DrilledFrom::Start => [true, false],
            DrilledFrom::End => [false, true],
            DrilledFrom::Both => [true, true],
            DrilledFrom::Drawn => [false, false],
        };
        let (mut within, mut cut) = (*line, *line);
        for side in 0..2 {
            let out_of = if side == 0 { -along } else { along };
            let end = line[side];
            let outside = skin.distance(end) > MEET && skin.contains(end) == Some(false);
            if carried[side] && !outside {
                let met = crossings(skin, end, out_of)?;
                let far = match met.last() {
                    Some(last) => last.0,
                    // It begins on the outside.
                    None if skin.distance(end) <= MEET => 0.0,
                    None => return Err(numbered("err_mh_no_way", i)),
                };
                within[side] = end + out_of * far;
                cut[side] = within[side] + out_of * (radius + CLEAR);
            } else {
                // A drill runs on a little where it meets another line, or the
                // flat end would only touch the wall of the other hole.
                let mut others = lines.iter().enumerate().filter(|(j, _)| *j != i);
                let meets = others.any(|(_, o)| between([end, end], *o).0 <= MEET);
                if meets {
                    cut[side] = end + out_of * (0.5 * radius);
                }
            }
        }
        // From a little before its beginning, so that the way in counts too.
        let length = within[0].distance(within[1]);
        let met = crossings(skin, within[0] - along * CLEAR, along)?;
        let met: Vec<_> = (met.iter())
            .filter(|c| c.0 <= length + 2.0 * CLEAR)
            .collect();
        let through: Vec<FaceId> = met.iter().map(|c| c.1).collect();
        // Through an edge both its faces are met at one place.
        let mut skins: Vec<f64> = (met.iter())
            .filter(|c| !of_a_hole(doc, body, c.1))
            .map(|c| c.0)
            .collect();
        skins.dedup_by(|b, a| (*b - *a).abs() < 1e-6);
        let blind = skin.contains(within[1] - along * MEET) == Some(true)
            && skin.contains(within[1] + along * MEET) == Some(true);
        out.push(Bore {
            within,
            cut,
            breaks: skins.len() > if blind { 1 } else { 2 },
            through,
            head: None,
        });
    }
    Ok(out)
}

/// The holes of the pins, each from the back of the body to its front.
#[allow(clippy::too_many_arguments)]
pub fn pins(
    doc: &Document,
    built: &Build,
    x: &MouldHoles,
    me: Option<FeatureId>,
    body: &Body,
    skin: &SolidDistance,
    body_of: BodyOf,
) -> Result<Vec<Bore>, Failure> {
    let points = places(doc, built, x, me, body_of)?.points;
    if points.is_empty() {
        return Err("err_mh_no_point".into());
    }
    let d = match &x.pull {
        Some(r) => {
            let owner = r.features().last().and_then(|&f| body_of(f));
            let g = crate::transformation::resolve(doc, built, owner.as_deref(), me, r)?;
            let d = g.direction().and_then(|d| d.try_normalize());
            d.ok_or("err_ref_not_direction")?
        }
        None => DVec3::Z,
    };
    let d = if x.reversed { -d } else { d };
    let (lo, hi) = skin.bounds();
    let long = lo.distance(hi);
    let middle = 0.5 * (lo + hi);
    let mut out = Vec::new();
    for (i, p) in points.iter().enumerate() {
        // On the axis, before everything the body has.
        let from = *p + d * ((middle - *p).dot(d) - long);
        let met = crossings(skin, from, d)?;
        let solid: Vec<_> = (met.iter())
            .filter(|c| !of_a_hole(doc, body, c.1))
            .collect();
        let (Some(first), Some(last)) = (solid.first(), solid.last()) else {
            return Err(numbered("err_mh_beside", i));
        };
        let within = [from + d * first.0, from + d * last.0];
        let normal = skin.signed_with_gradient(within[1]).1;
        let falls = normal - d * normal.dot(d);
        out.push(Bore {
            within,
            cut: [within[0], from + d * (2.0 * long + CLEAR)],
            through: met.iter().map(|c| c.1).collect(),
            breaks: false,
            head: Some(Turned {
                lean: falls.length().atan2(normal.dot(d).abs()),
                falls: falls.normalize_or(DVec3::ZERO),
            }),
        });
    }
    Ok(out)
}
