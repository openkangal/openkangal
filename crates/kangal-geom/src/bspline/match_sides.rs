// SPDX-License-Identifier: AGPL-3.0-or-later
//! Up to four sides of a surface made to meet what lies beside them, solved
//! together (docs/design/match-and-fill.md). The unknown is the change of the
//! control points; every place a side has to meet gives rows of linear wishes,
//! and among all changes that fulfil them the evenest one is taken.
//!
//! How a side leaves its edge may be chosen: `S_u = a Tn + b T_v` is smooth for
//! any `a > 0` and `b`. At a corner of two matched sides they follow from the
//! other side's curve, and their slopes are chosen so that both sides ask for
//! the same twist as nearly as can be.

use super::refine::find_span;
use super::shape::{basis_ders_n, span_mids, Continuity, Deviation, ShapeError, Side};
use super::surf::BsplineSurface;
use glam::{DVec2, DVec3};

/// What a side has to meet at a share `0..=1` of its length: the place, the
/// derivative across it into the surface that is matched, and the second one.
/// Their lengths may be any: they belong to parameters of the target.
pub type Rim<'a> = dyn Fn(f64) -> Option<[DVec3; 3]> + 'a;

/// A side and what it is to meet.
pub struct SideGoal<'a> {
    pub side: Side,
    /// 0 place, 1 tangent plane, 2 bend.
    pub order: usize,
    /// How far the surface goes on the way of the target, times its own.
    pub tension: f64,
    pub rim: &'a Rim<'a>,
    /// Where the target's curve is only so often smooth: put in as knots, so
    /// that a target of the surface's own kind is met exactly.
    pub breaks: Vec<f64>,
    /// The degree of the target's curve.
    pub degree: usize,
}

/// How the rest of the surface behaves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Give {
    /// Rows of control points that may move at a matched side, the edge's own
    /// among them; `None`: all.
    pub depth: Option<usize>,
    /// A side opposite a matched one that is not matched itself keeps its place
    /// and as many derivatives as the matched one has.
    pub keep_opposite: bool,
}

/// The surface, and what is left at every goal, in their order.
#[derive(Clone, Debug)]
pub struct MatchedSides {
    pub surface: BsplineSurface,
    /// `at`: the share of the side.
    pub left: Vec<Continuity>,
}

/// Bends below this compare as they are, 1/mm.
const BEND_FLOOR: f64 = 1e-6;
/// Rounds of finer nets while something is left.
const ROUNDS: usize = 3;
/// Left over is not worth another round: mm, radians, a part of 1.
const GOOD: [f64; 3] = [1e-5, 2e-4, 5e-3];
/// More points in one direction are not made.
const MOST: usize = 40;

/// A direction and an end of it: the parameter that is fixed on `side`.
fn place_of(side: Side) -> (usize, bool) {
    match side {
        Side::UMin => (0, false),
        Side::UMax => (0, true),
        Side::VMin => (1, false),
        Side::VMax => (1, true),
    }
}

/// Differences along a rim.
const H: f64 = 1e-3;

/// A rim's values at `t` and their derivatives along it.
struct Along {
    /// Place, across, second across.
    own: [DVec3; 3],
    first: [DVec3; 3],
    /// Of the place.
    second: DVec3,
}

fn along(rim: &Rim, t: f64) -> Option<Along> {
    let own = rim(t)?;
    // Inside from both sides, at an end from the inside alone.
    let (s, inside) = if t < H {
        (1.0, false)
    } else if t > 1.0 - H {
        (-1.0, false)
    } else {
        (1.0, true)
    };
    if inside {
        let (a, b) = (rim(t - H)?, rim(t + H)?);
        return Some(Along {
            own,
            first: [0, 1, 2].map(|k| (b[k] - a[k]) / (2.0 * H)),
            second: (a[0] + b[0] - 2.0 * own[0]) / (H * H),
        });
    }
    let at = |k: f64| rim(t + s * k * H);
    let (a, b, c) = (at(1.0)?, at(2.0)?, at(3.0)?);
    Some(Along {
        own,
        first: [0, 1, 2]
            .map(|k| (-11.0 * own[k] + 18.0 * a[k] - 9.0 * b[k] + 2.0 * c[k]) * (s / (6.0 * H))),
        second: (2.0 * own[0] - 5.0 * a[0] + 4.0 * b[0] - c[0]) / (H * H),
    })
}

