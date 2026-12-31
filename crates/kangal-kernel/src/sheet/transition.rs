// SPDX-License-Identifier: AGPL-3.0-or-later
//! The transition piece between two closed outlines on parallel planes
//! (docs/design/sheetmetal-rolled.md, "Transition"): square to round, round to
//! round beside each other, and every other pair of convex outlines of lines
//! and arcs.
//!
//! The straight lines of a surface that lies flat join points where both
//! outlines run in the same direction. A side of one outline and the point of
//! the other with its direction make a flat triangle, a corner and an arc a
//! piece of a cone. Arcs are taken in steps: chords between the same directions
//! are parallel, so every piece between two lines is flat, and the sheet is a
//! row of flat pieces folded along the lines.

use super::formed::formed_part;
use super::*;
use crate::brep::CoEdge;
use crate::curve::{Curve, Line};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, TAU};

/// Directions that agree so well are one, radians.
const SAME: f64 = 1e-9;

/// The outlines are those of the middle layer of the sheet.
#[derive(Clone, Debug)]
pub struct TransitionSpec {
    /// On the plane, and `height` above it; both in the coordinates of the
    /// plane.
    pub ends: [Loop; 2],
    pub height: f64,
    /// Into how many flat pieces a quarter of an arc goes: in the flat sheet
    /// and in the drawn solid.
    pub steps: [usize; 2],
    /// The seam lies in the middle of the flat piece that looks this way, an
    /// angle on the plane.
    pub seam: f64,
    /// Folded along the lines with this inner radius and K factor; `None`:
    /// rolled.
    pub folded: Option<(f64, KFactor)>,
}

const fn refused(why: &'static str) -> SheetError {
    SheetError::Refused(why)
}

const NOT_CONVEX: SheetError =
    refused("an outline of the transition has to be convex: no corner may point inwards");

/// What an outline does between two directions.
#[derive(Clone, Copy, Debug)]
enum Span {
    Corner(DVec2),
    Arc(DVec2, f64),
}

/// A convex outline by the direction it runs in: spans one after the other
/// over a whole turn. Its straight sides lie between two spans.
struct Outline(Vec<(f64, f64, Span)>);

impl Outline {
    fn new(l: &Loop) -> Result<Outline, SheetError> {
        if let LoopKind::Circle { center, radius } = l.kind {
            return Ok(Outline(vec![(0.0, TAU, Span::Arc(center, radius))]));
        }
        let turned;
        let l = match l.exact_area() < 0.0 {
            true => {
                turned = l.reversed();
                &turned
            }
            false => l,
        };
        let n = l.points.len();
        // The direction at the start and the end of every edge.
        let mut ways = Vec::with_capacity(n);
        for i in 0..n {
            let (a, b) = (l.points[i], l.points[(i + 1) % n]);
            ways.push(match &l.segs[i] {
                Seg::Line => {
                    let way = (b - a).to_angle();
                    (way, 0.0, None)
                }
                Seg::Arc {
                    center,
                    radius,
                    ccw: true,
                } => {
                    let way = (a - *center).perp().to_angle();
                    (way, arc_sweep(*center, a, b), Some((*center, *radius)))
                }
                Seg::Arc { .. } => return Err(NOT_CONVEX),
                Seg::Spline { .. } => {
                    return Err(refused(
                        "an outline of the transition holds lines and arcs only",
                    ))
                }
            });
        }
        let first = ways[0].0;
        let mut at = first;
        let mut spans = Vec::new();
        for i in 0..n {
            let (_, sweep, arc) = ways[i];
            if let Some((c, r)) = arc {
                spans.push((at, at + sweep, Span::Arc(c, r)));
                at += sweep;
            }
            let turn = (ways[(i + 1) % n].0 - at + PI).rem_euclid(TAU) - PI;
            if turn < -1e-6 {
                return Err(NOT_CONVEX);
            }
            // The point between two arcs that run on smoothly is a corner of
            // no turn; it is needed where a line begins or ends too.
            let next = at + turn.max(0.0);
            spans.push((at, next, Span::Corner(l.points[(i + 1) % n])));
            at = next;
        }
        if (at - first - TAU).abs() > 1e-6 {
            return Err(NOT_CONVEX);
        }
        Ok(Outline(spans))
    }

