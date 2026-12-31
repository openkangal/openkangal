// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow: an element set from a straight axis, or from a curve, onto another
//! curve (docs/design/surface-options.md §20). A place keeps its distances
//! from the curve it is taken from: up along the up direction laid square to
//! the curve, and across.

use super::*;
use crate::law::Chain;
use glam::DVec3;
use kangal_kernel::deform::Axis;

/// Places a curve is looked at.
const PLACES: usize = 64;

/// A way with an up direction along it.
enum Way {
    Line(Axis),
    Curve(Chain, DVec3),
}

/// A place of a way: the point, along, up, across.
type Frame = (DVec3, DVec3, DVec3, DVec3);

impl Way {
    fn length(&self) -> f64 {
        match self {
            Way::Line(a) => a.length,
            Way::Curve(c, _) => c.length(),
        }
    }

    /// The frame at length `s`; beyond the ends the way goes on straight.
    fn frame(&self, s: f64) -> Frame {
        match self {
            Way::Line(a) => (a.start + a.dir * s, a.dir, a.side, a.dir.cross(a.side)),
            Way::Curve(c, up) => {
                let on = s.clamp(0.0, c.length());
                let (p, d1, _) = c.at(on);
                let along = d1.normalize_or_zero();
                let up = (*up - along * up.dot(along)).normalize_or_zero();
                (p + along * (s - on), along, up, along.cross(up))
            }
        }
    }

    /// The length of the place `p` belongs to.
    fn place(&self, p: DVec3) -> f64 {
        match self {
            Way::Line(a) => (p - a.start).dot(a.dir),
            Way::Curve(c, _) => {
                let s = c.nearest(p);
                // Off an end: along the straight way beyond it.
                let (at, d1, _) = c.at(s);
                s + (p - at).dot(d1.normalize_or_zero())
            }
        }
    }
}

fn way(doc: &Document, built: &Build, body_of: BodyOf, r: &Reference) -> Result<Chain, Failure> {
    let chain = Chain::gather(doc, built, body_of, r)?;
    if !chain.bends_on() {
        return Err("err_deform_flow_smooth".into());
    }
    Ok(chain)
}

/// Where a curve that lies in a plane has its normal; of another curve the
/// part axis most square to the line between its ends.
fn up_of(c: &Chain) -> DVec3 {
    let at = |k: usize| c.at(c.length() * k as f64 / PLACES as f64).0;
    let places: Vec<DVec3> = (0..=PLACES).map(at).collect();
    let first = places[0];
    let turn: DVec3 = (places.windows(2))
        .map(|w| (w[0] - first).cross(w[1] - first))
        .sum();
    let size = c.length();
    if turn.length() > 1e-6 * size * size {
        let n = turn.normalize();
        if (places.iter()).all(|p| (*p - first).dot(n).abs() <= 1e-6 * (1.0 + size)) {
            // Up as the part axes point.
            return if n.dot(DVec3::new(1.0, 2.0, 4.0)) < 0.0 {
                -n
            } else {
                n
            };
        }
    }
    let chord = (places[PLACES] - first).normalize_or_zero();
    super::deform::best_axis(|x| -chord.dot(x).abs())
}

/// The map of a Flow; `axis` gives the straight axis of the element for an
/// up direction.
pub(super) fn flow(
    doc: &Document,
    built: &Build,
    def: &Deform,
    towards: Option<DVec3>,
    axis: &dyn Fn(Option<DVec3>) -> Result<Axis, Failure>,
    body_of: BodyOf,
) -> Result<impl Fn(DVec3) -> DVec3, Failure> {
    let onto = def.onto.as_ref().ok_or("err_gsd_missing")?;
    let onto = way(doc, built, body_of, onto)?;
    let up = towards.unwrap_or_else(|| up_of(&onto));
    let from = match &def.base {
        Some(r) => Way::Curve(way(doc, built, body_of, r)?, up),
        None => {
            let a = axis(Some(up))?;
            // An axis along the up direction has no such side.
            Way::Line(if a.dir.cross(up).length() < 1e-6 {
                axis(None)?
            } else {
                a
            })
        }
    };
    let onto = Way::Curve(onto, up);
    for w in [&from, &onto] {
        let stands = |k: usize| {
            let s = w.length() * k as f64 / PLACES as f64;
            let (_, along, _, _) = w.frame(s);
            matches!(w, Way::Line(_)) || along.cross(up).length() > 1e-2
        };
        if !(0..=PLACES).all(stands) {
            return Err("err_deform_flow_up".into());
        }
    }
    let (a, b) = (from.length(), onto.length());
    let scale = if def.stretch { b / a } else { 1.0 };
    // A straight axis is turned round itself; a curve is run from its end.
    let back = def.reversed && def.base.is_some();
    Ok(move |p: DVec3| {
        let s = from.place(p);
        let (q, _, up, across) = from.frame(s);
        let (high, wide) = ((p - q).dot(up), (p - q).dot(across));
        let (q, _, up, across) = onto.frame(if back { b - s * scale } else { s * scale });
        q + up * high + across * if back { -wide } else { wide }
    })
}