/// `(x, y)` with the least `|x p + y q - d|`.
fn by_two(p: DVec3, q: DVec3, d: DVec3) -> Option<(f64, f64)> {
    let (a, b, c) = (p.dot(p), p.dot(q), q.dot(q));
    let det = a * c - b * b;
    if !(det > 1e-12 * a * c) {
        return None;
    }
    let (r, s) = (p.dot(d), q.dot(d));
    Some(((r * c - s * b) / det, (s * a - r * b) / det))
}

/// A function of the share of a side by its values and slopes at both ends.
#[derive(Clone, Copy, Debug, Default)]
struct Cubic {
    at: [f64; 2],
    slope: [f64; 2],
}

impl Cubic {
    fn straight(at: [f64; 2]) -> Cubic {
        Cubic {
            at,
            slope: [at[1] - at[0]; 2],
        }
    }

    fn eval(&self, t: f64) -> f64 {
        let (u, t2) = (1.0 - t, t * t);
        self.at[0] * u * u * (1.0 + 2.0 * t)
            + self.slope[0] * t * u * u
            + self.at[1] * t2 * (3.0 - 2.0 * t)
            - self.slope[1] * t2 * u
    }
}

/// How a side leaves its edge: `S_u = a Tn + b T_v`,
/// `S_uu = a^2 Tnn + 2 a b Tn_v + b^2 T_vv + e Tn + f T_v`.
#[derive(Clone, Copy, Debug, Default)]
struct Leave {
    a: Cubic,
    b: Cubic,
    e: Cubic,
    f: Cubic,
}

/// The surface over the unit square.
struct Net {
    degree: [usize; 2],
    knots: [Vec<f64>; 2],
    count: [usize; 2],
    points: Vec<DVec3>,
}

impl Net {
    fn of(s: &BsplineSurface) -> Net {
        let dom = s.domain();
        let unit = |d: usize| {
            let [a, b] = dom[d];
            s.knots(d).iter().map(|k| (k - a) / (b - a)).collect()
        };
        Net {
            degree: s.degree(),
            knots: [unit(0), unit(1)],
            count: s.count(),
            points: s.points().to_vec(),
        }
    }

    fn surface(&self) -> Result<BsplineSurface, ShapeError> {
        let (k, p) = (self.knots.clone(), self.points.clone());
        Ok(BsplineSurface::new(self.degree, k, self.count, p, None)?)
    }

    /// First control point and values of the basis along `dir` at `t`, for each
    /// derivative up to the second.
    fn basis(&self, dir: usize, t: f64) -> (usize, Vec<Vec<f64>>) {
        let (p, n, k) = (self.degree[dir], self.count[dir], &self.knots[dir]);
        let span = find_span(k, p, n, t);
        (span - p, basis_ders_n(k, p, span, t, 2))
    }

    fn index(&self, at: [usize; 2]) -> usize {
        at[0] * self.count[1] + at[1]
    }

    /// The control points and factors of the derivative of order `across` into
    /// the surface at the share `t` of `side`, `down` times along it.
    fn row(&self, side: Side, t: f64, across: usize, down: usize) -> Vec<(usize, f64)> {
        let (dir, end) = place_of(side);
        let (i0, bu) = self.basis(dir, f64::from(end));
        let (j0, bv) = self.basis(1 - dir, t);
        let sign = if end && across % 2 == 1 { -1.0 } else { 1.0 };
        let mut out = Vec::new();
        for (r, x) in bu[across].iter().enumerate() {
            for (q, y) in bv[down].iter().enumerate() {
                let mut at = [0; 2];
                (at[dir], at[1 - dir]) = (i0 + r, j0 + q);
                if x * y != 0.0 {
                    out.push((self.index(at), sign * x * y));
                }
            }
        }
        out
    }