    /// The directions where something new begins, from 0 to a whole turn; a
    /// circle has none.
    fn events(&self) -> impl Iterator<Item = f64> + '_ {
        let spans = self.0.iter().filter(|s| s.1 - s.0 < TAU - SAME);
        spans.map(|s| s.0.rem_euclid(TAU))
    }

    /// The point where the outline runs in the direction `way`: `after` the
    /// straight side that runs so, or before it.
    fn at(&self, way: f64, after: bool) -> DVec2 {
        let from = self.0[0].0;
        // Just beside the direction, so that a span is left or entered.
        let beside = if after { SAME } else { -SAME };
        let look = from + (way + beside - from).rem_euclid(TAU);
        let held = |s: &&(f64, f64, Span)| s.0 <= look && look <= s.1;
        // Spans of no turn are never looked at: a longer one holds the place.
        let span = self.0.iter().filter(|s| s.1 - s.0 > SAME).find(held);
        let span = span.or(self.0.last()).map(|s| s.2);
        match span {
            Some(Span::Arc(c, r)) => c + DVec2::from_angle(way - FRAC_PI_2) * r,
            Some(Span::Corner(p)) => p,
            None => DVec2::ZERO,
        }
    }
}

/// The straight lines of the surface, one after the other round it, each from
/// the first outline to the second.
fn rulings(a: &Outline, b: &Outline, steps: usize) -> Vec<[DVec2; 2]> {
    let mut events: Vec<f64> = a.events().chain(b.events()).collect();
    events.sort_by(f64::total_cmp);
    events.dedup_by(|x, y| (*x - *y).abs() <= 4.0 * SAME);
    if events.len() > 1 && events[events.len() - 1] - events[0] >= TAU - 4.0 * SAME {
        events.pop();
    }
    if events.is_empty() {
        events.push(0.0);
    }
    let mut out: Vec<[DVec2; 2]> = Vec::new();
    let mut add = |r: [DVec2; 2]| {
        let same = |q: &[DVec2; 2]| (0..2).all(|k| q[k].distance(r[k]) <= LINEAR);
        if !out.last().is_some_and(same) {
            out.push(r);
        }
    };
    for (i, way) in events.iter().enumerate() {
        add([a.at(*way, false), b.at(*way, false)]);
        add([a.at(*way, true), b.at(*way, true)]);
        let next = events.get(i + 1).copied().unwrap_or(events[0] + TAU);
        let parts = (steps as f64 * (next - way) / FRAC_PI_2 - 1e-6)
            .ceil()
            .max(1.0) as usize;
        for k in 1..parts {
            let w = way + (next - way) * k as f64 / parts as f64;
            add([a.at(w, true), b.at(w, true)]);
        }
    }
    if out.len() > 1 && (0..2).all(|k| out[0][k].distance(out[out.len() - 1][k]) <= LINEAR) {
        out.pop();
    }
    out
}

/// The row of flat pieces, from the seam round to it: piece `i` between the
/// lines `i` and `i + 1`, the last line on the first.
struct Row {
    lines: Vec<[DVec3; 2]>,
    /// Out of the piece, of length 1.
    out: Vec<DVec3>,
}

