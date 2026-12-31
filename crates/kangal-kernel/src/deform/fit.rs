// SPDX-License-Identifier: AGPL-3.0-or-later
//! The B-spline forms of a mapped edge and a mapped face
//! (docs/design/surface-options.md §6), over the parameters they had.

use super::DeformError;
use crate::brep::Edge;
use crate::bspline::{BsplineCurve, BsplineSurface};
use crate::curve::Curve;
use crate::geom::Plane;
use crate::surface::{Domain, Surface};
use glam::{DVec2, DVec3};

/// How far a mapped face or edge may lie from its form: less than half the
/// tolerance an edge must lie on its face within.
pub(super) const FIT: f64 = 3e-7;

/// How far a mapped face may lie from a plane to be one, and the steps it is
/// looked at in each way.
const FLAT: f64 = 1e-9;
const LOOKS: usize = 16;

/// Steps along a face or an edge to begin with, and the most tried.
pub(super) const FIRST: usize = 8;
pub(super) const MOST: usize = 512;

/// The part of a surface's parameters a face covers.
pub(super) struct Area {
    /// Per direction the range with the knots of the surface inside it.
    pub(super) breaks: [Vec<f64>; 2],
    /// The whole period of the direction.
    pub(super) round: [bool; 2],
}

impl Area {
    pub fn of(s: &Surface, lo: DVec2, hi: DVec2) -> Area {
        let Domain {
            u,
            v,
            u_period,
            v_period,
        } = s.domain();
        let knots = |dir: usize| -> Vec<f64> {
            match s {
                Surface::Bspline(b) => b.knots(dir).to_vec(),
                Surface::Extrusion(x) if dir == 0 => x.curve.knots().to_vec(),
                _ => Vec::new(),
            }
        };
        let one = |dir: usize, lo: f64, hi: f64, all: [f64; 2], period: Option<f64>| {
            let round = period.is_some_and(|p| hi - lo >= p * (1.0 - 1e-9));
            let [a, b] = match period {
                Some(p) if round => [all[0], all[0] + p],
                // A little beyond the face, so that a point next to its
                // border has its foot inside.
                Some(p) => {
                    let more = (0.02 * (hi - lo)).min(0.4 * (p - (hi - lo)));
                    [lo - more, hi + more]
                }
                None => {
                    let more = 0.02 * (hi - lo);
                    [(lo - more).max(all[0]), (hi + more).min(all[1])]
                }
            };
            let mut out = vec![a];
            out.extend(inner_knots(&knots(dir), period, a, b));
            out.push(b);
            (out, round)
        };
        let (bu, ru) = one(0, lo.x, hi.x, u, u_period);
        let (bv, rv) = one(1, lo.y, hi.y, v, v_period);
        Area {
            breaks: [bu, bv],
            round: [ru, rv],
        }
    }

    /// Points spread over the area, `n` steps each way.
    pub fn inside(&self, n: usize) -> impl Iterator<Item = DVec2> + '_ {
        let at = move |dir: usize, k: usize| {
            let b = &self.breaks[dir];
            b[0] + (b[b.len() - 1] - b[0]) * k as f64 / n as f64
        };
        (0..=n).flat_map(move |i| (0..=n).map(move |j| DVec2::new(at(0, i), at(1, j))))
    }
}

/// The plane the mapped part `area` of `s` lies in, turned as the mapped
/// surface is; `None` when it is not flat.
pub(super) fn plane(s: &Surface, area: &Area, map: &dyn Fn(DVec3) -> DVec3) -> Option<Plane> {
    let points: Vec<DVec3> = area.inside(LOOKS).map(|uv| map(s.eval(uv))).collect();
    let row = LOOKS + 1;
    let origin = points[0];
    let along = |k: usize| (points[k] - origin).try_normalize();
    let (u, v) = (along(row * LOOKS)?, along(LOOKS)?);
    let normal = u.cross(v);
    if normal.length() < 0.1 {
        return None;
    }
    let normal = normal.normalize();
    let flat = |p: &DVec3| (*p - origin).dot(normal).abs() <= FLAT;
    points.iter().all(flat).then(|| Plane {
        origin,
        x: u,
        y: normal.cross(u),
    })
}

/// Nodes over `breaks`, about `n` steps in all, every break one of them.
pub(super) fn nodes(breaks: &[f64], n: usize) -> Vec<f64> {
    let per = n.div_ceil(breaks.len() - 1).max(2);
    let mut out = vec![breaks[0]];
    for w in breaks.windows(2) {
        out.extend((1..=per).map(|k| w[0] + (w[1] - w[0]) * k as f64 / per as f64));
    }
    out
}

/// The cubic through the points at the nodes `at`; around a closed way the
/// last node is the first point again.
pub(super) fn through(
    points: &[DVec3],
    at: &[f64],
    round: bool,
) -> Result<BsplineCurve, DeformError> {
    let made = if round {
        BsplineCurve::interpolate_at(&points[..points.len() - 1], at, 3, true)
    } else {
        BsplineCurve::interpolate_on_nodes(points, at)
    };
    made.map_err(|_| DeformError::NotFitted {
        deviation: f64::NAN,
    })
}