    fn value(&self, side: Side, t: f64, across: usize, down: usize) -> DVec3 {
        let row = self.row(side, t, across, down);
        row.iter().map(|&(i, x)| self.points[i] * x).sum()
    }
}

/// `surface` with the sides of `goals` meeting their rims. Untrimmed, without
/// weights, not periodic. What cannot be met is not refused but told in
/// [`MatchedSides::left`]: two sides may ask for different things at their
/// corner.
pub fn match_sides(
    surface: &BsplineSurface,
    goals: &[SideGoal],
    give: Give,
) -> Result<MatchedSides, ShapeError> {
    if surface.weights().is_some() {
        return Err(ShapeError::Rational);
    }
    if surface.periodic().iter().any(|p| *p) {
        return Err(ShapeError::Periodic);
    }
    if goals.is_empty() || goals.iter().any(|g| !(g.tension > 0.0)) {
        return Err(ShapeError::Degenerate);
    }
    if let Some(g) = goals.iter().find(|g| g.order > 2) {
        return Err(ShapeError::BadOrder {
            order: g.order,
            max: 2,
        });
    }
    let dom = surface.domain();
    let mut start = roomy(surface, goals, give)?;
    let mut best: Option<(MatchedSides, f64)> = None;
    for round in 0..ROUNDS {
        let net = Net::of(&start);
        let made = solved(&net, goals, give)?;
        let left = read(&made, goals)?;
        let worst = left.iter().zip(goals).map(|(c, g)| over(c, g.order));
        let worst = worst.fold(0.0, f64::max);
        if best.as_ref().is_none_or(|b| worst < b.1) {
            let surface = with_domain(&made, dom)?;
            best = Some((MatchedSides { surface, left }, worst));
        }
        if worst <= 1.0 || round + 1 == ROUNDS || start.count().iter().any(|n| 2 * n > MOST) {
            break;
        }
        for dir in 0..2 {
            start = finer(&start, dir)?;
        }
    }
    best.map(|b| b.0).ok_or(ShapeError::Degenerate)
}

/// How many times more than good is left.
fn over(c: &Continuity, order: usize) -> f64 {
    let read = [c.gap.value, c.angle.value, c.curvature.value];
    (read.iter().zip(GOOD))
        .take(order + 1)
        .map(|(v, good)| v / good)
        .fold(0.0, f64::max)
}

fn with_domain(net: &Net, dom: [[f64; 2]; 2]) -> Result<BsplineSurface, ShapeError> {
    let back = |d: usize| {
        let [a, b] = dom[d];
        let k = net.knots[d].iter();
        k.map(|k| if *k == 1.0 { b } else { a + (b - a) * k })
            .collect()
    };
    let knots = [back(0), back(1)];
    let points = net.points.clone();
    Ok(BsplineSurface::new(
        net.degree, knots, net.count, points, None,
    )?)
}

fn finer(s: &BsplineSurface, dir: usize) -> Result<BsplineSurface, ShapeError> {
    let mut s = s.clone();
    for m in span_mids(&s.breaks(dir)) {
        s = s.insert_knot(dir, m, 1)?;
    }
    Ok(s)
}

/// The surface with the degree and the rows the goals need.
fn roomy(
    surface: &BsplineSurface,
    goals: &[SideGoal],
    give: Give,
) -> Result<BsplineSurface, ShapeError> {
    let mut s = surface.clone();
    for dir in 0..2 {
        let [a, b] = s.domain()[dir];
        let across: Vec<&SideGoal> = (goals.iter())
            .filter(|g| place_of(g.side).0 == dir)
            .collect();
        let down = goals.iter().filter(|g| place_of(g.side).0 != dir);
        // Across: the derivatives; along: the target's own degree.
        let degree = (across.iter().map(|g| g.order))
            .chain(down.clone().map(|g| g.degree))
            .fold(s.degree()[dir], usize::max)
            .min(s.degree()[dir].max(7));
        s = s.elevate(dir, degree - s.degree()[dir])?;
        for g in down {
            for t in &g.breaks {
                let near = |k: &f64| ((k - a) / (b - a) - t).abs() < 1e-6;
                if *t > 1e-6 && *t < 1.0 - 1e-6 && !s.knots(dir).iter().any(near) {
                    s = s.insert_knot(dir, a + (b - a) * t, 1)?;
                }
            }
        }
        let rows = |g: &&SideGoal| g.order + 1;
        let need = match across.as_slice() {
            [] => 0,
            [one] if give.keep_opposite => 2 * rows(one),
            all => all.iter().map(rows).sum(),
        };
        while s.count()[dir] < need {
            s = finer(&s, dir)?;
        }
    }
    Ok(s)
}

