// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a weld runs (docs/design/analysis-bodies.md, "Welds and connectors
//! in the window"): along the edges of one side that lie on the other, or
//! along the edges given. A fillet needs the faces of its corner, which are
//! not the ones that touch: they are found across the edge.

use crate::analysis::WeldForm;
use glam::DVec3;
use kangal_analysis::structure::WeldShape;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::{ray_triangle, Mesh, Ray};
use kangal_kernel::triangle::closest_on_triangle;

/// An edge lies on a face up to this distance, mm; the triangles of a round
/// face stand off further.
const ON: f64 = 0.05;
const ON_TRIANGLES: f64 = 0.5;
/// Lines whose ends are this near go on in each other.
const MEETS: f64 = 0.01;
/// A curved edge is followed in so many steps, and a straight one looked at.
const STEPS: usize = 32;
/// Beyond it two faces lie on each other or go on in each other: no corner.
const FLAT: f64 = 0.95;

/// The body of one side with the faces chosen on it.
#[derive(Clone)]
pub struct SideOf<'a> {
    pub solid: &'a Solid,
    pub mesh: &'a Mesh,
    pub faces: Vec<usize>,
}

/// One weld for the engine: the faces it holds on to, and its shape.
#[derive(Clone, Debug)]
pub struct Line {
    pub ends: [Vec<usize>; 2],
    pub shape: WeldShape,
}

/// An edge of one side, as points.
#[derive(Clone)]
struct Run {
    side: usize,
    edge: usize,
    /// The faces that make the corner of a fillet there, or the ones given.
    ends: [Vec<usize>; 2],
    path: Vec<DVec3>,
}

impl SideOf<'_> {
    /// How far `p` is from the triangles of `faces`, and its nearest face.
    pub fn nearest(&self, faces: &[usize], p: DVec3) -> Option<(f64, usize)> {
        let own = self.mesh.tris.iter();
        let own = own.filter(|t| faces.contains(&(t.face as usize)));
        let all = own.map(|t| (closest_on_triangle(p, t.p).distance(p), t.face as usize));
        all.min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Does `p` lie on one of `faces`?
    fn has(&self, faces: &[usize], p: DVec3) -> bool {
        self.nearest(faces, p).is_some_and(|(off, face)| {
            let surface = &self.solid.faces[face].surface;
            off < ON_TRIANGLES && surface.eval(surface.project(p)).distance(p) < ON
        })
    }

    fn normal(&self, face: usize, p: DVec3) -> DVec3 {
        let face = &self.solid.faces[face];
        face.normal(face.surface.project(p))
    }

    /// The normal of the nearest of `faces` at `p`.
    pub fn normal_at(&self, faces: &[usize], p: DVec3) -> DVec3 {
        let nearest = self.nearest(faces, p);
        nearest.map_or(DVec3::ZERO, |(_, face)| self.normal(face, p))
    }

    /// The two faces that meet in `edge`.
    fn beside(&self, edge: usize) -> Vec<usize> {
        let uses = |f: &kangal_kernel::brep::Face| f.loops.iter().flatten().any(|c| c.edge == edge);
        let all = self.solid.faces.iter().enumerate();
        all.filter(|(_, f)| uses(f)).map(|(i, _)| i).collect()
    }

    /// The edges of the faces of this side, each once.
    fn edges(&self) -> Vec<usize> {
        let faces = self.faces.iter().map(|f| &self.solid.faces[*f]);
        let uses = faces.flat_map(|f| f.loops.iter().flatten());
        let mut all: Vec<usize> = uses.map(|c| c.edge).collect();
        all.retain(|e| !self.solid.edges[*e].seam);
        all.sort_unstable();
        all.dedup();
        all
    }

    /// `edge` as points one after the other.
    pub fn points(&self, edge: usize) -> Vec<DVec3> {
        let e = &self.solid.edges[edge];
        let at = |i: usize| e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / STEPS as f64);
        (0..=STEPS).map(at).collect()
    }

    /// Along the face of this side that has `edge`, away from it at `p`.
    fn inward(&self, edge: usize, p: DVec3, along: DVec3) -> Option<DVec3> {
        let face = (self.faces.iter()).find(|f| self.beside(edge).contains(f))?;
        let across = self.normal(*face, p).cross(along).normalize_or_zero();
        let near = self.nearest(&[*face], p + across)?.0;
        let far = self.nearest(&[*face], p - across)?.0;
        Some(if near <= far { across } else { -across })
    }

    /// How thick the body is at `p` on `face`.
    pub fn thickness(&self, face: usize, p: DVec3) -> Option<f64> {
        let into = -self.normal(face, p);
        // From just inside, so that the face itself is not hit.
        let ray = Ray {
            origin: p + ON * into,
            dir: into,
        };
        let hits = self.mesh.tris.iter().filter_map(|t| ray_triangle(&ray, t));
        let nearest = hits.filter(|d| *d > ON).min_by(f64::total_cmp)?;
        Some(nearest + ON)
    }
}