fn row(ends: &[Outline; 2], height: f64, steps: usize, seam: f64) -> Result<Row, SheetError> {
    let flat = rulings(&ends[0], &ends[1], steps);
    let n = flat.len();
    if n < 3 {
        return Err(refused("the outlines of the transition hold no area"));
    }
    let lift = |r: [DVec2; 2]| [r[0].extend(0.0), r[1].extend(height)];
    let normal = |r: [DVec3; 2], s: [DVec3; 2]| {
        let up = (r[1] + s[1]) - (r[0] + s[0]);
        let along = (s[0] - r[0]) + (s[1] - r[1]);
        (along.cross(up) * height.signum()).normalize_or_zero()
    };
    let look = DVec2::from_angle(seam);
    let faces = |i: usize| normal(lift(flat[i]), lift(flat[(i + 1) % n])).truncate();
    // Of several pieces that look the same way the widest.
    let score = |i: usize| {
        let (r, s) = (flat[i], flat[(i + 1) % n]);
        let wide = r[0].distance(s[0]) + r[1].distance(s[1]);
        (faces(i).normalize_or_zero().dot(look) * 1e6).round() * 1e3 + wide.min(100.0)
    };
    let cut = (0..n).max_by(|i, j| score(*i).total_cmp(&score(*j)));
    let cut = cut.unwrap_or(0);
    let (r, s) = (flat[cut], flat[(cut + 1) % n]);
    let middle = [0, 1].map(|k| 0.5 * (r[k] + s[k]));
    let mut lines = vec![lift(middle)];
    lines.extend((1..=n).map(|k| lift(flat[(cut + k) % n])));
    lines.push(lift(middle));
    let out: Vec<DVec3> = lines.windows(2).map(|w| normal(w[0], w[1])).collect();
    if out.iter().any(|n| n.truncate().length() < 1e-3) {
        return Err(refused("the transition is nearly flat: raise its height"));
    }
    Ok(Row { lines, out })
}

/// Lines of the row that end in one corner of its outline `k` end in one point
/// of the flat sheet too, in the middle of theirs in `rim`. What every fold
/// saves would else set each a little behind the one before, and an outline
/// that runs back over itself is no sheet.
fn to_one_corner(row: &Row, k: usize, rim: &mut [DVec2]) {
    let mut from = 0;
    while from < rim.len() {
        let corner = row.lines[from][k];
        let ends = row.lines[from..].iter();
        let count = ends
            .take_while(|l| l[k].distance(corner) <= LINEAR)
            .count()
            .max(1);
        let own = &mut rim[from..from + count];
        let middle = own.iter().copied().sum::<DVec2>() / count as f64;
        own.fill(middle);
        from += count;
    }
}

/// The row laid flat: its outline, seen from inside, and the lines it is folded
/// along.
fn laid(row: &Row, folded: Option<(f64, f64)>, t: f64, up: f64) -> (Loop, Vec<FormedLine>) {
    let size = |r: [DVec3; 2]| r[0].distance(r[1]);
    let first = row.lines[0];
    let mut here = [DVec2::ZERO, DVec2::new(0.0, size(first))];
    let mut rims = [vec![here[0]], vec![here[1]]];
    let mut folds = Vec::new();
    let last = row.out.len() - 1;
    for (i, w) in row.lines.windows(2).enumerate() {
        let [r, s] = [w[0], w[1]];
        let x = (r[1] - r[0]) / size(r);
        let along = (s[0] - r[0]) + (s[1] - r[1]);
        let y = (along - x * along.dot(x)).normalize_or_zero();
        let u = (here[1] - here[0]).normalize();
        let v = u.perp() * up;
        let next = s.map(|p| here[0] + u * (p - r[0]).dot(x) + v * (p - r[0]).dot(y));
        if i == last {
            here = next;
            rims[0].push(here[0]);
            rims[1].push(here[1]);
            break;
        }
        let turn = row.out[i].angle_between(row.out[i + 1]);
        // A round corner is shorter than the sharp one; half of what it saves
        // comes off either side.
        let shorter = match folded {
            Some((radius, k)) => {
                2.0 * (radius + 0.5 * t) * (0.5 * turn).tan() - turn * (radius + k * t)
            }
            None => 0.0,
        };
        let way = (next[1] - next[0]).normalize().perp() * up;
        here = next.map(|p| p - way * shorter);
        let ends = [0, 1].map(|k| 0.5 * (next[k] + here[k]));
        for k in 0..2 {
            rims[k].push(ends[k]);
        }
        if turn > 1e-6 {
            folds.push((i, FormedLine { ends, turn }));
        }
    }
    if folded.is_some() {
        for (k, rim) in rims.iter_mut().enumerate() {
            to_one_corner(row, k, rim);
        }
        for (i, fold) in folds.iter_mut() {
            fold.ends = [rims[0][*i + 1], rims[1][*i + 1]];
        }
    }
    let folds = folds.into_iter().map(|f| f.1).collect();
    let [mut points, back] = rims;
    points.extend(back.into_iter().rev());
    points.dedup_by(|a, b| a.distance(*b) <= LINEAR);
    // Corners in line between two sides of the same piece of an outline.
    let mut k = 0;
    while points.len() > 3 && k < points.len() {
        let n = points.len();
        let (a, b, c) = (points[(k + n - 1) % n], points[k], points[(k + 1) % n]);
        let (p, q) = (b - a, c - b);
        if p.perp_dot(q).abs() <= 1e-9 * p.length() * q.length() {
            points.remove(k);
        } else {
            k += 1;
        }
    }
    let src = (0..points.len()).collect();
    let l = Loop::polygon(points, src);
    let l = if l.exact_area() < 0.0 {
        l.reversed()
    } else {
        l
    };
    (l, folds)
}

