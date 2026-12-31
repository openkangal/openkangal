// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points a dimension measures that no edge ends at (docs/design/
//! shop-notes.md): the corner two edges would make were it not rounded away,
//! and the left, right, lower and upper side of a round.

use crate::drafting_symbols::{line, Style};
use crate::drawing::{CachedEdge, CachedPrim, View};
use crate::drawing_dim::{nearest, reference_to, GeomRef, RefPoint};
use glam::DVec2;
use kangal_kernel::draw2d::Stroke;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Two edges closer than this to parallel make no corner: the sine of half a
/// degree.
const FLAT: f64 = 0.0087;
/// How far (paper mm) the thin lines of a corner run past it.
const PAST: f64 = 1.0;

/// The sides of a round, and the angle each lies at.
const SIDES: [(RefPoint, f64); 4] = [
    (RefPoint::Right, 0.0),
    (RefPoint::Top, FRAC_PI_2),
    (RefPoint::Left, PI),
    (RefPoint::Bottom, 3.0 * FRAC_PI_2),
];

fn v2(p: [f64; 2]) -> DVec2 {
    DVec2::from_array(p)
}

fn ends(p: &CachedPrim) -> Option<(DVec2, DVec2)> {
    match p {
        CachedPrim::Line { a, b } => Some((v2(*a), v2(*b))),
        _ => None,
    }
}

/// Where the lines through `a` and `b` meet; `None`: they run (nearly) the
/// same way.
pub fn crossing(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> Option<DVec2> {
    let (u, v) = (a.1 - a.0, b.1 - b.0);
    let k = u.perp_dot(v);
    if k.abs() <= FLAT * u.length() * v.length() {
        return None;
    }
    Some(a.0 + u * ((b.0 - a.0).perp_dot(v) / k))
}

/// The point of `p`, a circle or an arc, that lies farthest to side `which`;
/// `None` when an arc does not reach it.
pub fn side_of(p: &CachedPrim, which: RefPoint) -> Option<DVec2> {
    let (_, angle) = SIDES.into_iter().find(|(s, _)| *s == which)?;
    let (center, radius) = match p {
        CachedPrim::Circle { center, radius } => (center, radius),
        CachedPrim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let sweep = (end - start).rem_euclid(TAU);
            // An end that lies there counts.
            let turn = (angle - start + 1e-9).rem_euclid(TAU);
            if turn > sweep + 2e-9 {
                return None;
            }
            (center, radius)
        }
        _ => return None,
    };
    Some(v2(*center) + DVec2::from_angle(angle) * *radius)
}

/// The round `r` refers to, by the side of it nearest `q`; `None` when it is
/// no round or has no such side.
pub fn at_side(r: &GeomRef, q: DVec2) -> Option<GeomRef> {
    let there = SIDES
        .into_iter()
        .filter_map(|(s, _)| Some((s, side_of(&r.last, s)?.distance(q))));
    let (side, _) = there.min_by(|a, b| a.1.total_cmp(&b.1))?;
    let mut out = r.clone();
    out.point = Some(side);
    Some(out)
}

/// The corner that arc `r` of view `v` rounds away: where the two lines it
/// runs into would meet.
pub fn rounded_away(v: &View, r: &GeomRef) -> Option<GeomRef> {
    let CachedPrim::Arc {
        center,
        radius,
        start,
        end,
    } = &r.last
    else {
        return None;
    };
    let tol = 1e-4 * (1.0 + radius);
    let beside = |angle: f64| {
        let p = v2(*center) + DVec2::from_angle(angle) * *radius;
        let ends_here = |e: &&CachedEdge| {
            e.source.is_some()
                && ends(&e.prim).is_some_and(|(a, b)| a.distance(p) <= tol || b.distance(p) <= tol)
        };
        let all: Vec<&CachedEdge> = v.cache.edges.iter().filter(ends_here).collect();
        // The one it runs into smoothly, else any.
        let along = DVec2::from_angle(angle).perp();
        let smooth = |e: &&CachedEdge| {
            ends(&e.prim)
                .is_some_and(|(a, b)| (b - a).normalize_or_zero().perp_dot(along).abs() < 1e-3)
        };
        let found = all.iter().copied().find(smooth);
        reference_to(v, found.or_else(|| all.first().copied())?)
    };
    of_two(&beside(*start)?, &beside(*end)?)
}

