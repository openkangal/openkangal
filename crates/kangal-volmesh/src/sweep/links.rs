// SPDX-License-Identifier: AGPL-3.0-or-later
//! The grids of the faces between start and end: points at the same share of
//! the length on the edges, and blended from the four sides between them
//! (transfinite interpolation, Gordon and Hall 1973).

use super::section::{Rim, Section};
use super::way::{Link, Way};
use super::Unswept;
use glam::{DVec2, DVec3};
use kangal_geom::brep::{CoEdge, EdgeId, Solid};
use kangal_geom::surface::Surface;
use std::ops::{Add, Mul, Sub};

/// Pieces a curve is measured with.
const MEASURE: usize = 1024;

/// The points of a link, layer after layer, each run as the start's loop.
#[derive(Clone, Debug)]
pub(crate) struct Grid {
    pub rows: Vec<Vec<DVec3>>,
    /// Curve parameters of the points of the first and the last row.
    pub along: [Vec<f64>; 2],
    /// Of each layer on the edges at the first and last end.
    pub up: [Vec<f64>; 2],
}

/// An edge measured from its start as it is run.
struct Measured {
    points: Vec<DVec3>,
    params: Vec<f64>,
    length: Vec<f64>,
}

impl Measured {
    fn new(solid: &Solid, c: CoEdge) -> Measured {
        let e = &solid.edges[c.edge];
        let (start, end) = (solid.vertices[e.start], solid.vertices[e.end]);
        let mut params: Vec<f64> = (0..=MEASURE)
            .map(|i| e.t0 + (e.t1 - e.t0) * i as f64 / MEASURE as f64)
            .collect();
        let inner = params[1..MEASURE].iter().map(|t| e.eval(*t));
        let mut points: Vec<DVec3> = std::iter::once(start).chain(inner).collect();
        points.push(end);
        if c.reversed {
            params.reverse();
            points.reverse();
        }
        let mut length = vec![0.0; MEASURE + 1];
        for i in 1..=MEASURE {
            length[i] = length[i - 1] + points[i].distance(points[i - 1]);
        }
        Measured {
            points,
            params,
            length,
        }
    }

    /// The points at the shares `of` its length, with their parameters.
    fn at(&self, solid: &Solid, edge: EdgeId, of: &[f64]) -> (Vec<DVec3>, Vec<f64>) {
        let e = &solid.edges[edge];
        let last = of.len() - 1;
        let one = |(k, share): (usize, &f64)| {
            if k == 0 {
                return (self.points[0], self.params[0]);
            }
            if k == last {
                return (self.points[MEASURE], self.params[MEASURE]);
            }
            let want = share * self.length[MEASURE];
            let j = (self.length.partition_point(|l| *l < want)).clamp(1, MEASURE);
            let own = self.length[j] - self.length[j - 1];
            let part = if own > 0.0 {
                (want - self.length[j - 1]) / own
            } else {
                0.5
            };
            let t = self.params[j - 1] + part * (self.params[j] - self.params[j - 1]);
            (e.eval(t), t)
        };
        of.iter().enumerate().map(one).unzip()
    }

    /// The share of the length at each parameter.
    fn shares(&self, params: &[f64]) -> Vec<f64> {
        let (first, last) = (self.params[0], self.params[MEASURE]);
        let of = |t: &f64| {
            let at = ((t - first) / (last - first)).clamp(0.0, 1.0) * MEASURE as f64;
            let j = (at as usize).min(MEASURE - 1);
            let part = at - j as f64;
            let here = self.length[j] + part * (self.length[j + 1] - self.length[j]);
            here / self.length[MEASURE]
        };
        params.iter().map(of).collect()
    }
}

pub(crate) fn length(solid: &Solid, edge: EdgeId) -> f64 {
    let own = CoEdge {
        edge,
        reversed: false,
    };
    Measured::new(solid, own).length[MEASURE]
}

/// The grids of all links, in the order of `way`.
pub(crate) fn grids(
    solid: &Solid,
    way: &Way,
    section: &Section,
    steps: &[f64],
) -> Result<Vec<Vec<Grid>>, Unswept> {
    let mut out = Vec::with_capacity(way.loops.len());
    for (links, rims) in way.loops.iter().zip(&section.rims) {
        let each = links.iter().zip(rims);
        let own = each.map(|(link, rim)| grid(solid, link, section, rim, steps));
        out.push(own.collect::<Result<Vec<Grid>, Unswept>>()?);
    }
    Ok(out)
}

