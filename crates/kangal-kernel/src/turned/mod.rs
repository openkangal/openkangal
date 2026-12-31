// SPDX-License-Identifier: AGPL-3.0-or-later
//! The distance of two bodies built round one axis, told by radius and height
//! alone (docs/design/clash.md, "Parts round one axis").
//!
//! A point turned about the axis keeps its radius and its height, and two
//! points are never nearer to each other than their radii and heights are. So
//! each body is laid into the half plane of radius and height ([`Profile`]): a
//! face turned about the axis becomes a line there, any other face (a blade) an
//! area. Lines are measured exactly, and where one goes all the way round,
//! their distance is that of the faces; of the areas it is enough to know that
//! they stay away. Eighty vanes in a casing are then two lines that lie on each
//! other and one vane, where the search from face to face takes ten seconds and
//! the intersection half a minute.

mod image;
mod like;
mod line;
mod outline;
mod seen_from;
mod sides;
#[cfg(test)]
mod tests;

use crate::brep::Solid;
use crate::geom::{Frame, Mesh};
use crate::measure::Closest;
use crate::tol;
use glam::{DVec2, DVec3};
use image::{Areas, Image};
use outline::Round;
use sides::Side;

/// What is told of the distance to a face that is not turned is at most this
/// far off (mm).
const FINE: f64 = 0.02;
/// So far apart no two areas have to be but to share nothing.
const APART: f64 = 10.0 * tol::LINEAR;

/// A body laid into the half plane of radius and height.
pub struct Profile {
    axis: Frame,
    rounds: Vec<Round>,
    /// The other faces, one for all that are the same turned.
    others: Vec<usize>,
    /// Their areas, by the triangles they have at first.
    drawn: Image,
    /// Shells none of whose faces is a round: a point of each.
    loose: Vec<DVec2>,
    lo: DVec2,
    hi: DVec2,
}

/// What two bodies do that share no volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gap {
    /// More than the reach asked for.
    Beyond,
    /// The least distance, exactly.
    Exact(Closest),
    /// The least distance, at most so far off.
    Within(Closest, f64),
    /// The least distance is at most this, which is no more than was asked
    /// for (`near`).
    Near(Closest),
}

impl Profile {
    /// `None`: no face of `solid` is turned about an axis, but planes. `mesh`:
    /// its triangles, with the numbers of their faces.
    pub fn new(solid: &Solid, mesh: &Mesh) -> Option<Profile> {
        let axis = outline::main_axis(solid)?;
        let (rounds, rest) = outline::rounds(solid, mesh, &axis);
        if rounds.is_empty() {
            return None;
        }
        let others = like::alike(solid, &rest, &axis);
        let drawn = Image::of(solid, &others, &axis, image::FINENESS[0]);
        let ends = rounds.iter().map(|r| r.line.bounds());
        let ends = ends.chain(drawn.areas.iter().map(|a| (a.lo, a.hi)));
        let (lo, hi) = ends.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        let is_round = |f: &usize| rest.binary_search(f).is_err();
        let bare = solid
            .shells
            .iter()
            .filter(|s| !s.faces.iter().any(is_round));
        let corner = |s: &crate::brep::Shell| {
            let ce = solid.faces[*s.faces.first()?].loops.first()?.first()?;
            let e = &solid.edges[ce.edge];
            Some(outline::seen(&axis, e.eval(e.t0)))
        };
        let loose = bare.map(corner).collect::<Option<Vec<_>>>()?;
        Some(Profile {
            axis,
            rounds,
            others,
            drawn,
            loose,
            lo,
            hi,
        })
    }

    /// The point at radius and height `q`, on the side of `beside`.
    fn there(&self, q: DVec2, beside: DVec3) -> DVec3 {
        let l = self.axis.to_local(beside);
        let way = DVec2::new(l.x, l.y).try_normalize().unwrap_or(DVec2::X);
        (self.axis).to_world(DVec3::new(way.x * q.x, way.y * q.x, q.y))
    }
}