/// How the sides leave their edges, corner by corner.
fn leaves(net: &Net, goals: &[SideGoal]) -> Result<Vec<Leave>, ShapeError> {
    let bad = ShapeError::DegenerateTarget;
    let mut out = vec![Leave::default(); goals.len()];
    let ends: Vec<[Along; 2]> = (goals.iter())
        .map(|g| Some([along(g.rim, 0.0)?, along(g.rim, 1.0)?]))
        .collect::<Option<_>>()
        .ok_or(bad.clone())?;
    // The goal beside `g` at the end `e` of it, and its own end there.
    let beside = |g: usize, e: usize| {
        let (dir, end) = place_of(goals[g].side);
        let next = |h: &SideGoal| place_of(h.side) == (1 - dir, e == 1);
        goals.iter().position(next).map(|h| (h, usize::from(end)))
    };
    // Which way "inwards" goes along a side from its end.
    let inward = |e: usize| if e == 0 { 1.0 } else { -1.0 };
    for (g, goal) in goals.iter().enumerate() {
        let mut at = [[0.0; 2]; 4];
        for e in 0..2 {
            let own = &ends[g][e];
            let across = match beside(g, e) {
                Some((h, k)) => ends[h][k].first[0] * inward(k),
                None => net.value(goal.side, e as f64, 1, 0) * goal.tension,
            };
            let (mut a, mut b) = by_two(own.own[1], own.first[0], across).ok_or(bad.clone())?;
            if beside(g, e).is_none() {
                // A side that turns back or lies along its edge would fold.
                let least = 0.05 * across.length() / own.own[1].length();
                a = a.max(least);
                b = b.clamp(-2.0 * a, 2.0 * a);
            } else if !(a > 0.0) {
                return Err(ShapeError::Degenerate);
            }
            (at[0][e], at[1][e]) = (a, b);
            if goal.order >= 2 {
                let second = match beside(g, e) {
                    Some((h, k)) => ends[h][k].second,
                    None => net.value(goal.side, e as f64, 2, 0) * goal.tension.powi(2),
                };
                let set =
                    own.own[2] * (a * a) + own.first[1] * (2.0 * a * b) + own.second * (b * b);
                let rest = second - set;
                let (e2, f2) = by_two(own.own[1], own.first[0], rest).ok_or(bad.clone())?;
                (at[2][e], at[3][e]) = (e2, f2);
            }
        }
        out[g] = Leave {
            a: Cubic::straight(at[0]),
            b: Cubic::straight(at[1]),
            e: Cubic::straight(at[2]),
            f: Cubic::straight(at[3]),
        };
    }
    // The twist at every corner of two goals, each corner once.
    for g in 0..goals.len() {
        for e in 0..2 {
            let Some((h, k)) = beside(g, e) else { continue };
            if h < g || goals[g].order == 0 || goals[h].order == 0 {
                continue;
            }
            let twist = |x: usize, xe: usize, l: &Leave| {
                let (n, s) = (&ends[x][xe], inward(xe));
                let (a, b) = (l.a.at[xe], l.b.at[xe]);
                let fixed = n.first[1] * a + n.second * b;
                let own = n.own[1] * l.a.slope[xe] + n.first[0] * l.b.slope[xe];
                // Along the inward way of the side.
                ((fixed + own) * s, [n.own[1] * s, n.first[0] * s])
            };
            let (one, [p, q]) = twist(g, e, &out[g]);
            let (two, [r, t]) = twist(h, k, &out[h]);
            // x p + y q - z r - w t = two - one, the least such change: with
            // M the 3 x 4 matrix, M^T (M M^T)^-1 of the right side.
            let cols = [p, q, -r, -t];
            // Sizes differ by the parameters: each counts by its own.
            let size = cols.map(|c| c.length().max(1e-300));
            let unit: Vec<DVec3> = (cols.iter().zip(size)).map(|(c, l)| *c / l).collect();
            let mut m = glam::DMat3::ZERO;
            for u in &unit {
                m += glam::DMat3::from_cols(*u * u.x, *u * u.y, *u * u.z);
            }
            // In the tangent plane there are four for two; square to it none.
            m += glam::DMat3::from_diagonal(DVec3::splat(1e-9));
            let y = m.inverse() * (two - one);
            if !y.is_finite() {
                continue;
            }
            let by = |c: usize| unit[c].dot(y) / size[c];
            out[g].a.slope[e] += by(0);
            out[g].b.slope[e] += by(1);
            out[h].a.slope[k] += by(2);
            out[h].b.slope[k] += by(3);
        }
    }
    // A side that would fold between its corners is drawn straight.
    for l in &mut out {
        if (0..=16).any(|k| l.a.eval(k as f64 / 16.0) <= 0.05 * l.a.at[0].min(l.a.at[1])) {
            l.a = Cubic::straight(l.a.at);
        }
    }
    Ok(out)
}

