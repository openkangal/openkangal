// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces of a sheet that unrolls: planes where it is flat, cones and
//! ruled faces where it bends, or flat pieces only.

use super::course::{Pair, Rung};
use super::{UnrolledSheet, TURN};
use crate::brep::{CoEdge, EdgeId, Solid, VertexId};
use crate::bspline::{BsplineCurve, BsplineSurface};
use crate::check::check_sheet;
use crate::curve::{Curve, Line};
use crate::geom::Plane;
use crate::gsd_surface::SurfError;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::sync::Arc;

/// How near the borders are followed (mm).
const FIT: f64 = 0.1 * tol::LINEAR;
/// Nodes along a run to begin with, and the most.
const FIRST: usize = 8;
const MOST: usize = 1024;
/// Nearer than this to a plane a run is flat (mm).
const FLAT: f64 = 1e-8;

type Ends = (DVec3, DVec3);

/// Faces side by side, each between two lines.
struct Row {
    solid: Solid,
    faces: Vec<usize>,
    /// The line reached: its ends and its edge.
    a: VertexId,
    b: VertexId,
    line: EdgeId,
    first: (VertexId, VertexId, EdgeId),
    closed: bool,
}

/// A border of a face from one line to the next.
enum Border {
    /// It stands still: a corner of the face.
    Point,
    Runs(Curve, [f64; 2]),
}

impl Row {
    fn new((a, b): Ends, closed: bool) -> Result<Row, SurfError> {
        let mut solid = Solid::default();
        let (va, vb) = (solid.add_vertex(a), solid.add_vertex(b));
        let line = ruling(&mut solid, va, vb)?;
        Ok(Row {
            solid,
            faces: Vec::new(),
            a: va,
            b: vb,
            line,
            first: (va, vb, line),
            closed,
        })
    }

    /// The face from the line reached to the one between `to`.
    fn put(
        &mut self,
        surface: Surface,
        borders: [Border; 2],
        to: Ends,
        last: bool,
    ) -> Result<(), SurfError> {
        let back = last && self.closed;
        let (a0, b0, line0) = (self.a, self.b, self.line);
        let (first_a, first_b, first_line) = self.first;
        let still = borders.each_ref().map(|b| matches!(b, Border::Point));
        // Round a corner the start of a ring is reached before its last face.
        let closed = self.closed;
        let end = |s: &mut Solid, still: bool, own: VertexId, first: VertexId, p: DVec3| {
            if still {
                own
            } else if back || (closed && s.vertices[first].distance(p) <= tol::LINEAR) {
                first
            } else {
                s.add_vertex(p)
            }
        };
        let a1 = end(&mut self.solid, still[0], a0, first_a, to.0);
        let b1 = end(&mut self.solid, still[1], b0, first_b, to.1);
        let line1 = if back && a1 == first_a && b1 == first_b {
            first_line
        } else {
            ruling(&mut self.solid, a1, b1)?
        };
        let [on_a, on_b] = borders;
        let mut run = Vec::with_capacity(4);
        if let Border::Runs(c, range) = on_a {
            run.push(CoEdge::fwd(self.solid.add_edge(c, range, a0, a1, false)));
        }
        run.push(CoEdge::fwd(line1));
        if let Border::Runs(c, range) = on_b {
            run.push(CoEdge::rev(self.solid.add_edge(c, range, b0, b1, false)));
        }
        run.push(CoEdge::rev(line0));
        self.faces
            .push(self.solid.add_face(surface, false, vec![run]));
        (self.a, self.b, self.line) = (a1, b1, line1);
        Ok(())
    }

    fn done(mut self) -> Result<Solid, SurfError> {
        self.solid.add_lump(self.faces);
        let sheet = self.solid.into_sheet();
        check_sheet(&sheet).map_err(|_| SurfError::Degenerate)?;
        Ok(sheet)
    }
}

fn ruling(s: &mut Solid, a: VertexId, b: VertexId) -> Result<EdgeId, SurfError> {
    let (p, q) = (s.vertices[a], s.vertices[b]);
    let long = p.distance(q);
    if long <= tol::LINEAR {
        // The borders touch.
        return Err(SurfError::Degenerate);
    }
    let line = Curve::Line(Line::through(p, q));
    Ok(s.add_edge(line, [0.0, long], a, b, false))
}