/// The longest part of `path` for which `on` holds, up to where it ends.
fn longest_run(path: &[DVec3], on: impl Fn(DVec3) -> bool) -> Vec<DVec3> {
    let mut best = 0..0;
    let mut start = 0;
    for (i, p) in path.iter().enumerate() {
        if !on(*p) {
            start = i + 1;
        } else if i + 1 - start > best.len() {
            best = start..i + 1;
        }
    }
    if best.is_empty() {
        return Vec::new();
    }
    let border = |mut good: DVec3, mut bad: DVec3| {
        for _ in 0..30 {
            let middle = 0.5 * (good + bad);
            match on(middle) {
                true => good = middle,
                false => bad = middle,
            }
        }
        good
    };
    let mut out = path[best.clone()].to_vec();
    if best.start > 0 {
        out.insert(0, border(path[best.start], path[best.start - 1]));
    }
    if let Some(bad) = path.get(best.end) {
        out.push(border(path[best.end - 1], *bad));
    }
    out
}

fn length(path: &[DVec3]) -> f64 {
    path.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// A straight path needs its ends only.
fn thinned(path: Vec<DVec3>) -> Vec<DVec3> {
    let (Some(first), Some(last)) = (path.first(), path.last()) else {
        return path;
    };
    let straight = length(&path) - first.distance(*last) < 1e-9 * length(&path).max(1.0);
    match straight {
        true => vec![*first, *last],
        false => path,
    }
}

/// The edges of both sides that lie on the other side, each place once.
fn found(sides: &[SideOf; 2]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for (side, own) in sides.iter().enumerate() {
        let other = &sides[1 - side];
        for edge in own.edges() {
            let path = longest_run(&own.points(edge), |p| other.has(&other.faces, p));
            if length(&path) < MEETS {
                continue;
            }
            let middle = path[path.len() / 2];
            let near = |q: &Run| {
                let steps = q.path.windows(2);
                let off = steps.map(|w| away_from(middle, [w[0], w[1]]));
                off.fold(f64::INFINITY, f64::min) < MEETS.max(ON)
            };
            if !out.iter().any(near) {
                out.push(run(sides, side, edge, path));
            }
        }
    }
    out
}

/// How far `p` is from the line between two points.
fn away_from(p: DVec3, [a, b]: [DVec3; 2]) -> f64 {
    let step = b - a;
    let part = (p - a).dot(step) / step.length_squared().max(f64::MIN_POSITIVE);
    (a + part.clamp(0.0, 1.0) * step).distance(p)
}

fn run(sides: &[SideOf; 2], side: usize, edge: usize, path: Vec<DVec3>) -> Run {
    let ends = [0, 1].map(|i| sides[i].faces.clone());
    Run {
        side,
        edge,
        ends,
        path,
    }
}

/// The faces that make a corner along `run`, and the direction out of it;
/// `None`: there is no corner.
fn corner(sides: &[SideOf; 2], run: &Run, leg: f64, given: bool) -> Option<[Vec<usize>; 2]> {
    let (own, other) = (&sides[run.side], &sides[1 - run.side]);
    let p = run.path[run.path.len() / 2];
    let base = other.normal_at(&other.faces, p);
    // Of the two faces along the edge the one that stands up from the base.
    let beside = own.beside(run.edge).into_iter();
    let upright = beside.min_by(|a, b| {
        let flat = |f: usize| own.normal(f, p).dot(base).abs();
        flat(*a).total_cmp(&flat(*b))
    })?;
    let out = own.normal(upright, p);
    if out.dot(base).abs() > FLAT {
        return None;
    }
    // The base goes on under the leg of the weld.
    let foot = p + 0.5 * leg * out.reject_from(base).normalize_or_zero();
    if !given && !other.has(&other.faces, foot) {
        return None;
    }
    let mut ends = [vec![upright], vec![upright]];
    ends[1 - run.side].clone_from(&other.faces);
    Some(ends)
}

/// Puts runs that go on in each other into one.
fn chained(mut runs: Vec<Run>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    while let Some(mut now) = runs.pop() {
        loop {
            let (first, last) = (now.path[0], now.path[now.path.len() - 1]);
            if first.distance(last) < MEETS && now.path.len() > 2 {
                break;
            }
            let ends = |r: &Run| [r.path[0], r.path[r.path.len() - 1]];
            let next = runs.iter().position(|r| {
                let touch = |p: DVec3| ends(r).iter().any(|e| e.distance(p) < MEETS);
                r.side == now.side && (touch(first) || touch(last))
            });
            let Some(next) = next.map(|i| runs.swap_remove(i)) else {
                break;
            };
            join(&mut now, next);
        }
        out.push(now);
    }
    out
}

/// `next` touches an end of `now`: it goes on there.
fn join(now: &mut Run, mut next: Run) {
    let last = now.path[now.path.len() - 1];
    let touches = |p: DVec3, r: &Run| {
        r.path[0].distance(p) < MEETS || r.path[r.path.len() - 1].distance(p) < MEETS
    };
    if !touches(last, &next) {
        now.path.reverse();
    }
    let last = now.path[now.path.len() - 1];
    if next.path[0].distance(last) >= MEETS {
        next.path.reverse();
    }
    now.path.extend(next.path.drain(1..));
    for (own, more) in now.ends.iter_mut().zip(next.ends) {
        own.extend(more);
        own.sort_unstable();
        own.dedup();
    }
}

/// The welds of this `form` between two sides. `given`: the edges chosen,
/// each with the side it is on; none: they are found. The reason is in words
/// that follow the name of the weld.
pub fn welds(
    form: WeldForm,
    sides: &[SideOf; 2],
    given: &[(usize, usize)],
) -> Result<Vec<Line>, &'static str> {
    let runs = || match given {
        [] => found(sides),
        given => (given.iter())
            .map(|&(side, edge)| run(sides, side, edge, sides[side].points(edge)))
            .collect(),
    };
    match form {
        WeldForm::Fillet { throat } => {
            let leg = std::f64::consts::SQRT_2 * throat;
            let with_corner = runs().into_iter().filter_map(|mut r| {
                r.ends = corner(sides, &r, leg, !given.is_empty())?;
                r.path = thinned(std::mem::take(&mut r.path));
                Some(r)
            });
            let lines = chained(with_corner.collect());
            if lines.is_empty() {
                return Err("no edge of one side stands in a corner on the other; choose the edges it runs along");
            }
            let of = |r: Run| Line {
                ends: r.ends,
                shape: WeldShape::Fillet {
                    path: r.path,
                    throat,
                },
            };
            Ok(lines.into_iter().map(of).collect())
        }
        WeldForm::Butt { throat } => butt(sides, throat).map(|line| vec![line]),
        WeldForm::Spots {
            diameter,
            pitch,
            inset,
        } => {
            let mut runs = runs();
            if given.is_empty() {
                // One row along the longest edge, not one all round.
                let longest = |a: &Run, b: &Run| length(&a.path).total_cmp(&length(&b.path));
                runs = runs.into_iter().max_by(longest).into_iter().collect();
            }
            let places = runs.iter().flat_map(|r| row(sides, r, pitch, inset));
            let places: Vec<DVec3> = places.collect();
            let Some(first) = places.first() else {
                return Err("no spot falls on both sheets; choose the edges to go along or make the distance from the edge smaller");
            };
            let diameter = diameter.or_else(|| {
                let thin = sheets(sides, *first)?[0];
                Some(kangal_analysis::fastening::weld::Spot::usual(thin).diameter)
            });
            let diameter = diameter.ok_or("the thickness of its sheets cannot be measured")?;
            Ok(vec![Line {
                ends: [sides[0].faces.clone(), sides[1].faces.clone()],
                shape: WeldShape::Spots { places, diameter },
            }])
        }
    }
}