/// One wish: factors of control points and the change they have to give.
struct Wish {
    row: Vec<(usize, f64)>,
    want: DVec3,
}

fn wishes(net: &Net, goals: &[SideGoal]) -> Result<Vec<Wish>, ShapeError> {
    let leaves = leaves(net, goals)?;
    let mut out = Vec::new();
    for (g, l) in goals.iter().zip(&leaves) {
        let (dir, _) = place_of(g.side);
        let (p, n) = (net.degree[1 - dir], net.count[1 - dir]);
        let k = &net.knots[1 - dir];
        // As many places as control points, and one between each two.
        let own: Vec<f64> = (0..n)
            .map(|i| k[i + 1..=i + p].iter().sum::<f64>() / p as f64)
            .collect();
        let mut ts = own.clone();
        ts.extend(own.windows(2).map(|w| 0.5 * (w[0] + w[1])));
        let cornered = |e: usize| {
            let next = |h: &SideGoal| place_of(h.side) == (1 - dir, e == 1);
            goals.iter().any(next)
        };
        for t in ts {
            let r = along(g.rim, t).ok_or(ShapeError::DegenerateTarget)?;
            let (a, b) = (l.a.eval(t), l.b.eval(t));
            let place = r.own[0];
            let first = r.own[1] * a + r.first[0] * b;
            let second = r.own[2] * (a * a)
                + r.first[1] * (2.0 * a * b)
                + r.second * (b * b)
                + r.own[1] * l.e.eval(t)
                + r.first[0] * l.f.eval(t);
            // Beside a corner the other side has its say as well.
            let mut near = 1.0_f64;
            for e in 0..2 {
                if cornered(e) {
                    near = near.min((t - e as f64).abs() / 0.05);
                }
            }
            for (d, value) in [place, first, second].into_iter().enumerate() {
                if d > g.order {
                    break;
                }
                let row = net.row(g.side, t, d, 0);
                let size = row.iter().map(|r| r.1 * r.1).sum::<f64>().sqrt();
                // Places come first where not all can be had.
                let weight = if d == 0 { 30.0 } else { near.max(1e-3) } / size.max(1e-300);
                let now: DVec3 = row.iter().map(|&(i, x)| net.points[i] * x).sum();
                out.push(Wish {
                    row: row.iter().map(|&(i, x)| (i, x * weight)).collect(),
                    want: (value - now) * weight,
                });
            }
        }
    }
    Ok(out)
}