fn straight(from: DVec3, to: DVec3) -> Border {
    let long = from.distance(to);
    if long <= tol::LINEAR {
        Border::Point
    } else {
        Border::Runs(Curve::Line(Line::through(from, to)), [0.0, long])
    }
}

impl Pair<'_> {
    fn ends(&self, r: &Rung) -> Ends {
        (self.a.at(r.s).0, self.b.at(r.t).0)
    }

    /// The rung of a run at `w`.
    fn on(&self, run: &[Rung], w: f64) -> Result<Rung, SurfError> {
        let last = run.len() - 1;
        if w <= run[0].w() {
            return Ok(run[0]);
        }
        if w >= run[last].w() {
            return Ok(run[last]);
        }
        let k = run.partition_point(|r| r.w() <= w).clamp(1, last);
        self.between(&run[k - 1], &run[k], w)
            .ok_or(SurfError::NoRulings)
    }
}

/// The plane the lines lie in, looking the way a face between them does whose
/// first parameter follows the borders.
fn plane_of(ends: &[Ends]) -> Option<Plane> {
    let first = ends[0];
    let line = (first.1 - first.0).try_normalize()?;
    let middle = |e: &Ends| 0.5 * (e.0 + e.1);
    let n = (ends.windows(2))
        .map(|w| (middle(&w[1]) - middle(&w[0])).cross(w[0].1 - w[0].0))
        .sum::<DVec3>()
        .reject_from_normalized(line)
        .try_normalize()?;
    let off = |p: DVec3| (p - first.0).dot(n).abs();
    (ends.iter())
        .all(|e| off(e.0) <= FLAT && off(e.1) <= FLAT)
        .then(|| Plane {
            origin: first.0,
            x: line.cross(n),
            y: line,
        })
}

/// Is every place on the line between the first and the last?
fn is_straight(places: &[DVec3]) -> bool {
    let (a, b) = (places[0], places[places.len() - 1]);
    let Some(d) = (b - a).try_normalize() else {
        return places.iter().all(|p| p.distance(a) <= FLAT);
    };
    places
        .iter()
        .all(|p| (*p - a).reject_from_normalized(d).length() <= FLAT)
}

fn stands(places: &[DVec3]) -> bool {
    places.iter().all(|p| p.distance(places[0]) <= FLAT)
}

/// The smooth sheet over `runs`.
pub(super) fn smooth(pair: &Pair, runs: &[Vec<Rung>]) -> Result<UnrolledSheet, SurfError> {
    let mut parts: Vec<Vec<Rung>> = Vec::new();
    for run in runs {
        // A run that does not move anything: two corners turning together.
        let ends: Vec<Ends> = run.iter().map(|r| pair.ends(r)).collect();
        let (a, b): (Vec<DVec3>, Vec<DVec3>) = ends.into_iter().unzip();
        if !(stands(&a) && stands(&b)) {
            parts.push(run.clone());
        }
    }
    if pair.a.closed && parts.len() == 1 {
        // No face meets itself.
        let run = parts.remove(0);
        let mid = run.len() / 2;
        parts = vec![run[..=mid].to_vec(), run[mid..].to_vec()];
    }
    let first = parts.first().ok_or(SurfError::NoRulings)?;
    let mut row = Row::new(pair.ends(&first[0]), pair.a.closed)?;
    let mut turn: f64 = 0.0;
    let count = parts.len();
    for (k, run) in parts.iter().enumerate() {
        turn = turn.max(face(pair, run, k + 1 == count, &mut row)?);
    }
    if turn > TURN {
        return Err(SurfError::NoRulings);
    }
    Ok(UnrolledSheet {
        sheet: row.done()?,
        turn,
        folds: Vec::new(),
    })
}