fn middles(at: &[f64], most: usize) -> Vec<f64> {
    let step = ((at.len() - 1) / most).max(1);
    // The spans next to the ends stray most.
    let last = at.len() - 2;
    (0..=last)
        .filter(|k| k % step == 0 || *k <= 1 || *k + 1 >= last)
        .map(|k| 0.5 * (at[k] + at[k + 1]))
        .collect()
}

/// The knots strictly between `a` and `b`, those of a periodic curve or
/// surface also a period or more away from where they are stored: an edge
/// may start anywhere on its curve and run over the end of its domain.
fn inner_knots(knots: &[f64], period: Option<f64>, a: f64, b: f64) -> Vec<f64> {
    let gap = 1e-6 * (b - a);
    let mut all: Vec<f64> = match period {
        Some(p) => (-2..=2)
            .flat_map(|k| knots.iter().map(move |x| x + f64::from(k) * p))
            .collect(),
        None => knots.to_vec(),
    };
    all.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::new();
    for k in all {
        if k > out.last().copied().unwrap_or(a) + gap && k < b - gap {
            out.push(k);
        }
    }
    out
}

/// A closed edge becomes a periodic curve whose period is the edge's range:
/// its curve must run on where it closes, as that of every closed edge does.
pub(super) fn edge(e: &Edge, map: &dyn Fn(DVec3) -> DVec3) -> Result<BsplineCurve, DeformError> {
    let breaks = edge_breaks(e);
    let mut n = FIRST;
    loop {
        let at = nodes(&breaks, n);
        let points: Vec<DVec3> = at.iter().map(|t| map(e.eval(*t))).collect();
        let made = through(&points, &at, e.is_closed())?;
        let off = middles(&at, usize::MAX)
            .iter()
            .map(|t| made.eval(*t).distance(map(e.eval(*t))))
            .fold(0.0, f64::max);
        if off <= FIT {
            return Ok(made);
        }
        if n >= 4 * MOST {
            return Err(DeformError::NotFitted { deviation: off });
        }
        n *= 2;
    }
}

/// The range of an edge with the knots of its curve inside it.
pub(super) fn edge_breaks(e: &Edge) -> Vec<f64> {
    let mut breaks = vec![e.t0];
    let knots = match &e.curve {
        Curve::Bspline(b) => b.knots(),
        Curve::Spline(s) => s.curve.knots(),
        _ => &[],
    };
    breaks.extend(inner_knots(knots, e.curve.period(), e.t0, e.t1));
    breaks.push(e.t1);
    breaks
}

/// The surface through the mapped points at the nodes `us` and `vs`.
pub(super) fn grid(
    f: &dyn Fn(DVec2) -> DVec3,
    us: &[f64],
    vs: &[f64],
    round: [bool; 2],
) -> Result<BsplineSurface, DeformError> {
    let rows = us
        .iter()
        .map(|&u| {
            let row: Vec<DVec3> = vs.iter().map(|&v| f(DVec2::new(u, v))).collect();
            through(&row, vs, round[1])
        })
        .collect::<Result<Vec<_>, _>>()?;
    let count_v = rows[0].points().len();
    let columns = (0..count_v)
        .map(|j| {
            let column: Vec<DVec3> = rows.iter().map(|r| r.points()[j]).collect();
            through(&column, us, round[0])
        })
        .collect::<Result<Vec<_>, _>>()?;
    let count_u = columns[0].points().len();
    let points = (0..count_u)
        .flat_map(|i| columns.iter().map(move |c| c.points()[i]))
        .collect();
    BsplineSurface::new_periodic(
        [columns[0].degree(), rows[0].degree()],
        [columns[0].knots().to_vec(), rows[0].knots().to_vec()],
        [count_u, count_v],
        points,
        None,
        round,
    )
    .map_err(|_| DeformError::NotFitted {
        deviation: f64::NAN,
    })
}

pub(super) fn surface(
    s: &Surface,
    area: &Area,
    map: &dyn Fn(DVec3) -> DVec3,
) -> Result<BsplineSurface, DeformError> {
    let f = |uv: DVec2| map(s.eval(uv));
    let mut n = [FIRST; 2];
    loop {
        let (us, vs) = (nodes(&area.breaks[0], n[0]), nodes(&area.breaks[1], n[1]));
        let made = grid(&f, &us, &vs, area.round)?;
        let stray = |us: &[f64], vs: &[f64]| {
            let mut off: f64 = 0.0;
            for &u in us {
                for &v in vs {
                    let uv = DVec2::new(u, v);
                    off = off.max(made.eval(uv).distance(f(uv)));
                }
            }
            off
        };
        let some = |at: &[f64]| -> Vec<f64> {
            let step = ((at.len() - 1) / 8).max(1);
            at.iter().copied().step_by(step).collect()
        };
        let off = [
            stray(&middles(&us, 48), &some(&vs)),
            stray(&some(&us), &middles(&vs, 48)),
        ];
        // The two add up between the nodes of both.
        let much = [off[0] > 0.5 * FIT, off[1] > 0.5 * FIT];
        if !much[0] && !much[1] {
            return Ok(made);
        }
        for dir in 0..2 {
            if much[dir] {
                if n[dir] >= MOST {
                    return Err(DeformError::NotFitted {
                        deviation: off[0].max(off[1]),
                    });
                }
                n[dir] *= 2;
            }
        }
    }
}