/// Which control points may move, and how much a move counts.
fn freedom(net: &Net, goals: &[SideGoal], give: Give) -> Vec<Option<f64>> {
    let mut out = vec![Some(1.0); net.points.len()];
    let count = net.count;
    for i in 0..count[0] {
        for j in 0..count[1] {
            let from = |side: Side| {
                let (dir, end) = place_of(side);
                let at = [i, j][dir];
                if end {
                    count[dir] - 1 - at
                } else {
                    at
                }
            };
            let slot = &mut out[i * count[1] + j];
            if let Some(depth) = give.depth {
                // Within reach of one side is enough.
                let share = (goals.iter())
                    .map(|g| from(g.side) as f64 / depth.max(g.order + 1) as f64)
                    .fold(f64::MAX, f64::min);
                *slot = (share < 1.0).then(|| (1.0 / (1.0 - share)).powi(2));
            }
            if give.keep_opposite {
                for g in goals {
                    let (dir, end) = place_of(g.side);
                    let there = |h: &SideGoal| place_of(h.side) == (dir, !end);
                    if !goals.iter().any(there) && count[dir] - 1 - from(g.side) <= g.order {
                        *slot = None;
                    }
                }
            }
        }
    }
    out
}

/// The net moved so that it fulfils the wishes.
fn solved(net: &Net, goals: &[SideGoal], give: Give) -> Result<Net, ShapeError> {
    let wishes = wishes(net, goals)?;
    let free = freedom(net, goals, give);
    let mut number = vec![usize::MAX; free.len()];
    let mut moving = Vec::new();
    for (i, f) in free.iter().enumerate() {
        if f.is_some() {
            number[i] = moving.len();
            moving.push(i);
        }
    }
    let n = moving.len();
    // Even change: differences of the moves of neighbours count, second ones
    // fully, first ones a little.
    let mut q = vec![0.0; n * n];
    let mut add = |terms: &[([usize; 2], f64)], weight: f64| {
        let own: Vec<(usize, f64)> = (terms.iter())
            .map(|(at, x)| (net.index(*at), *x))
            .filter(|(i, _)| free[*i].is_some())
            .map(|(i, x)| (number[i], x * free[i].unwrap_or(1.0).sqrt()))
            .collect();
        for &(a, x) in &own {
            for &(b, y) in &own {
                q[a * n + b] += weight * x * y;
            }
        }
    };
    let [nu, nv] = net.count;
    for i in 0..nu {
        for j in 0..nv {
            add(&[([i, j], 1.0)], 1e-9);
            for dir in 0..2 {
                let on = |k: usize| if dir == 0 { [i + k, j] } else { [i, j + k] };
                let room = [nu - i, nv - j][dir];
                if room > 1 {
                    add(&[(on(0), 1.0), (on(1), -1.0)], 1e-3);
                }
                if room > 2 {
                    add(&[(on(0), 1.0), (on(1), -2.0), (on(2), 1.0)], 1.0);
                }
            }
        }
    }
    let trace: f64 = (0..n).map(|i| q[i * n + i]).sum();
    let mut c: Vec<Vec<(usize, f64)>> = Vec::with_capacity(wishes.len());
    for w in &wishes {
        let row = w.row.iter().filter(|(i, _)| free[*i].is_some());
        c.push(row.map(|&(i, x)| (number[i], x)).collect());
    }
    let met: f64 = c.iter().flatten().map(|r| r.1 * r.1).sum();
    if !(met > 0.0) {
        return Err(ShapeError::Degenerate);
    }
    let s = 1e7 * trace / met;
    for row in &c {
        for &(a, x) in row {
            for &(b, y) in row {
                q[a * n + b] += s * x * y;
            }
        }
    }
    let l = lower(q, n).ok_or(ShapeError::Degenerate)?;
    // A wish that stays unmet pulls harder in the next pass: what can be met
    // together is met to rounding, the rest as nearly as can be.
    let mut pull = vec![DVec3::ZERO; c.len()];
    let mut change = vec![DVec3::ZERO; n];
    for _ in 0..40 {
        let mut right = vec![DVec3::ZERO; n];
        for ((row, w), p) in c.iter().zip(&wishes).zip(&pull) {
            for &(a, x) in row {
                right[a] += (w.want + *p) * (s * x);
            }
        }
        let next = backed(&l, n, right);
        let step = (next.iter().zip(&change)).fold(0.0_f64, |m, (a, b)| m.max(a.distance(*b)));
        change = next;
        for ((row, w), p) in c.iter().zip(&wishes).zip(&mut pull) {
            let got: DVec3 = row.iter().map(|&(a, x)| change[a] * x).sum();
            *p += w.want - got;
        }
        if step <= 1e-12 {
            break;
        }
    }
    let mut points = net.points.clone();
    for (k, i) in moving.iter().enumerate() {
        points[*i] += change[k];
    }
    if points.iter().any(|p| !p.is_finite()) {
        return Err(ShapeError::NotFinite);
    }
    Ok(Net {
        degree: net.degree,
        knots: net.knots.clone(),
        count: net.count,
        points,
    })
}