/// The distance of `a` and `b`, looked for up to `reach`; where it is no more
/// than `near`, that is enough to know. `None`: they have no axis in common,
/// may share a volume, or it cannot be told this way.
pub fn gap(
    (a, pa): (&Solid, &Profile),
    (b, pb): (&Solid, &Profile),
    reach: f64,
    near: f64,
) -> Option<Gap> {
    if !outline::is_axis(&pa.axis, pb.axis.origin, pb.axis.z) {
        return None;
    }
    // `b` as `a` sees it: heights along the same way from the same place.
    let turned;
    let pb = match pa.axis == pb.axis {
        true => pb,
        false => {
            turned = pb.seen_from(&pa.axis);
            &turned
        }
    };
    let lines = nearest_rounds(pa, pb);
    let corner = nearest_corner(pa, pb);
    let known = |c: &Option<Closest>| c.map_or(f64::INFINITY, |c| c.distance);
    let best = if known(&corner) < known(&lines.told) - tol::LINEAR {
        corner
    } else {
        lines.told
    };
    let touches = known(&best) <= near;
    // How far apart all else has to be for that to be the least distance.
    let away = match best {
        _ if touches => APART,
        Some(c) if c.distance <= reach && !c.exact => (c.distance - FINE).max(APART),
        Some(c) => c.distance.min(reach),
        None => reach,
    };
    if !touches && lines.least < away - tol::LINEAR {
        return None;
    }
    let (of_a, of_b) = (Areas::new(a, pa), Areas::new(b, pb));
    let [of_a, of_b] = image::stay_away(of_a, of_b, away.max(APART))?;
    let (sa, sb) = (Side::new(a, pa, &of_a), Side::new(b, pb, &of_b));
    if !sides::share_nothing(&sa, &sb) {
        return None;
    }
    Some(match best {
        // The areas were asked to stay away from touching only.
        Some(c) if touches && !(c.exact && c.distance <= APART) => Gap::Near(c),
        Some(c) if c.distance <= reach && c.exact => Gap::Exact(c),
        Some(c) if c.distance <= reach => Gap::Within(c, FINE),
        _ => Gap::Beyond,
    })
}

/// How near the rounds of two bodies come.
struct Rounds {
    /// The least distance of two of them that is one of the faces: one of the
    /// two goes all the way round.
    told: Option<Closest>,
    /// None is nearer than this.
    least: f64,
}

fn nearest_rounds(pa: &Profile, pb: &Profile) -> Rounds {
    let mut out = Rounds {
        told: None,
        least: f64::INFINITY,
    };
    for x in &pa.rounds {
        for y in &pb.rounds {
            let (d, p, q) = x.line.closest(&y.line);
            out.least = out.least.min(d);
            if (x.whole || y.whole) && out.told.is_none_or(|b| d < b.distance) {
                // At the place round the axis where the shorter one is.
                let beside = if x.whole { y.beside } else { x.beside };
                out.told = Some(Closest {
                    distance: d,
                    a: pa.there(p, beside),
                    b: pa.there(q, beside),
                    exact: true,
                });
            }
        }
    }
    out
}

/// The nearest corner of a triangle of a face that is not turned to a round of
/// the other body that goes all the way: the bodies are no farther apart.
fn nearest_corner(pa: &Profile, pb: &Profile) -> Option<Closest> {
    let mut best: Option<Closest> = None;
    for (own, other, first) in [(pa, pb, false), (pb, pa, true)] {
        let whole: Vec<_> = other.rounds.iter().filter(|r| r.whole).collect();
        let corners = own.drawn.areas.iter().flat_map(|a| &a.pieces);
        for l in corners.flat_map(|p| p.l) {
            let q = image::flat(l);
            // Beside all of the other one, and farther than what is known.
            let beside = (other.lo - q).max(q - other.hi).max(DVec2::ZERO);
            if best.is_some_and(|b| beside.length() >= b.distance) {
                continue;
            }
            let feet = whole.iter().map(|r| r.line.nearest(q));
            let Some((d, foot)) = feet.min_by(|a, b| a.0.total_cmp(&b.0)) else {
                break;
            };
            if best.is_none_or(|b| d < b.distance) {
                let at = pa.axis.to_world(l);
                let foot = pa.there(foot, at);
                let (a, b) = if first { (foot, at) } else { (at, foot) };
                best = Some(Closest {
                    distance: d,
                    a,
                    b,
                    exact: false,
                });
            }
        }
    }
    best
}