/// The corner of the two lines `a` and `b` refer to.
pub fn of_two(a: &GeomRef, b: &GeomRef) -> Option<GeomRef> {
    crossing(a.line()?, b.line()?)?;
    let mut out = a.clone();
    out.crossing = Some(Box::new(b.clone()));
    Some(out)
}

impl GeomRef {
    /// The corner it stands for, when it stands for one.
    pub fn corner(&self) -> Option<DVec2> {
        let other = self.crossing.as_deref()?;
        crossing(ends(&self.last)?, ends(&other.last)?)
    }

    /// The thin lines that run on from both edges to their corner, in the
    /// view plane.
    pub fn corner_lines(&self, style: &Style) -> Vec<Stroke> {
        let Some(at) = self.corner() else {
            return Vec::new();
        };
        let past = PAST * style.paper;
        let edges = [Some(&self.last), self.crossing.as_ref().map(|o| &o.last)];
        let run_on = |p: &CachedPrim| {
            let (off, from) = nearest(p, at);
            let way = (at - from).try_normalize().filter(|_| off > 1e-9)?;
            Some(line(from, at + way * past, style.thin))
        };
        edges.into_iter().flatten().filter_map(run_on).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_view::{edge, line, view};

    fn p(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn close(a: Option<DVec2>, b: DVec2) -> bool {
        a.is_some_and(|a| a.distance(b) < 1e-9)
    }

    /// A block 80 x 50 with corners of R10 at the top: the lines that end at
    /// the rounds meet at (0, 50) and (80, 50).
    #[test]
    fn a_corner_is_where_the_edges_would_meet() {
        let top = (p(10.0, 50.0), p(70.0, 50.0));
        let left = (p(0.0, 0.0), p(0.0, 40.0));
        let right = (p(80.0, 40.0), p(80.0, 0.0));
        assert!(close(crossing(top, left), p(0.0, 50.0)));
        assert!(close(crossing(right, top), p(80.0, 50.0)));
        assert_eq!(crossing(left, right), None);
    }

    #[test]
    fn the_round_finds_the_edges_it_runs_into() {
        let cache = crate::drawing::ViewCache {
            edges: vec![
                edge(0, line((0.0, 0.0), (0.0, 40.0))),
                edge(1, line((10.0, 50.0), (70.0, 50.0))),
                edge(
                    2,
                    CachedPrim::Arc {
                        center: [10.0, 40.0],
                        radius: 10.0,
                        start: FRAC_PI_2,
                        end: PI,
                    },
                ),
            ],
            ..Default::default()
        };
        let v = view(cache);
        let round = reference_to(&v, &v.cache.edges[2]).unwrap();
        let corner = rounded_away(&v, &round).unwrap();
        assert!(corner.point().distance(p(0.0, 50.0)) < 1e-9);
        assert!(corner.line().is_none(), "a point, not a length");
        assert_eq!(corner.corner_lines(&Style::default()).len(), 2);
        // The edge moves up by 5: so does the corner.
        let mut moved = v.cache.clone();
        moved.edges[1].prim = line((10.0, 55.0), (70.0, 55.0));
        let mut corner = corner;
        assert!(corner.resolve(&moved));
        assert!(corner.point().distance(p(0.0, 55.0)) < 1e-9);
    }

    /// A slot 60 long and 20 wide: 40 between centres, 60 over all, 20 between
    /// the near sides of its round ends.
    #[test]
    fn a_slot_has_far_sides_and_near_ones_only_on_whole_circles() {
        let end = |x: f64, start: f64| CachedPrim::Arc {
            center: [x, 0.0],
            radius: 10.0,
            start,
            end: start + PI,
        };
        let (left, right) = (end(-20.0, FRAC_PI_2), end(20.0, -FRAC_PI_2));
        let far = |prim, side| side_of(prim, side).unwrap();
        let over = far(&right, RefPoint::Right).x - far(&left, RefPoint::Left).x;
        assert!((over - 60.0).abs() < 1e-9);
        assert_eq!(side_of(&left, RefPoint::Right), None);
        let whole = |x: f64| CachedPrim::Circle {
            center: [x, 0.0],
            radius: 10.0,
        };
        let near = far(&whole(20.0), RefPoint::Left).x - far(&whole(-20.0), RefPoint::Right).x;
        assert!((near - 20.0).abs() < 1e-9);
    }
}