/// The lower triangle L with `L L^T = m` (n by n, row by row).
fn lower(mut m: Vec<f64>, n: usize) -> Option<Vec<f64>> {
    for j in 0..n {
        for k in 0..j {
            let x = m[j * n + k];
            m[j * n + j] -= x * x;
        }
        let d = m[j * n + j];
        if !(d > 0.0) || !d.is_finite() {
            return None;
        }
        let d = d.sqrt();
        m[j * n + j] = d;
        for i in j + 1..n {
            let (head, tail) = m.split_at_mut(i * n);
            let dot: f64 = (tail[..j].iter().zip(&head[j * n..j * n + j]))
                .map(|(a, b)| a * b)
                .sum();
            tail[j] = (tail[j] - dot) / d;
        }
    }
    Some(m)
}

fn backed(l: &[f64], n: usize, mut b: Vec<DVec3>) -> Vec<DVec3> {
    for i in 0..n {
        let mut v = b[i];
        for k in 0..i {
            v -= b[k] * l[i * n + k];
        }
        b[i] = v / l[i * n + i];
    }
    for i in (0..n).rev() {
        let mut v = b[i];
        for k in i + 1..n {
            v -= b[k] * l[k * n + i];
        }
        b[i] = v / l[i * n + i];
    }
    b
}

/// What is left between the net and the rims.
fn read(net: &Net, goals: &[SideGoal]) -> Result<Vec<Continuity>, ShapeError> {
    let s = net.surface()?;
    let one = |g: &SideGoal| -> Result<Continuity, ShapeError> {
        let mut out = Continuity::default();
        let (dir, end) = place_of(g.side);
        for k in 0..=48 {
            let t = k as f64 / 48.0;
            let mut uv = DVec2::splat(t);
            uv[dir] = f64::from(end);
            let r = along(g.rim, t).ok_or(ShapeError::DegenerateTarget)?;
            let d = s.ders2(uv);
            let n = d[1].cross(d[2]).normalize_or_zero();
            let across = r.own[1];
            let m = across.cross(r.first[0]).normalize_or_zero();
            if n == DVec3::ZERO || m == DVec3::ZERO {
                return Err(ShapeError::UndefinedNormal { at: t });
            }
            let bump = |to: &mut Deviation, value: f64| {
                if value > to.value {
                    *to = Deviation { value, at: t };
                }
            };
            bump(&mut out.gap, d[0].distance(r.own[0]));
            let angle = n.cross(m).length().atan2(n.dot(m).abs());
            bump(&mut out.angle, angle);
            // The bend of both square to the edge.
            let m = if n.dot(m) < 0.0 { -m } else { m };
            let square = m.cross(r.first[0]).normalize_or_zero();
            let (Some((x, y)), Some((p, q))) = (
                by_two(d[1], d[2], square),
                by_two(across, r.first[0], square),
            ) else {
                return Err(ShapeError::UndefinedNormal { at: t });
            };
            let own = d[3] * (x * x) + d[4] * (2.0 * x * y) + d[5] * (y * y);
            let its = r.own[2] * (p * p) + r.first[1] * (2.0 * p * q) + r.second * (q * q);
            let (a, b) = (own.dot(n), its.dot(m));
            let scale = a.abs().max(b.abs()).max(BEND_FLOOR);
            bump(&mut out.curvature, (a - b).abs() / scale);
        }
        Ok(out)
    };
    goals.iter().map(one).collect()
}

#[cfg(test)]
#[path = "match_sides_tests.rs"]
mod tests;