/// The one or two triangles of the piece between the lines `[a, b]` and `[c, d]`,
/// given by the points they end at.
fn triangles([a, b]: [usize; 2], [c, d]: [usize; 2]) -> impl Iterator<Item = [usize; 3]> {
    let is_one = |t: &[usize; 3]| t[0] != t[1] && t[1] != t[2] && t[2] != t[0];
    [[a, c, d], [a, d, b]].into_iter().filter(is_one)
}

/// The corners of a polygon face, and the number it is named by.
struct Facet(Vec<usize>, usize);

/// The solid of a row: every point goes half a thickness to either side in its
/// own plane, so that the pieces beside it lie half a thickness off as nearly
/// as one point can, each counted by its area. Counted alike, the narrow pieces
/// of a corner outvoted the wide sides, which came out a sixth too thin there.
fn thick(row: &Row, t: f64, height: f64, plane: &Plane) -> Result<(Solid, Vec<usize>), SheetError> {
    let n = row.out.len();
    // The points of each rim without repeats, and which one a line ends at.
    let mut points: Vec<(DVec3, Vec<(f64, DVec2)>)> = Vec::new();
    let mut place = vec![[0usize; 2]; n];
    for end in 0..2 {
        let from = points.len();
        for i in 0..n {
            let p = row.lines[i][end];
            let same = |q: &(DVec3, Vec<(f64, DVec2)>)| q.0.distance(p) <= LINEAR;
            let at = match points[from..].iter().position(same) {
                Some(k) => from + k,
                None => {
                    points.push((p, Vec::new()));
                    points.len() - 1
                }
            };
            place[i][end] = at;
        }
    }
    for i in 0..n {
        for corners in triangles(place[i], place[(i + 1) % n]) {
            let [p, q, r] = corners.map(|v| points[v].0);
            let area = 0.5 * (q - p).cross(r - p).length();
            for v in corners {
                points[v].1.push((area, row.out[i].truncate()));
            }
        }
    }
    let away = |normals: &[(f64, DVec2)]| {
        let mut m = [0.0f64; 3];
        let mut sum = DVec2::ZERO;
        for (w, q) in normals {
            m[0] += w * q.x * q.x;
            m[1] += w * q.x * q.y;
            m[2] += w * q.y * q.y;
            sum += *q * *w;
        }
        let whole: f64 = normals.iter().map(|q| q.0).sum();
        let det = m[0] * m[2] - m[1] * m[1];
        if det > 1e-9 * whole * whole {
            DVec2::new(m[2] * sum.x - m[1] * sum.y, m[0] * sum.y - m[1] * sum.x) / det
        } else {
            let q = sum / whole;
            q / q.length_squared()
        }
    };
    let mut solid = Solid::default();
    let lift = |p: DVec3| plane.point(p.truncate(), p.z);
    let moved: Vec<DVec2> = points.iter().map(|p| away(&p.1) * (0.5 * t)).collect();
    for side in [-1.0, 1.0] {
        for (p, m) in points.iter().zip(&moved) {
            solid.add_vertex(lift(p.0 + (*m * side).extend(0.0)));
        }
    }
    let outer = points.len();
    let mut facets = Vec::new();
    for i in 0..n {
        let [[a, b], [c, d]] = [place[i], place[(i + 1) % n]];
        // Out of the material the corners run to the left, seen from outside.
        for corners in triangles([a, b], [c, d]) {
            facets.push(Facet(corners.map(|v| v + outer).to_vec(), 2));
            facets.push(Facet(vec![corners[2], corners[1], corners[0]], 1));
        }
        if a != c {
            facets.push(Facet(vec![a, c, c + outer, a + outer], 3));
        }
        if b != d {
            facets.push(Facet(vec![b + outer, d + outer, d, b], 4));
        }
    }
    let mut known: HashMap<(usize, usize), usize> = HashMap::new();
    let mut faces = Vec::with_capacity(facets.len());
    for Facet(mut corners, number) in facets {
        if height < 0.0 {
            corners.reverse();
        }
        let p = |i: usize| solid.vertices[corners[i]];
        let x = p(1) - p(0);
        let normal = corners.iter().enumerate().fold(DVec3::ZERO, |sum, (i, _)| {
            sum + (p(i) - p(0)).cross(p((i + 1) % corners.len()) - p(0))
        });
        let normal = normal.normalize_or_zero();
        let x = x.normalize_or_zero();
        let face = Plane {
            origin: p(0),
            x,
            y: normal.cross(x),
        };
        let mut ring = Vec::with_capacity(corners.len());
        for (i, from) in corners.iter().enumerate() {
            let to = corners[(i + 1) % corners.len()];
            let key = (*from.min(&to), *from.max(&to));
            let edge = *known.entry(key).or_insert_with(|| {
                let [a, b] = [key.0, key.1].map(|v| solid.vertices[v]);
                let line = Curve::Line(Line::through(a, b));
                solid.add_edge(line, [0.0, a.distance(b)], key.0, key.1, false)
            });
            ring.push(CoEdge {
                edge,
                reversed: *from != key.0,
            });
        }
        solid.add_face(Surface::Plane(face), false, vec![ring]);
        faces.push(number);
    }
    let all = (0..solid.faces.len()).collect();
    solid.add_lump(all);
    Ok((solid, faces))
}