/// The thickness of the thinner and of the thicker sheet at `p`.
pub fn sheets(sides: &[SideOf; 2], p: DVec3) -> Option<[f64; 2]> {
    let of = |s: &SideOf| s.thickness(s.nearest(&s.faces, p)?.1, p);
    let [a, b] = [of(&sides[0])?, of(&sides[1])?];
    Some([a.min(b), a.max(b)])
}

/// Spots every `pitch` along `run`, `inset` beside it, where both sides are;
/// what is left over is shared by both ends.
fn row(sides: &[SideOf; 2], run: &Run, pitch: f64, inset: f64) -> Vec<DVec3> {
    let whole = length(&run.path);
    let room = whole - 2.0 * inset;
    if room < 0.0 {
        return Vec::new();
    }
    // Rounding must not take the last spot of an even row.
    let gaps = (room / pitch + 1e-9).floor();
    let start = 0.5 * (whole - gaps * pitch);
    let at = |i: usize| {
        let mut left = start + i as f64 * pitch;
        for w in run.path.windows(2) {
            let step = w[0].distance(w[1]);
            if left <= step + 1e-9 && step > 0.0 {
                let along = (w[1] - w[0]) / step;
                let p = w[0] + left * along;
                let own = &sides[run.side];
                return Some(p + inset * own.inward(run.edge, p, along)?);
            }
            left -= step;
        }
        None
    };
    let all = (0..=gaps as usize).filter_map(at);
    all.filter(|p| sides.iter().all(|s| s.has(&s.faces, *p)))
        .collect()
}