/// The face over one run; the largest turn of its plane along a line.
fn face(pair: &Pair, run: &[Rung], last: bool, row: &mut Row) -> Result<f64, SurfError> {
    let (w0, w1) = (run[0].w(), run[run.len() - 1].w());
    let to = pair.ends(&run[run.len() - 1]);
    let coarse: Vec<Ends> = run.iter().map(|r| pair.ends(r)).collect();
    let (a, b): (Vec<DVec3>, Vec<DVec3>) = coarse.iter().copied().unzip();
    let plane = plane_of(&coarse);
    if let Some(plane) = &plane {
        if is_straight(&a) && is_straight(&b) {
            let borders = [straight(a[0], to.0), straight(b[0], to.1)];
            row.put(Surface::Plane(*plane), borders, to, last)?;
            return Ok(0.0);
        }
    }
    let still = [stands(&a), stands(&b)];
    let mut n = FIRST;
    let (nodes, places) = loop {
        let nodes: Vec<f64> = (0..=n)
            .map(|k| w0 + (w1 - w0) * k as f64 / n as f64)
            .collect();
        let places = (nodes.iter())
            .map(|w| pair.on(run, *w).map(|r| pair.ends(&r)))
            .collect::<Result<Vec<_>, _>>()?;
        let curves = [0, 1].map(|d| {
            let line: Vec<DVec3> = places
                .iter()
                .map(|e| if d == 0 { e.0 } else { e.1 })
                .collect();
            BsplineCurve::interpolate_on_nodes(&line, &nodes)
        });
        let [ca, cb] = curves;
        let (ca, cb) = (ca?, cb?);
        let mut off: f64 = 0.0;
        for w in nodes.windows(2) {
            let w = 0.5 * (w[0] + w[1]);
            let e = pair.ends(&pair.on(run, w)?);
            off = off
                .max(ca.eval(w).distance(e.0))
                .max(cb.eval(w).distance(e.1));
        }
        if off <= FIT {
            break (nodes, places);
        }
        if n >= MOST || !off.is_finite() {
            return Err(SurfError::NotFitted { deviation: off });
        }
        n *= 2;
    };
    let mut turn: f64 = 0.0;
    for w in nodes.windows(2) {
        let r = pair.on(run, 0.5 * (w[0] + w[1]))?;
        // At a standing end one plane touches all along whatever the other
        // border does.
        if r.edge == 0 && !still[0] && !still[1] {
            turn = turn.max(pair.turn(&r));
        }
    }
    let lines: [Vec<DVec3>; 2] = [
        places.iter().map(|e| e.0).collect(),
        places.iter().map(|e| e.1).collect(),
    ];
    let range = [w0, w1];
    let runs_on = |c: BsplineCurve| Border::Runs(Curve::Bspline(Arc::new(c)), range);
    match (plane, still) {
        (Some(plane), _) => {
            let mut borders = Vec::with_capacity(2);
            for (line, still) in lines.iter().zip(still) {
                borders.push(if still {
                    Border::Point
                } else {
                    runs_on(BsplineCurve::interpolate_on_nodes(line, &nodes)?)
                });
            }
            let borders: [Border; 2] = borders.try_into().map_err(|_| SurfError::Degenerate)?;
            row.put(Surface::Plane(plane), borders, to, last)?;
        }
        (None, [false, false]) => {
            let a = BsplineCurve::interpolate_on_nodes(&lines[0], &nodes)?;
            let b = BsplineCurve::interpolate_on_nodes(&lines[1], &nodes)?;
            let points = (a.points().iter().zip(b.points()))
                .flat_map(|(p, q)| [*p, *q])
                .collect();
            let s = BsplineSurface::new(
                [a.degree(), 1],
                [a.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
                [a.points().len(), 2],
                points,
                None,
            )
            .map_err(|_| SurfError::Degenerate)?;
            let borders = [runs_on(a), runs_on(b)];
            row.put(Surface::Bspline(Arc::new(s)), borders, to, last)?;
        }
        (None, still) => {
            let tip = if still[0] { lines[0][0] } else { lines[1][0] };
            let base = if still[0] { &lines[1] } else { &lines[0] };
            let round = closed_round(tip, base, &nodes)?;
            let points = (round.points().iter())
                .flat_map(|p| if still[0] { [tip, *p] } else { [*p, tip] })
                .collect();
            let s = BsplineSurface::new_periodic(
                [round.degree(), 1],
                [round.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
                [round.points().len(), 2],
                points,
                None,
                [true, false],
            )
            .map_err(|_| SurfError::Degenerate)?;
            let borders = if still[0] {
                [Border::Point, runs_on(round)]
            } else {
                [runs_on(round), Border::Point]
            };
            row.put(Surface::Bspline(Arc::new(s)), borders, to, last)?;
        }
    }
    Ok(turn)
}

/// The border of a cone closed to a ring behind it. The tip of a surface has
/// a place among its parameters only when they go round it; the part added
/// lifts off the cone sideways and is never seen.
fn closed_round(tip: DVec3, base: &[DVec3], nodes: &[f64]) -> Result<BsplineCurve, SurfError> {
    const BEHIND: usize = 12;
    let n = nodes.len() - 1;
    let (p0, p1) = (base[0], base[n]);
    let long = nodes[n] - nodes[0];
    let speed = |i: usize, j: usize| (base[j] - base[i]) / (nodes[j] - nodes[i]);
    // The slopes at the ends, to the second order of the step.
    let d0 = speed(0, 1) * 2.0 - speed(0, 2);
    let d1 = speed(n - 1, n) * 2.0 - speed(n - 2, n);
    let ray = (0.5 * (p0 + p1) - tip).normalize_or_zero();
    let wide = p0.distance(p1);
    let up = (p1 - p0)
        .cross(ray)
        .try_normalize()
        .unwrap_or_else(|| ray.any_orthonormal_vector());
    let mut points = base.to_vec();
    let mut at = nodes.to_vec();
    for k in 1..BEHIND {
        let x = k as f64 / BEHIND as f64;
        let (x2, x3) = (x * x, x * x * x);
        let p = p1 * (2.0 * x3 - 3.0 * x2 + 1.0)
            + d1 * (long * (x3 - 2.0 * x2 + x))
            + p0 * (3.0 * x2 - 2.0 * x3)
            + d0 * (long * (x3 - x2))
            + up * (0.75 * wide * 16.0 * x2 * (1.0 - x) * (1.0 - x));
        points.push(p);
        at.push(nodes[n] + long * x);
    }
    at.push(nodes[n] + long);
    Ok(BsplineCurve::interpolate_at(&points, &at, 3, true)?)
}

/// The folded sheet: the lines of the smooth one, the bend shared out among
/// them, else pairs at the same share of both lengths.
pub(super) fn folded(
    pair: &Pair,
    runs: Option<&[Vec<Rung>]>,
    pieces: usize,
) -> Result<UnrolledSheet, SurfError> {
    let rungs = match runs {
        Some(runs) if !runs.is_empty() => shared_out(pair, runs, pieces)?,
        _ => even(pair, pieces),
    };
    let mut lines: Vec<Ends> = Vec::new();
    for r in &rungs {
        let e = pair.ends(r);
        let same = |l: &Ends| {
            l.0.distance(e.0) <= 10.0 * tol::LINEAR && l.1.distance(e.1) <= 10.0 * tol::LINEAR
        };
        if !lines.last().is_some_and(same) {
            lines.push(e);
        }
    }
    let closed = pair.a.closed;
    if lines.len() < if closed { 4 } else { 2 } {
        return Err(SurfError::Pieces);
    }
    let mut row = Row::new(lines[0], closed)?;
    let mut normals: Vec<DVec3> = Vec::new();
    let count = lines.len() - 1;
    for (k, w) in lines.windows(2).enumerate() {
        let last = k + 1 == count;
        let ((a0, b0), (a1, b1)) = (w[0], w[1]);
        let mut flat = |row: &mut Row, from: Ends, to: Ends, last: bool| {
            let plane = plane_of(&[from, to]).ok_or(SurfError::Degenerate)?;
            normals.push(plane.normal());
            let borders = [straight(from.0, to.0), straight(from.1, to.1)];
            row.put(Surface::Plane(plane), borders, to, last)
        };
        if plane_of(w).is_some() {
            flat(&mut row, w[0], w[1], last)?;
            continue;
        }
        // Two triangles, the way with the smaller fold.
        let bend = |mid: Ends| {
            let side = |x: Ends, y: Ends| plane_of(&[x, y]).map(|p| p.normal());
            match (side(w[0], mid), side(mid, w[1])) {
                (Some(m), Some(n)) => m.angle_between(n),
                _ => f64::INFINITY,
            }
        };
        let (one, other) = ((a1, b0), (a0, b1));
        let mid = if bend(one) <= bend(other) { one } else { other };
        flat(&mut row, w[0], mid, false)?;
        flat(&mut row, mid, w[1], last)?;
    }
    let mut folds: Vec<f64> = (normals.windows(2))
        .map(|w| w[0].angle_between(w[1]))
        .collect();
    if closed {
        folds.push(normals[normals.len() - 1].angle_between(normals[0]));
    }
    Ok(UnrolledSheet {
        sheet: row.done()?,
        turn: 0.0,
        folds,
    })
}

/// Lines of a course: where its sort changes, and within what bends as many
/// more as its share of all the bend asks for.
fn shared_out(pair: &Pair, runs: &[Vec<Rung>], pieces: usize) -> Result<Vec<Rung>, SurfError> {
    // The way the sheet looks at a rung, from the border that moves.
    let looks = |run: &[Rung], w: f64| -> Result<DVec3, SurfError> {
        let r = pair.on(run, w)?;
        let (a, b) = pair.ends(&r);
        let line = b - a;
        // At the start of a run its own direction, not that of the one before.
        let (pa, pb) = {
            let e = pair.ends(&pair.on(run, (w + 1e-6).min(run[run.len() - 1].w()))?);
            let f = pair.ends(&pair.on(run, (w - 1e-6).max(run[0].w()))?);
            (e.0 - f.0, e.1 - f.1)
        };
        let way = if pa.length() > pb.length() { pa } else { pb };
        Ok(way.cross(line).normalize_or_zero())
    };
    const LOOKS: usize = 32;
    let mut bends = Vec::with_capacity(runs.len());
    for run in runs {
        let (w0, w1) = (run[0].w(), run[run.len() - 1].w());
        let mut sums = vec![0.0];
        let mut before = looks(run, w0)?;
        for k in 1..=LOOKS {
            let now = looks(run, w0 + (w1 - w0) * k as f64 / LOOKS as f64)?;
            sums.push(sums[k - 1] + before.angle_between(now));
            before = now;
        }
        bends.push(sums);
    }
    let all: f64 = bends.iter().map(|s| s[LOOKS]).sum();
    let mut out = vec![runs[0][0]];
    for (run, sums) in runs.iter().zip(&bends) {
        let (w0, w1) = (run[0].w(), run[run.len() - 1].w());
        let own = sums[LOOKS];
        let n = if own <= 1e-6 {
            1
        } else {
            ((pieces as f64 * own / all).round() as usize).max(1)
        };
        for k in 1..n {
            let wanted = own * k as f64 / n as f64;
            let i = sums.partition_point(|x| *x < wanted).clamp(1, LOOKS);
            let share = (wanted - sums[i - 1]) / (sums[i] - sums[i - 1]).max(1e-300);
            let w = w0 + (w1 - w0) * (i as f64 - 1.0 + share) / LOOKS as f64;
            out.push(pair.on(run, w)?);
        }
        out.push(run[run.len() - 1]);
    }
    Ok(out)
}

/// Pairs at the same share of both borders, and at every corner of either.
fn even(pair: &Pair, pieces: usize) -> Vec<Rung> {
    let least = if pair.a.closed { 3 } else { 1 };
    let n = pieces.max(least);
    let mut at: Vec<f64> = (0..=n).map(|k| k as f64 / n as f64).collect();
    at.extend(pair.a.corners());
    at.extend(pair.b.corners());
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    (at.into_iter())
        .map(|x| Rung {
            s: x,
            t: x,
            edge: 0,
        })
        .collect()
}