/// The transition piece. The flat sheet lies on `plane`, the seam's line along
/// its second axis, seen from inside the piece.
pub fn transition(
    plane: &Plane,
    spec: &TransitionSpec,
    params: &SheetParams,
) -> Result<Plate, SheetError> {
    params.validate()?;
    let t = params.thickness;
    let height = spec.height;
    if !height.is_finite() || height.abs() <= LINEAR {
        return Err(refused(
            "the two outlines have to lie on parallel planes with a distance between them",
        ));
    }
    if spec.steps.iter().any(|s| !(1..=1024).contains(s)) {
        return Err(SheetError::BadValue("a quarter has 1 to 1024 pieces"));
    }
    let ends = [Outline::new(&spec.ends[0])?, Outline::new(&spec.ends[1])?];
    let flat = row(&ends, height, spec.steps[0], spec.seam)?;
    let folded = spec.folded.map(|(r, k)| (r, k.value(r, t)));
    let (outline, lines) = laid(&flat, folded, t, height.signum());
    let drawn = match spec.steps[1] == spec.steps[0] {
        true => flat,
        false => row(&ends, height, spec.steps[1], spec.seam)?,
    };
    let (solid, faces) = thick(&drawn, t, height, plane)?;
    let formed = Formed {
        solid,
        faces,
        lines: if folded.is_some() { lines } else { Vec::new() },
        radius: folded.map_or(0.0, |f| f.0),
    };
    formed_part(plane, outline, formed, params)
}