fn grid(
    solid: &Solid,
    link: &Link,
    section: &Section,
    rim: &Rim,
    steps: &[f64],
) -> Result<Grid, Unswept> {
    let low: Vec<DVec3> = (rim.nodes.iter())
        .map(|n| section.points[*n as usize])
        .collect();
    let across = Measured::new(solid, link.low).shares(&rim.params);
    if across.iter().chain(steps).any(|s| !s.is_finite()) {
        return super::because(format!("face {} has an edge without length", link.face));
    }
    let (high, high_params) = Measured::new(solid, link.high).at(solid, link.high.edge, &across);
    let [first, last] = link
        .ups
        .map(|c| Measured::new(solid, c).at(solid, c.edge, steps));
    let sides = [&low, &high, &first.0, &last.0];
    let surface = &solid.faces[link.face].surface;
    let inner = blended(surface, sides, &across, steps);
    let (n, m) = (across.len() - 1, steps.len() - 1);
    let mut rows = vec![low.clone()];
    for k in 1..m {
        let mut row = vec![first.0[k]];
        row.extend((1..n).map(|j| inner(j, k)));
        row.push(last.0[k]);
        rows.push(row);
    }
    rows.push(high.clone());
    Ok(Grid {
        rows,
        along: [rim.params.clone(), high_params],
        up: [first.1, last.1],
    })
}

/// The place at point `j` along and `k` up between the sides `[low, high,
/// first, last]`, at the shares `u` and `v`.
fn blend<T>(sides: [&[T]; 4], [j, k]: [usize; 2], [u, v]: [f64; 2]) -> T
where
    T: Copy + Add<Output = T> + Sub<Output = T> + Mul<f64, Output = T>,
{
    let [b, t, l, r] = sides;
    let n = b.len() - 1;
    let along = b[j] * (1.0 - v) + t[j] * v + l[k] * (1.0 - u) + r[k] * u;
    let low = b[0] * ((1.0 - u) * (1.0 - v)) + b[n] * (u * (1.0 - v));
    along - low - (t[0] * ((1.0 - u) * v) + t[n] * (u * v))
}

/// The points inside the four sides, on the surface: in its own parameters
/// where all sides have them without a jump, else in space and from there to
/// the surface.
fn blended<'a>(
    surface: &'a Surface,
    sides: [&'a Vec<DVec3>; 4],
    across: &'a [f64],
    steps: &'a [f64],
) -> impl Fn(usize, usize) -> DVec3 + 'a {
    let own = match surface {
        Surface::Plane(_) => None,
        _ => in_parameters(surface, sides),
    };
    move |j, k| {
        let (u, v) = (across[j], steps[k]);
        match &own {
            Some([b, t, l, r]) => surface.eval(blend::<DVec2>([b, t, l, r], [j, k], [u, v])),
            None => {
                let [b, t, l, r] = sides;
                surface
                    .closest(blend::<DVec3>([b, t, l, r], [j, k], [u, v]))
                    .1
            }
        }
    }
}

/// The parameters of the four sides, followed over the period of the surface;
/// `None` where they do not close.
fn in_parameters(surface: &Surface, sides: [&Vec<DVec3>; 4]) -> Option<[Vec<DVec2>; 4]> {
    let domain = surface.domain();
    let near = |v: f64, to: f64, period: Option<f64>| match period {
        Some(p) => v + ((to - v) / p).round() * p,
        None => v,
    };
    let follow = |points: &[DVec3], start: DVec2| -> Vec<DVec2> {
        let mut before = start;
        let step = |p: &DVec3| {
            let uv = surface.project(*p);
            before = DVec2::new(
                near(uv.x, before.x, domain.u_period),
                near(uv.y, before.y, domain.v_period),
            );
            before
        };
        points.iter().map(step).collect()
    };
    let [low, high, first, last] = sides;
    let start = surface.project(low[0]);
    let b = follow(low, start);
    let l = follow(first, start);
    let r = follow(last, *b.last()?);
    let t = follow(high, *l.last()?);
    // The far corner is reached on both ways; over a pole it is not.
    let ends = [*t.last()?, *r.last()?];
    let size = b[0].distance(*b.last()?).max(l[0].distance(*l.last()?));
    let closes = ends[0].distance(ends[1]) <= 1e-6 * size;
    let smooth = [&b, &t, &l, &r].iter().all(|side| {
        let steps = side.windows(2).map(|w| w[0].distance(w[1]));
        steps.fold(0.0, kangal_field::larger) <= 0.75 * size.max(f64::MIN_POSITIVE)
            || side.len() < 3
    });
    (closes && smooth && size > 0.0).then_some([b, t, l, r])
}