/// A butt weld: along the middle between the two long edges of the end of
/// the first plate.
fn butt(sides: &[SideOf; 2], throat: Option<f64>) -> Result<Line, &'static str> {
    const NO_END: &str = "the end of the first plate needs two long edges";
    let own = &sides[0];
    let mut edges: Vec<(f64, Vec<DVec3>)> = (own.edges().into_iter())
        .map(|e| {
            let path = own.points(e);
            (length(&path), path)
        })
        .collect();
    edges.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (_, first) = edges.first().ok_or(NO_END)?;
    // The longest one opposite, not one that goes on at its end.
    let ends = |path: &[DVec3]| [path[0], path[path.len() - 1]];
    let apart = |path: &[DVec3]| {
        let own = ends(first);
        ends(path)
            .iter()
            .all(|p| own.iter().all(|q| p.distance(*q) >= MEETS))
    };
    let opposite = edges.iter().skip(1).find(|e| apart(&e.1));
    let (_, second) = opposite.ok_or(NO_END)?;
    let (mut path, mut out) = (Vec::new(), Vec::new());
    let mut thick: f64 = 0.0;
    for p in first {
        let steps = second.windows(2).map(|w| {
            let step = w[1] - w[0];
            let part = (*p - w[0]).dot(step) / step.length_squared().max(f64::MIN_POSITIVE);
            w[0] + part.clamp(0.0, 1.0) * step
        });
        let across = steps.min_by(|a, b| a.distance(*p).total_cmp(&b.distance(*p)));
        let across = across.ok_or(NO_END)?;
        let away = (*p - across).try_normalize().ok_or(NO_END)?;
        thick = thick.max(p.distance(across));
        path.push(0.5 * (*p + across));
        out.push(away);
    }
    let whole = length(&path);
    if whole < 0.99 * thick {
        return Err(NO_END);
    }
    if thinned(path.clone()).len() == 2 {
        (path, out) = (thinned(path), vec![out[0], out[out.len() - 1]]);
    }
    Ok(Line {
        ends: [sides[0].faces.clone(), sides[1].faces.clone()],
        shape: WeldShape::Butt {
            path,
            throat: throat.unwrap_or(thick),
            out,
        },
    })
}

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;
